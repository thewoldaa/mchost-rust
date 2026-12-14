//! Windows tray mode: the web panel runs in the background with a system
//! tray icon (no visible console window).
//!
//! - Double-click the tray icon / "Open Web Panel" menu -> browser opens the panel.
//! - The tray menu also has Start/Stop Server, Open Console (CLI), Exit.
//! - Outside Windows, `tray` falls back to plain web mode (`mchost ui`).
//!
//! Console hiding: the first `--tray` process re-launches itself with
//! `CREATE_NO_WINDOW` and the internal `--hidden` flag, then the parent
//! exits. Whichever shortcut/terminal invokes it, only the tray icon shows.

use std::path::Path;

use crate::util::Result;

pub fn run(dir: &Path, port: u16, open: bool) -> Result<()> {
    #[cfg(windows)]
    {
        if tray_win::detach_if_needed(dir, port, open) {
            return Ok(());
        }
        tray_win::run(dir, port, open)
    }
    #[cfg(not(windows))]
    {
        eprintln!("mchost tray is Windows-only; running the regular web panel in the foreground.");
        eprintln!("On Linux, run it in the background with systemd (see README) or tmux/screen.");
        crate::ui::serve(dir, port, "127.0.0.1", open)
    }
}

#[cfg(windows)]
mod tray_win {
    use std::path::Path;
    use std::sync::OnceLock;

    use windows_sys::Win32::Foundation::{
        CloseHandle, FALSE, HWND, LPARAM, LRESULT, POINT, TRUE, WPARAM,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::{
        CreateProcessW, CREATE_NO_WINDOW, PROCESS_INFORMATION, STARTUPINFOW,
    };
    use windows_sys::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreateIconFromResourceEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
        DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorPos, GetForegroundWindow,
        GetMessageW, LoadIconW, PostMessageW, PostQuitMessage, RegisterClassW, SetForegroundWindow,
        TrackPopupMenu, TranslateMessage, HICON, IDI_APPLICATION, MF_GRAYED, MF_SEPARATOR,
        MF_STRING, MSG, TPM_RIGHTBUTTON, WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY, WM_LBUTTONDBLCLK,
        WM_NULL, WM_RBUTTONUP, WM_USER, WNDCLASSW,
    };

    use crate::ui::{self, UiHandle};
    use crate::util::Result;

    const WM_TRAY: u32 = WM_USER + 0x8000;
    const CMD_OPEN: usize = 1001;
    const CMD_TOGGLE: usize = 1002;
    const CMD_EXIT: usize = 1003;
    const CMD_CLI: usize = 1004;

    /// HICON dari assets/mchost.ico yang tertanam di binary (entry terbesar),
    /// fallback ke icon aplikasi default Windows bila gagal.
    fn tray_icon() -> HICON {
        static CACHE: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        let v = *CACHE.get_or_init(|| unsafe {
            const ICO: &[u8] = include_bytes!("../assets/mchost.ico");
            if ICO.len() >= 6 {
                let count = u16::from_le_bytes([ICO[4], ICO[5]]) as usize;
                let mut best: Option<(u32, u32)> = None;
                for i in 0..count {
                    let off = 6 + i * 16;
                    if off + 16 > ICO.len() {
                        break;
                    }
                    let size = u32::from_le_bytes([
                        ICO[off + 8],
                        ICO[off + 9],
                        ICO[off + 10],
                        ICO[off + 11],
                    ]);
                    let offset = u32::from_le_bytes([
                        ICO[off + 12],
                        ICO[off + 13],
                        ICO[off + 14],
                        ICO[off + 15],
                    ]);
                    if best.is_none_or(|(bs, _)| size > bs) {
                        best = Some((size, offset));
                    }
                }
                if let Some((size, offset)) = best {
                    let h = CreateIconFromResourceEx(
                        ICO.as_ptr().add(offset as usize),
                        size,
                        TRUE,
                        0x0003_0000, // versi resource 3.0
                        0,           // cxDesired = ukuran asli
                        0,           // cyDesired = ukuran asli
                        0,           // flags
                    );
                    if !h.is_null() {
                        return h as usize;
                    }
                }
            }
            LoadIconW(GetModuleHandleW(std::ptr::null()), IDI_APPLICATION) as usize
        });
        v as HICON
    }

    /// Buka jendela terminal Windows yang menjalankan `mchost logs --follow`
    /// supaya log bisa dipantau dari CLI tanpa membuka web.
    fn launch_cli_console() {
        let Some(ctx) = CTX.get() else { return };
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let dir = ui::dir_of(&ctx.handle.state);
        let dir_s = dir.to_string_lossy().to_string();
        let exe_s = exe.to_string_lossy().to_string();
        let wt = std::process::Command::new("wt")
            .args([
                "-w",
                "0",
                "new-tab",
                "--title",
                "mchost console",
                "--startingDirectory",
                &dir_s,
                &exe_s,
                "logs",
                "--follow",
                "--dir",
                &dir_s,
            ])
            .spawn();
        if wt.is_err() {
            let esc = |s: &str| s.replace('\'', "''");
            let cmd = format!("& '{}' logs --follow --dir '{}'", esc(&exe_s), esc(&dir_s));
            let _ = std::process::Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-NoExit",
                    "-Command",
                    &cmd,
                ])
                .spawn();
        }
    }

    struct TrayCtx {
        url: String,
        handle: UiHandle,
    }

    static CTX: OnceLock<TrayCtx> = OnceLock::new();

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn quote(arg: &str) -> String {
        if arg.is_empty() {
            "\"\"".to_string()
        } else if arg.contains([' ', '\t', '"']) {
            format!("\"{}\"", arg.replace('"', "\\\""))
        } else {
            arg.to_string()
        }
    }

    /// Luncurkan ulang diri sebagai proses tersembunyi; true = induk boleh keluar.
    /// Anak selalu dibangun eksplisit sebagai `tray --dir … --port … [--open] --hidden`
    /// supaya jalur menu klik-ganda (tanpa subcommand) juga bekerja.
    pub fn detach_if_needed(dir: &Path, port: u16, open: bool) -> bool {
        let raw_args: Vec<String> = std::env::args().collect();
        if raw_args.iter().any(|a| a == "--hidden")
            || std::env::var("MCHOST_HIDDEN").is_ok_and(|v| v == "1")
        {
            return false;
        }
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let exe_s = exe.to_string_lossy().to_string();
        let mut cmdline = format!(
            "{} tray --dir {} --port {port}",
            quote(&exe_s),
            quote(&dir.to_string_lossy())
        );
        if open {
            cmdline.push_str(" --open");
        }
        cmdline.push_str(" --hidden");
        let mut cmdline_w = wide(&cmdline);
        let exe_w = wide(&exe_s);

        unsafe {
            let mut si: STARTUPINFOW = std::mem::zeroed();
            si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
            si.dwFlags = 0x0000_0001; // STARTF_USESHOWWINDOW
            si.wShowWindow = 0; // SW_HIDE
            let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
            let ok = CreateProcessW(
                exe_w.as_ptr(),
                cmdline_w.as_mut_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                FALSE,
                CREATE_NO_WINDOW,
                std::ptr::null(),
                std::ptr::null(),
                &si,
                &mut pi,
            );
            if ok != TRUE {
                eprintln!(
                    "mchost tray: hidden detach failed (error {}), continuing in tray foreground mode in this console.",
                    windows_sys::Win32::Foundation::GetLastError()
                );
                return false;
            }
            CloseHandle(pi.hThread);
            CloseHandle(pi.hProcess);
            true
        }
    }

    extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        unsafe {
            match msg {
                WM_DESTROY => {
                    PostQuitMessage(0);
                    0
                }
                WM_TRAY => {
                    if lparam as u32 == WM_LBUTTONDBLCLK {
                        if let Some(ctx) = CTX.get() {
                            ui::open_panel(&ctx.url);
                        }
                        return 0;
                    }
                    if lparam as u32 == WM_RBUTTONUP || lparam as u32 == WM_CONTEXTMENU {
                        show_menu(hwnd);
                        return 0;
                    }
                    0
                }
                WM_CONTEXTMENU => {
                    show_menu(hwnd);
                    0
                }
                WM_COMMAND => {
                    let id = wparam & 0xffff;
                    match id {
                        CMD_OPEN => {
                            if let Some(ctx) = CTX.get() {
                                ui::open_panel(&ctx.url);
                            }
                        }
                        CMD_TOGGLE => {
                            if let Some(ctx) = CTX.get() {
                                let _ = ui::toggle_managed(&ctx.handle.state);
                                update_tip(hwnd);
                            }
                        }
                        CMD_CLI => {
                            launch_cli_console();
                        }
                        CMD_EXIT => {
                            if let Some(ctx) = CTX.get() {
                                let _ = ui::stop_server(&ctx.handle.state);
                            }
                            DestroyWindow(hwnd);
                        }
                        _ => {}
                    }
                    0
                }
                _ => DefWindowProcW(hwnd, msg, wparam, lparam),
            }
        }
    }

    unsafe fn show_menu(hwnd: HWND) {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let running = CTX.get().is_some_and(|c| ui::is_running(&c.handle.state));
        let toggle_label = if running {
            "Stop Minecraft Server"
        } else {
            "Start Minecraft Server"
        };
        let info_label = if running {
            "mchost — server RUNNING"
        } else {
            "mchost — server stopped"
        };
        AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, wide(info_label).as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(menu, MF_STRING, CMD_OPEN, wide("Open Web Panel").as_ptr());
        AppendMenuW(
            menu,
            MF_STRING,
            CMD_CLI,
            wide("Open Console (CLI) — watch the log in a terminal").as_ptr(),
        );
        AppendMenuW(menu, MF_STRING, CMD_TOGGLE, wide(toggle_label).as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(
            menu,
            MF_STRING,
            CMD_EXIT,
            wide("Exit (stop server + close tray)").as_ptr(),
        );
        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        TrackPopupMenu(menu, TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, std::ptr::null());
        let _ = GetForegroundWindow();
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
    }

    unsafe fn notify_data(hwnd: HWND, tip: &str) -> NOTIFYICONDATAW {
        let mut data: NOTIFYICONDATAW = std::mem::zeroed();
        data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uID = 1;
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.uCallbackMessage = WM_TRAY;
        data.hIcon = tray_icon();
        for (i, u) in tip.encode_utf16().take(127).enumerate() {
            data.szTip[i] = u;
        }
        data
    }

    unsafe fn update_tip(hwnd: HWND) {
        let running = CTX.get().is_some_and(|c| ui::is_running(&c.handle.state));
        let tip = if running {
            "mchost — server running (right-click: controls)"
        } else {
            "mchost — server stopped (right-click: start)"
        };
        let data = notify_data(hwnd, tip);
        // NIM_MODIFY = 1
        Shell_NotifyIconW(1, &data);
    }

    pub fn run(dir: &Path, port: u16, open: bool) -> Result<()> {
        let handle = ui::spawn(dir, port, "127.0.0.1")?;
        let url = handle.url.clone();
        let _ = CTX.set(TrayCtx { url, handle });

        unsafe {
            let hinstance = GetModuleHandleW(std::ptr::null());
            let class_name = wide("MCHostTrayWindow");
            let mut wc: WNDCLASSW = std::mem::zeroed();
            wc.lpfnWndProc = Some(wnd_proc);
            wc.hInstance = hinstance;
            wc.lpszClassName = class_name.as_ptr();
            if RegisterClassW(&wc) == 0 {
                return Err("failed to register the tray window class".into());
            }
            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                wide("mchost tray").as_ptr(),
                0,
                0,
                0,
                0,
                0,
                (-3isize) as HWND, // HWND_MESSAGE
                std::ptr::null_mut(),
                hinstance,
                std::ptr::null_mut(),
            );
            if hwnd.is_null() {
                return Err("failed to create the tray window".into());
            }
            let data = notify_data(hwnd, "mchost — klik kanan untuk kontrol");
            if Shell_NotifyIconW(NIM_ADD, &data) == FALSE {
                return Err("failed to add the tray icon (Shell_NotifyIcon failed)".into());
            }
            if open {
                if let Some(ctx) = CTX.get() {
                    ui::open_panel(&ctx.url);
                }
            }
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) != FALSE {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            Shell_NotifyIconW(NIM_DELETE, &data);
            let _ = dir;
            let _ = port;
            Ok(())
        }
    }
}
