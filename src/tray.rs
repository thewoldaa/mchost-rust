//! Mode tray Windows: panel web jalan di background dengan ikon di
//! system tray (tidak ada jendela konsol terlihat).
//!
//! - Klik ikon tray dua kali / menu "Buka Panel Web" -> browser ke panel.
//! - Menu tray juga punya Mulai/Stop Server dan Keluar.
//! - Di luar Windows, `tray` jatuh ke mode web biasa (`mchost ui`).
//!
//! Penyembunyian konsol: proses `--tray` pertama me-launch dirinya lagi
//! dengan `CREATE_NO_WINDOW` + env `MCHOST_HIDDEN=1`, lalu proses induk
//! keluar. Jadi shortcut/terminal mana pun yang memanggilnya, yang
//! terlihat hanya ikon tray.

use std::path::Path;

use crate::util::Result;

pub fn run(dir: &Path, port: u16, open: bool) -> Result<()> {
    #[cfg(windows)]
    {
        if tray_win::detach_if_needed() {
            return Ok(());
        }
        tray_win::run(dir, port, open)
    }
    #[cfg(not(windows))]
    {
        eprintln!(
            "mchost tray hanya tersedia di Windows; menjalankan panel web biasa di foreground."
        );
        eprintln!(
            "Di Linux, jalankan di background dengan systemd (lihat README) atau tmux/screen."
        );
        crate::ui::serve(dir, port, open)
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
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
        DispatchMessageW, GetCursorPos, GetForegroundWindow, GetMessageW, LoadIconW, PostMessageW,
        PostQuitMessage, RegisterClassW, SetForegroundWindow, TrackPopupMenu, TranslateMessage,
        IDI_APPLICATION, MF_STRING, MSG, TPM_RIGHTBUTTON, WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY,
        WM_LBUTTONDBLCLK, WM_NULL, WM_RBUTTONUP, WM_USER, WNDCLASSW,
    };

    use crate::ui::{self, UiHandle};
    use crate::util::Result;

    const WM_TRAY: u32 = WM_USER + 0x8000;
    const CMD_OPEN: usize = 1001;
    const CMD_TOGGLE: usize = 1002;
    const CMD_EXIT: usize = 1003;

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
    /// Anak ditandai flag internal `--hidden` (bukan env block manual yang
    /// rawan ditolak CreateProcessW) dan mewarisi environment induk apa adanya.
    pub fn detach_if_needed() -> bool {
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
        let mut cmdline = quote(&exe_s);
        for a in raw_args.iter().skip(1) {
            cmdline.push(' ');
            cmdline.push_str(&quote(a));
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
                    "mchost tray: detach tersembunyi gagal (error {}), lanjut mode tray foreground di konsol ini.",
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
        let toggle_label = match CTX.get() {
            Some(ctx) if ui::is_running(&ctx.handle.state) => "Stop Server Minecraft",
            _ => "Mulai Server Minecraft",
        };
        AppendMenuW(menu, MF_STRING, CMD_OPEN, wide("Buka Panel Web").as_ptr());
        AppendMenuW(menu, MF_STRING, CMD_TOGGLE, wide(toggle_label).as_ptr());
        AppendMenuW(
            menu,
            MF_STRING,
            CMD_EXIT,
            wide("Keluar (stop server + tutup tray)").as_ptr(),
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
        let hinstance = GetModuleHandleW(std::ptr::null());
        let mut data: NOTIFYICONDATAW = std::mem::zeroed();
        data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uID = 1;
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.uCallbackMessage = WM_TRAY;
        data.hIcon = LoadIconW(hinstance, IDI_APPLICATION);
        for (i, u) in tip.encode_utf16().take(127).enumerate() {
            data.szTip[i] = u;
        }
        data
    }

    unsafe fn update_tip(hwnd: HWND) {
        let running = CTX.get().is_some_and(|c| ui::is_running(&c.handle.state));
        let tip = if running {
            "mchost — server berjalan (klik kanan: kontrol)"
        } else {
            "mchost — server berhenti (klik kanan: mulai)"
        };
        let data = notify_data(hwnd, tip);
        // NIM_MODIFY = 1
        Shell_NotifyIconW(1, &data);
    }

    pub fn run(dir: &Path, port: u16, open: bool) -> Result<()> {
        let handle = ui::spawn(dir, port)?;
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
                return Err("gagal mendaftarkan window class tray".into());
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
                return Err("gagal membuat window tray".into());
            }
            let data = notify_data(hwnd, "mchost — klik kanan untuk kontrol");
            if Shell_NotifyIconW(NIM_ADD, &data) == FALSE {
                return Err("gagal menambahkan ikon tray (Shell_NotifyIcon gagal)".into());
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
