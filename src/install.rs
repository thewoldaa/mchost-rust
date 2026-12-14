use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::pins::*;
use crate::profile::{eula_txt, server_properties, MemoryProfile, ServerSettings};
use crate::util::{self, Result};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub mchost: String,
    pub minecraft: String,
    pub fabric_loader: String,
    pub fabric_installer: String,
    pub fabric_api: String,
    pub memory_profile: String,
    pub created_utc: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub core_mod_jar: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fabric_api_sha512: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub core_mod_sha256: Option<String>,
    /// Alamat custom untuk pemain (domain/IP publik), diisi opsional operator.
    /// Hanya untuk ditampilkan di `mchost status` — TIDAK ditulis ke
    /// `server.properties` (server-ip adalah alamat bind, bukan alamat publik).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_address: Option<String>,
    /// Token tantangan TXT untuk bukti kontrol DNS atas domain custom.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address_verify_token: Option<String>,
    /// Host domain yang sudah lolos verifikasi TXT (dan kapan).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address_verified_host: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address_verified_utc: Option<String>,
    /// Template instance ala egg panel besar (smp/mini/ramai/hardcore).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    /// Jadwal otomatis ala schedules Pterodactyl: backup/command/restart berkala.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub schedules: Vec<Schedule>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub schedule_last_run: std::collections::BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Schedule {
    pub id: String,
    pub label: String,
    /// "backup" | "command" | "restart"
    pub action: String,
    pub every_hours: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

impl Manifest {
    pub fn save(&self, dir: &Path) -> Result<()> {
        let text = serde_json::to_string_pretty(self)?;
        fs::write(dir.join("mchost-manifest.json"), text)?;
        Ok(())
    }
    pub fn load(dir: &Path) -> Result<Manifest> {
        let text = fs::read_to_string(dir.join("mchost-manifest.json"))?;
        Ok(serde_json::from_str(&text)?)
    }
}

pub struct InstallOptions {
    pub dir: PathBuf,
    pub name: String,
    pub port: u16,
    pub max_players: u32,
    pub seed: Option<String>,
    pub profile: MemoryProfile,
    pub online_mode: bool,
    pub core_jar: Option<PathBuf>,
    pub force_properties: bool,
    pub skip_fabric_api: bool,
    /// Alamat custom untuk pemain (domain/IP publik), murni untuk ditampilkan.
    pub public_address: Option<String>,
    pub template_name: String,
    pub gamemode: String,
    pub difficulty: String,
    pub hardcore: bool,
}

/// Jar launcher server yang dihasilkan fabric-installer.
pub fn find_launch_jar(dir: &Path) -> Option<PathBuf> {
    for name in ["fabric-server-launch.jar", "server.jar"] {
        let p = dir.join(name);
        if p.exists() {
            return Some(p);
        }
    }
    None
}

/// Cari jar mod mchost-core: argumen eksplisit -> env -> dist/ di cwd ->
/// `mods/mchost-core/build/libs` di cwd (saat jalan dari root repo).
pub fn find_core_jar(explicit: Option<&Path>) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(p) = explicit {
        candidates.push(p.to_path_buf());
    }
    if let Ok(env) = std::env::var("MCHOST_CORE_JAR") {
        if !env.trim().is_empty() {
            candidates.push(PathBuf::from(env));
        }
    }
    let cwd = std::env::current_dir().ok()?;
    candidates.push(cwd.join("dist"));
    candidates.push(
        cwd.join("mods")
            .join("mchost-core")
            .join("build")
            .join("libs"),
    );
    for base in &candidates {
        if base.is_file() {
            return Some(base.clone());
        }
        if let Ok(entries) = fs::read_dir(base) {
            let mut jars: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.extension().is_some_and(|x| x == "jar")
                        && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                            n.starts_with("mchost-core") && !n.ends_with("-sources.jar")
                        })
                })
                .collect();
            jars.sort();
            if let Some(jar) = jars.into_iter().last() {
                return Some(jar);
            }
        }
    }
    None
}

struct ModrinthFile {
    filename: String,
    url: String,
    /// Hash sha512 dari Modrinth (file.hashes.sha512), kalau ada.
    sha512: Option<String>,
}

fn fetch_fabric_api_file() -> Result<ModrinthFile> {
    let text = util::http_get_text(&modrinth_fabric_api_url())?;
    let parsed: serde_json::Value = serde_json::from_str(&text)?;
    let versions = parsed
        .as_array()
        .ok_or("Modrinth response is not an array")?;
    for v in versions {
        if v.get("version_number").and_then(|x| x.as_str()) == Some(FABRIC_API_VERSION) {
            let file = v
                .get("files")
                .and_then(|f| f.as_array())
                .and_then(|a| a.first())
                .ok_or("versi Fabric API tanpa file")?;
            return Ok(ModrinthFile {
                filename: file
                    .get("filename")
                    .and_then(|x| x.as_str())
                    .unwrap_or("fabric-api.jar")
                    .to_string(),
                url: file
                    .get("url")
                    .and_then(|x| x.as_str())
                    .ok_or("file Fabric API tanpa URL")?
                    .to_string(),
                sha512: file
                    .get("hashes")
                    .and_then(|h| h.get("sha512"))
                    .and_then(|x| x.as_str())
                    .map(str::to_string),
            });
        }
    }
    Err(format!("Fabric API {FABRIC_API_VERSION} not found on Modrinth").into())
}

pub fn install_fabric_api(dir: &Path) -> Result<(PathBuf, Option<String>)> {
    let file = fetch_fabric_api_file()?;
    let dest = dir.join("mods").join(&file.filename);
    fs::create_dir_all(dir.join("mods"))?;
    if dest.exists() {
        if let Some(expected) = &file.sha512 {
            if util::sha512_file(&dest)? == *expected {
                eprintln!(
                    "Fabric API {} already exists and sha512 matches, skipping download.",
                    file.filename
                );
                return Ok((dest, file.sha512));
            }
        }
    }
    util::download_to(&file.url, &dest)?;
    if let Some(expected) = &file.sha512 {
        let actual = util::sha512_file(&dest)?;
        if actual != *expected {
            let _ = fs::remove_file(&dest);
            return Err(format!(
                "Fabric API sha512 mismatch (expected {expected}, got {actual}); file deleted"
            )
            .into());
        }
        eprintln!("sha512 Fabric API terverifikasi.");
    }
    Ok((dest, file.sha512))
}

pub fn install_core_mod(dir: &Path, explicit: Option<&Path>) -> Result<Option<PathBuf>> {
    let Some(src) = find_core_jar(explicit) else {
        eprintln!("warning: mchost-core jar not found (build it first: mods/mchost-core, see README). The server will still run without the mchost mod.");
        return Ok(None);
    };
    fs::create_dir_all(dir.join("mods"))?;
    let dest = dir.join("mods").join(src.file_name().unwrap_or_default());
    if src != dest {
        fs::copy(&src, &dest)?;
    }
    eprintln!("mod mchost-core installed: {}", dest.display());
    Ok(Some(dest))
}

fn write_start_scripts(dir: &Path, profile: MemoryProfile) -> Result<()> {
    let flags = profile.jvm_flags().join(" ");
    let sh = format!(
        "#!/bin/sh\n# Created by mchost — alternative way to run the server without the mchost binary.\ncd \"$(dirname \"$0\")\"\nexec java {flags} -jar fabric-server-launch.jar nogui\n"
    );
    let bat = format!(
        "@echo off\r\nrem Created by mchost — alternative way to run the server without the mchost binary.\r\ncd /d \"%~dp0\"\r\njava {flags} -jar fabric-server-launch.jar nogui\r\npause\r\n"
    );
    fs::write(dir.join("start.sh"), sh)?;
    fs::write(dir.join("start.bat"), bat)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let sh_path = dir.join("start.sh");
        if let Ok(meta) = fs::metadata(&sh_path) {
            let mut perms = meta.permissions();
            perms.set_mode(perms.mode() | 0o755);
            let _ = fs::set_permissions(&sh_path, perms);
        }
    }
    Ok(())
}

pub fn install(opts: &InstallOptions) -> Result<Manifest> {
    let java_line = util::require_java()?;
    eprintln!("Java OK: {java_line}");
    let dir = &opts.dir;
    fs::create_dir_all(dir.join("mods"))?;
    fs::create_dir_all(dir.join(".mchost-cache"))?;

    // 1) Fabric installer -> minecraft + loader, di folder instance.
    let installer_jar = dir
        .join(".mchost-cache")
        .join(format!("fabric-installer-{FABRIC_INSTALLER_VERSION}.jar"));
    if !installer_jar.exists() {
        util::download_to(&fabric_installer_url(), &installer_jar)?;
    }
    if find_launch_jar(dir).is_none() {
        eprintln!("Memasang Minecraft {MINECRAFT_VERSION} + Fabric Loader {FABRIC_LOADER_VERSION} (unduh pertama bisa beberapa menit)…");
        // current_dir(dir) di bawah membuat path relatif tak bisa ditemukan
        // java; pakai path absolut untuk jar installer.
        let installer_abs =
            fs::canonicalize(&installer_jar).unwrap_or_else(|_| installer_jar.clone());
        let status = Command::new("java")
            .arg("-jar")
            .arg(&installer_abs)
            .arg("server")
            .arg("-mcversion")
            .arg(MINECRAFT_VERSION)
            .arg("-loader")
            .arg(FABRIC_LOADER_VERSION)
            .arg("-downloadMinecraft")
            .current_dir(dir)
            .status()?;
        if !status.success() {
            return Err(format!("fabric-installer failed with status {status}").into());
        }
    } else {
        eprintln!(
            "Server launcher already exists in {}, skipping Minecraft download.",
            dir.display()
        );
    }
    if find_launch_jar(dir).is_none() {
        return Err("fabric-server-launch.jar not found after installation".into());
    }

    // 2) File konfigurasi.
    let wrote_eula = util::write_if_absent(&dir.join("eula.txt"), eula_txt(), false)?;
    if wrote_eula {
        eprintln!("eula.txt created (eula=true). By running it you agree to the Minecraft EULA — read https://www.minecraft.net/en-us/eula");
    }
    let settings = ServerSettings {
        name: opts.name.clone(),
        port: opts.port,
        max_players: opts.max_players,
        seed: opts.seed.clone(),
        profile: opts.profile,
        online_mode: opts.online_mode,
        gamemode: opts.gamemode.clone(),
        difficulty: opts.difficulty.clone(),
        hardcore: opts.hardcore,
    };
    let wrote_props = util::write_if_absent(
        &dir.join("server.properties"),
        &server_properties(&settings),
        opts.force_properties,
    )?;
    if wrote_props {
        eprintln!(
            "server.properties dibuat (profil {}: view-distance {}, simulation-distance {}).",
            opts.profile.label(),
            opts.profile.view_distance(),
            opts.profile.simulation_distance()
        );
    } else {
        eprintln!("server.properties already exists, not overwritten (use --force-properties to rewrite it).");
    }

    // 3) Mods.
    let mut api_sha: Option<String> = None;
    if opts.skip_fabric_api {
        eprintln!("--skip-fabric-api: melewati unduhan Fabric API.");
    } else {
        match install_fabric_api(dir) {
            Ok((_, sha)) => api_sha = sha,
            Err(e) => eprintln!("warning: Fabric API installation failed ({e}). The server may fail to start without the Fabric API."),
        }
    }
    let core_dest = install_core_mod(dir, opts.core_jar.as_deref())
        .ok()
        .flatten()
        .or_else(|| {
            eprintln!("fetching mchost-core from GitHub Releases…");
            match crate::ops::update_core_from_github(dir) {
                Ok(found) => found,
                Err(e) => {
                    eprintln!("warning: mchost-core download failed ({e}).");
                    None
                }
            }
        });
    let core_sha = match &core_dest {
        Some(p) => util::sha256_file(p).ok(),
        None => None,
    };
    write_start_scripts(dir, opts.profile)?;

    // 4) Bersihkan cache installer agar footprint kecil.
    let _ = fs::remove_file(&installer_jar);
    if let Ok(entries) = fs::read_dir(dir.join(".mchost-cache")) {
        for e in entries.flatten() {
            let _ = fs::remove_file(e.path());
        }
    }
    let _ = fs::remove_dir(dir.join(".mchost-cache"));

    let manifest = Manifest {
        mchost: MCHOST_VERSION.to_string(),
        minecraft: MINECRAFT_VERSION.to_string(),
        fabric_loader: FABRIC_LOADER_VERSION.to_string(),
        fabric_installer: FABRIC_INSTALLER_VERSION.to_string(),
        fabric_api: FABRIC_API_VERSION.to_string(),
        memory_profile: opts.profile.label().to_string(),
        created_utc: util::timestamp_now(),
        core_mod_jar: core_dest.map(|p| {
            p.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string()
        }),
        fabric_api_sha512: api_sha,
        core_mod_sha256: core_sha,
        public_address: opts
            .public_address
            .as_ref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        address_verify_token: None,
        address_verified_host: None,
        address_verified_utc: None,
        template: Some(opts.template_name.clone()),
        schedules: Vec::new(),
        schedule_last_run: std::collections::BTreeMap::new(),
    };
    manifest.save(dir)?;
    let shown_address = match &manifest.public_address {
        Some(addr) => util::format_player_address(addr, opts.port),
        None => format!("IP-server:{}", opts.port),
    };
    eprintln!(
        "Done. Run: mchost run --dir {}\nPlayers join with stock Minecraft Java {MINECRAFT_VERSION} at: {} (omit the port for 25565, or set/change it anytime: mchost address --dir {} --set <domain-or-ip>).",
        dir.display(),
        shown_address,
        dir.display()
    );
    if let Some(addr) = &manifest.public_address {
        let a = util::analyze_player_address(addr, opts.port);
        if a.is_ip {
            eprintln!("Address is an IP literal; no DNS needed. Make sure it is this server's public IP and the port is open.");
        } else if a.resolved.is_empty() {
            eprintln!("warning: domain {addr} does not resolve right now. Add an A/AAAA record at your DNS provider pointing to the server's public IP, then check again with `mchost address --check`.");
        } else {
            eprintln!(
                "DNS {addr} ter-resolve ke: {} (lanjut verifikasi kepemilikan: mchost address --dir {} --verify lalu --check).",
                a.resolved.iter().map(|ip| ip.to_string()).collect::<Vec<_>>().join(", "),
                dir.display()
            );
        }
    }
    Ok(manifest)
}

/// Salin aplikasi ke folder portable: semua data ikut tinggal di folder itu.
pub fn make_portable(folder: &Path) -> Result<()> {
    fs::create_dir_all(folder)?;
    let (exe_name, launcher, script) = if cfg!(windows) {
        (
            "mchost.exe",
            "Open Panel.bat",
            "@echo off\r\ncd /d \"%~dp0\"\r\nmchost.exe ui --open\r\npause\r\n",
        )
    } else {
        (
            "mchost",
            "open-panel.sh",
            "#!/bin/sh\ncd \"$(dirname \"$0\")\"\nexec ./mchost ui --open\n",
        )
    };
    let me = std::env::current_exe()?;
    let dest = folder.join(exe_name);
    if fs::canonicalize(&dest).ok() != fs::canonicalize(&me).ok() {
        fs::copy(&me, &dest)?;
    }
    if let Some(jar) = find_core_jar(None) {
        let dist = folder.join("dist");
        fs::create_dir_all(&dist)?;
        let to = dist.join(jar.file_name().unwrap_or_default());
        if fs::canonicalize(&to).ok() != fs::canonicalize(&jar).ok() {
            fs::copy(&jar, to)?;
        }
    }
    fs::write(folder.join(util::PORTABLE_MARKER), "")?;
    fs::write(folder.join(launcher), script)?;
    println!(
        "portable ready at {} — open it via \"{launcher}\".",
        folder.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_jar_search_prefers_explicit_file() {
        let base = std::env::temp_dir().join(format!("mchost-core-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let jar = base.join("mchost-core-0.0.01.jar");
        fs::write(&jar, b"jar").unwrap();
        assert_eq!(find_core_jar(Some(&jar)).as_deref(), Some(jar.as_path()));
        let _ = fs::remove_dir_all(&base);
    }
}
