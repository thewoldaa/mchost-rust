//! `mchost install-app` / `mchost uninstall-app`
//!
//! Windows: salin exe ke %LOCALAPPDATA%\Programs\mchost\, buat shortcut
//! di Start Menu (+ Desktop) yang bisa dicari dari Start Windows, dan
//! daftarkan entri Uninstall di registry. Shortcut menjalankan mode tray
//! tersembunyi dan membuka panel web.
//!
//! Linux: salin binary ke ~/.local/bin/mchost + file .desktop di
//! ~/.local/share/applications (muncul di menu aplikasi) + icon PNG.

use std::fs;
use std::path::{Path, PathBuf};

use crate::util::Result;

fn absolute(p: &Path) -> PathBuf {
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(p)
    }
}

pub fn install_app(instance_dir: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        install_windows(instance_dir)
    }
    #[cfg(target_os = "linux")]
    {
        install_linux(instance_dir)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = instance_dir;
        Err("install-app saat ini didukung di Windows dan Linux".into())
    }
}

pub fn uninstall_app() -> Result<()> {
    #[cfg(windows)]
    {
        uninstall_windows()
    }
    #[cfg(target_os = "linux")]
    {
        uninstall_linux()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        Err("uninstall-app saat ini didukung di Windows dan Linux".into())
    }
}

#[cfg(windows)]
fn install_dir_windows() -> PathBuf {
    let local = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("USERPROFILE")
                .map(|h| PathBuf::from(h).join("AppData").join("Local"))
                .unwrap_or_else(|| PathBuf::from("C:\\Users\\Public\\AppData\\Local"))
        });
    local.join("Programs").join("mchost")
}

#[cfg(windows)]
fn ps_quote(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "'"))
}

#[cfg(windows)]
fn install_windows(instance_dir: &Path) -> Result<()> {
    use std::process::Command;
    let exe = std::fs::canonicalize(std::env::current_exe()?)?;
    let instance_abs = absolute(instance_dir);
    fs::create_dir_all(&instance_abs)?;
    let install_dir = install_dir_windows();
    fs::create_dir_all(&install_dir)?;
    let dest = install_dir.join("mchost.exe");
    if exe != dest {
        fs::copy(&exe, &dest).map_err(|e| {
            format!(
                "failed to copy exe to {} ({e}). The old mchost tray is probably still running — right-click the tray icon -> Exit first, then try again.",
                dest.display()
            )
        })?;
        println!("installed: {}", dest.display());
    } else {
        println!(
            "already running from the installation folder: {}",
            dest.display()
        );
    }

    let start_menu_dir = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:\\Users\\Public\\AppData\\Roaming"))
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("mchost");
    let desktop_dir = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:\\Users\\Public"))
        .join("Desktop");

    // Script PowerShell untuk membuat .lnk (WScript.Shell COM tersedia di semua Windows).
    let script = format!(
        "$ws = New-Object -ComObject WScript.Shell\n\
         function Mk($path,$target,$arguments,$work,$desc) {{\n\
           $s = $ws.CreateShortcut($path); $s.TargetPath = $target; $s.Arguments = $arguments; \
$s.WorkingDirectory = $work; $s.Description = $desc; $s.IconLocation = \"$target,0\"; $s.Save()\n\
         }}\n\
         New-Item -ItemType Directory -Force {start} | Out-Null\n\
         $exe = {exe}\n\
         $inst = {inst}\n\
         Mk (Join-Path {start} 'mchost.lnk') $exe \"tray --dir `\"$inst`\" --open\" $inst 'mchost — panel & tray server Minecraft'\n\
         Mk (Join-Path {start} 'Uninstall mchost.lnk') $exe 'uninstall-app' {installdir} 'Copot mchost dari PC ini'\n\
         Mk (Join-Path {desktop} 'mchost.lnk') $exe \"tray --dir `\"$inst`\" --open\" $inst 'mchost — panel & tray server Minecraft'\n",
        start = ps_quote(&start_menu_dir.to_string_lossy()),
        desktop = ps_quote(&desktop_dir.to_string_lossy()),
        exe = ps_quote(&dest.to_string_lossy()),
        inst = ps_quote(&instance_abs.to_string_lossy()),
        installdir = ps_quote(&install_dir.to_string_lossy()),
    );
    let ps1 = install_dir.join("make-shortcuts.ps1");
    fs::write(&ps1, &script)?;
    let status = Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&ps1)
        .status()?;
    if !status.success() {
        return Err(format!(
            "failed to create shortcuts (powershell exit {status}); script: {}",
            ps1.display()
        )
        .into());
    }

    // Entri "Apps & features" (Uninstall registry, per-user).
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\mchost";
    let uninstall_cmd = format!("\"{}\" uninstall-app", dest.display());
    for (name, value) in [
        (
            "DisplayName",
            "mchost (host server Minecraft Fabric)".to_string(),
        ),
        ("DisplayVersion", crate::pins::MCHOST_VERSION.to_string()),
        ("Publisher", "mchost".to_string()),
        ("InstallLocation", install_dir.to_string_lossy().to_string()),
        ("UninstallString", uninstall_cmd),
        ("DisplayIcon", dest.to_string_lossy().to_string()),
    ] {
        let _ = Command::new("reg")
            .args(["add", key, "/v", name, "/t", "REG_SZ", "/d", &value, "/f"])
            .status();
    }

    println!(
        "done. Now search for \"mchost\" di Start Windows, atau klik shortcut Desktop \"mchost\"."
    );
    println!(
        "instance opened by the shortcut: {}",
        instance_abs.display()
    );
    println!(
        "uninstall anytime: the Uninstall shortcut in the Start menu, or `mchost uninstall-app`."
    );
    Ok(())
}

#[cfg(windows)]
fn uninstall_windows() -> Result<()> {
    use std::process::Command;
    let install_dir = install_dir_windows();
    // Hapus shortcut + entri registry dulu (file exe yang sedang jalan tidak bisa dihapus langsung).
    let start_menu_dir = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:\\Users\\Public\\AppData\\Roaming"))
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("mchost");
    let _ = fs::remove_dir_all(&start_menu_dir);
    if let Some(home) = std::env::var_os("USERPROFILE") {
        let _ = fs::remove_file(PathBuf::from(home).join("Desktop").join("mchost.lnk"));
    }
    let _ = Command::new("reg")
        .args([
            "delete",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\mchost",
            "/f",
        ])
        .status();

    // Jadwalkan penghapusan folder instalasi setelah proses ini keluar.
    // (timeout.exe tidak bisa dipakai: butuh stdin konsol. PowerShell aman.)
    let dir_s = install_dir.to_string_lossy().replace('\'', "''");
    let ps_cmd = format!(
        "Start-Sleep -Seconds 2; Remove-Item -LiteralPath '{dir_s}' -Recurse -Force -ErrorAction SilentlyContinue"
    );
    match Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps_cmd])
        .spawn()
    {
        Ok(_) => println!("mchost uninstalled: shortcuts & registry entry removed, folder {} will be deleted shortly.", install_dir.display()),
        Err(e) => eprintln!("warning: could not schedule folder cleanup ({e}); delete folder {dir_s} manually"),
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn install_linux(instance_dir: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or("HOME not found")?;
    let exe = fs::canonicalize(std::env::current_exe()?)?;
    let instance_abs = absolute(instance_dir);
    fs::create_dir_all(&instance_abs)?;

    let bin_dir = home.join(".local").join("bin");
    fs::create_dir_all(&bin_dir)?;
    let dest = bin_dir.join("mchost");
    if exe != dest {
        fs::copy(&exe, &dest)?;
    }
    let mut perms = fs::metadata(&dest)?.permissions();
    perms.set_mode(perms.mode() | 0o755);
    fs::set_permissions(&dest, perms)?;

    let icon_dir = home.join(".local/share/icons/hicolor/256x256/apps");
    fs::create_dir_all(&icon_dir)?;
    fs::write(
        icon_dir.join("mchost.png"),
        include_bytes!("../assets/mchost.png"),
    )?;

    let apps_dir = home.join(".local/share/applications");
    fs::create_dir_all(&apps_dir)?;
    let desktop = format!(
        "[Desktop Entry]\nType=Application\nName=mchost\nGenericName=Host Server Minecraft\n\
         Comment=Panel & tray server Minecraft Fabric 26.1.2\nExec=\"{}\" ui --dir \"{}\" --open\n\
         Icon=mchost\nTerminal=false\nCategories=Game;Network;\n",
        dest.display(),
        instance_abs.display()
    );
    fs::write(apps_dir.join("mchost.desktop"), desktop)?;
    println!(
        "installed: {} (+ .desktop di menu aplikasi)",
        dest.display()
    );
    println!(
        "cari \"mchost\" di menu aplikasi desktop-mu. Instance: {}",
        instance_abs.display()
    );
    Ok(())
}

#[cfg(target_os = "linux")]
fn uninstall_linux() -> Result<()> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or("HOME not found")?;
    let _ = fs::remove_file(home.join(".local/bin/mchost"));
    let _ = fs::remove_file(home.join(".local/share/applications/mchost.desktop"));
    let _ = fs::remove_file(home.join(".local/share/icons/hicolor/256x256/apps/mchost.png"));
    println!(
        "mchost removed from the app menu & ~/.local/bin (instance/world folder was not deleted)."
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absolute_joins_relative() {
        let p = absolute(Path::new("instances/smp"));
        assert!(p.is_absolute());
        assert!(p.ends_with("instances/smp"));
    }
}
