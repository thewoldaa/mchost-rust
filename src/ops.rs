use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};

use crate::install::{find_launch_jar, install_core_mod, install_fabric_api, Manifest};
use crate::pins::*;
use crate::util::{self, Result};

pub fn doctor(dir: &Path) -> Result<()> {
    println!("== mchost doctor ==");
    println!("dir instance : {}", dir.display());
    match util::java_version() {
        Some((major, line)) => {
            let ok = major >= JAVA_MAJOR_MIN;
            println!(
                "java         : {} {}",
                if ok { "[OK]" } else { "[GAGAL]" },
                line
            );
            if !ok {
                println!("               butuh Java {}+", JAVA_MAJOR_MIN);
            }
        }
        None => println!(
            "java         : [GAGAL] tidak ditemukan di PATH (butuh Java {}+)",
            JAVA_MAJOR_MIN
        ),
    }
    match find_launch_jar(dir) {
        Some(jar) => println!("server jar   : [OK] {}", jar.display()),
        None => println!(
            "server jar   : [BELUM] jalankan `mchost install --dir {}`",
            dir.display()
        ),
    }
    let props = util::read_properties(&dir.join("server.properties"));
    let port: u16 = props
        .get("server-port")
        .and_then(|v| v.parse().ok())
        .unwrap_or(25565);
    match TcpListener::bind(("0.0.0.0", port)) {
        Ok(_) => println!("port {port}     : [OK] bebas"),
        Err(e) => println!("port {port}     : [DIPAKAI] {e}"),
    }
    let manifest_ok = Manifest::load(dir).is_ok();
    println!(
        "manifest     : {}",
        if manifest_ok {
            "[OK] mchost-manifest.json ada"
        } else {
            "[BELUM] belum terpasang lewat mchost"
        }
    );
    let eula = fs::read_to_string(dir.join("eula.txt")).unwrap_or_default();
    println!(
        "eula         : {}",
        if eula.contains("eula=true") {
            "[OK] disetujui"
        } else {
            "[BELUM] eula=true belum ada"
        }
    );
    if dir.exists() {
        println!("footprint    : {}", util::format_mb(util::dir_size(dir)));
    }
    println!(
        "ip lokal     : {}",
        util::local_ip().unwrap_or_else(|| "?".into())
    );
    Ok(())
}

pub fn status(dir: &Path) -> Result<()> {
    let props = util::read_properties(&dir.join("server.properties"));
    let port = props
        .get("server-port")
        .cloned()
        .unwrap_or_else(|| "25565".into());
    let motd = props.get("motd").cloned().unwrap_or_default();
    let local = util::local_ip().unwrap_or_else(|| "?".into());
    println!("== status instance ==");
    println!("folder       : {}", dir.display());
    match Manifest::load(dir) {
        Ok(m) => {
            println!("mchost       : {}", m.mchost);
            println!("minecraft    : {}", m.minecraft);
            println!("fabric loader: {}", m.fabric_loader);
            println!("fabric api   : {}", m.fabric_api);
            println!("profil memori: {}", m.memory_profile);
            println!(
                "mod mchost   : {}",
                m.core_mod_jar.as_deref().unwrap_or("(tidak terpasang)")
            );
        }
        Err(_) => println!("(manifest tidak ada — instance belum dibuat mchost install)"),
    }
    println!("motd         : {motd}");
    println!("port         : {port}");
    println!("== alamat untuk pemain ==");
    println!("  LAN/default  : {local}:{port}");
    match Manifest::load(dir).ok().and_then(|m| m.public_address) {
        Some(addr) => {
            let p: u16 = port.parse().unwrap_or(25565);
            println!("  Custom       : {}  (dari mchost-manifest.json; ganti: mchost address --dir {} --set <alamat>)", util::format_player_address(&addr, p), dir.display());
        }
        None => {
            println!("  Custom       : (belum diatur — mchost address --dir {} --set play.domainkamu.com)", dir.display());
        }
    }
    println!("  Contoh       : play.smprumah.com (port 25565, tanpa :port) / 203.0.113.10:25566");
    println!("  Internet     : teruskan port {port}/TCP di router/VPS ke mesin ini (192.168.x.x), lalu domain/IP publik menunjuk ke sana");
    if dir.exists() {
        println!(
            "footprint    : {} (target awal < 500 MB di luar world)",
            util::format_mb(util::dir_size(dir))
        );
        if let Ok(entries) = fs::read_dir(dir.join("mods")) {
            let jars: Vec<String> = entries
                .flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect();
            println!(
                "mods ({})   : {}",
                jars.len(),
                if jars.is_empty() {
                    "(kosong)".into()
                } else {
                    jars.join(", ")
                }
            );
        }
    }
    Ok(())
}

/// Atur/hapus alamat custom pemain di manifest (hanya tampilan status;
/// tidak mengubah bind server sama sekali).
pub fn set_address(dir: &Path, set: Option<String>, clear: bool) -> Result<()> {
    let mut manifest = Manifest::load(dir).map_err(|e| {
        format!(
            "manifest tidak terbaca di {} ({e}); jalankan mchost install dulu",
            dir.display()
        )
    })?;
    if clear {
        manifest.public_address = None;
        manifest.save(dir)?;
        println!("alamat custom dihapus. Status kembali menampilkan IP LAN + port.");
        return Ok(());
    }
    let addr = set
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or("pakai --set <domain-atau-ip> atau --clear")?;
    let props = util::read_properties(&dir.join("server.properties"));
    let port: u16 = props
        .get("server-port")
        .and_then(|v| v.parse().ok())
        .unwrap_or(25565);
    manifest.public_address = Some(addr.clone());
    manifest.save(dir)?;
    println!(
        "alamat pemain custom: {} (player mengetik ini di Minecraft). Ganti lagi kapan saja dengan perintah yang sama.",
        util::format_player_address(&addr, port)
    );
    Ok(())
}

pub fn backup(dir: &Path, out: Option<PathBuf>) -> Result<()> {
    if !dir.exists() {
        return Err(format!("folder instance {} tidak ada", dir.display()).into());
    }
    let props = util::read_properties(&dir.join("server.properties"));
    let level = props
        .get("level-name")
        .cloned()
        .unwrap_or_else(|| "world".into());
    let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or("mchost");
    let dest = out.unwrap_or_else(|| {
        dir.parent()
            .unwrap_or(Path::new("."))
            .join("backups")
            .join(format!("{name}-{}", util::timestamp_now()))
    });
    fs::create_dir_all(&dest)?;
    let mut total = 0u64;
    let world = dir.join(&level);
    if world.is_dir() {
        total += util::copy_dir_recursive(&world, &dest.join(&level))?;
    }
    for item in ["server.properties", "mchost-manifest.json", "eula.txt"] {
        let src = dir.join(item);
        if src.exists() {
            fs::copy(&src, dest.join(item))?;
        }
    }
    if dir.join("config").is_dir() {
        total += util::copy_dir_recursive(&dir.join("config"), &dest.join("config"))?;
    }
    if dir.join("mods").is_dir() {
        total += util::copy_dir_recursive(&dir.join("mods"), &dest.join("mods"))?;
    }
    println!(
        "backup selesai: {} ({}) — ingat: backup paling aman saat server berhenti (stop dulu).",
        dest.display(),
        util::format_mb(total)
    );
    Ok(())
}

/// Update jar Fabric API (pin tetap) + jar mchost-core terbaru dari GitHub
/// Releases repo ini. Kalau release belum ada, jar lokal yang lama dipakai.
pub fn update(dir: &Path, core_jar: Option<PathBuf>) -> Result<()> {
    fs::create_dir_all(dir.join("mods"))?;
    match install_fabric_api(dir) {
        Ok((path, _)) => println!("fabric api diperbarui: {}", path.display()),
        Err(e) => eprintln!("peringatan: update Fabric API gagal ({e})"),
    }
    match update_core_from_github(dir) {
        Ok(Some(path)) => println!("mchost-core diperbarui dari GitHub: {}", path.display()),
        Ok(None) => {
            eprintln!("release GitHub belum punya aset mchost-core; coba jar lokal…");
            match install_core_mod(dir, core_jar.as_deref())? {
                Some(p) => println!("mchost-core (lokal): {}", p.display()),
                None => eprintln!("tidak ada jar mchost-core lokal maupun di GitHub — server jalan tanpa mod mchost."),
            }
        }
        Err(e) => eprintln!(
            "peringatan: ambil mchost-core dari GitHub gagal ({e}); jar lama dipertahankan."
        ),
    }
    Ok(())
}

fn update_core_from_github(dir: &Path) -> Result<Option<PathBuf>> {
    let text = util::http_get_text(&github_latest_release_api())?;
    let parsed: serde_json::Value = serde_json::from_str(&text)?;
    let assets = parsed
        .get("assets")
        .and_then(|a| a.as_array())
        .cloned()
        .unwrap_or_default();
    for asset in &assets {
        let name = asset.get("name").and_then(|v| v.as_str()).unwrap_or("");
        if name.starts_with("mchost-core-")
            && name.ends_with(".jar")
            && !name.ends_with("-sources.jar")
        {
            if let Some(url) = asset.get("browser_download_url").and_then(|v| v.as_str()) {
                let dest = dir.join("mods").join(name);
                util::download_to(url, &dest)?;
                return Ok(Some(dest));
            }
        }
    }
    Ok(None)
}
