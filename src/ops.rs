use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};

use crate::install::{find_launch_jar, install_core_mod, install_fabric_api, Manifest};
use crate::pins::*;
use crate::util::{self, Result};

fn server_port_of(dir: &Path) -> u16 {
    util::read_properties(&dir.join("server.properties"))
        .get("server-port")
        .and_then(|v| v.parse().ok())
        .unwrap_or(25565)
}

pub(crate) fn address_dns_line(addr: &str, port: u16) -> String {
    let a = util::analyze_player_address(addr, port);
    if a.is_ip {
        format!("[IP] {} adalah IP literal (tidak perlu DNS)", a.host)
    } else if a.resolved.is_empty() {
        format!(
            "[BELUM] {} belum ter-resolve — tambah A/AAAA record ke IP publik server",
            a.host
        )
    } else {
        format!(
            "[OK] {} -> {}",
            a.host,
            a.resolved
                .iter()
                .map(|ip| ip.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )
    }
}

/// Cocokkan jawaban DNS-over-HTTPS: A = IP persis; SRV = port dan target.
fn dns_matches(json: &str, kind: u64, want: &str) -> bool {
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    v["Answer"].as_array().is_some_and(|a| {
        a.iter().any(|r| {
            let data = r["data"].as_str().unwrap_or("").trim_end_matches('.');
            let data = if kind == 33 {
                data.splitn(3, ' ').nth(2).unwrap_or("")
            } else {
                data
            };
            r["type"].as_u64() == Some(kind) && data.eq_ignore_ascii_case(want)
        })
    })
}

fn http_text(url: &str) -> Result<String> {
    let mut res = ureq::get(url)
        .header("accept", "application/dns-json")
        .header("user-agent", crate::pins::USER_AGENT)
        .call()
        .map_err(|e| format!("gagal menghubungi {url}: {e}"))?;
    Ok(res.body_mut().read_to_string().map_err(|e| e.to_string())?)
}

/// Satu perintah: tampilkan record DNS yang harus dibuat, cek, lalu simpan.
pub fn domain(dir: &Path, name: &str, tunnel: Option<String>) -> Result<()> {
    let name = name.trim().trim_end_matches('.').to_ascii_lowercase();
    let valid = |s: &str| {
        s.contains('.')
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
    };
    if !valid(&name) {
        return Err(format!("nama domain tidak valid: {name}").into());
    }
    let mut m = Manifest::load(dir)?;
    let port = server_port_of(dir);
    let mut checks: Vec<(String, u64, String)> = Vec::new();
    println!("Buat record ini di panel DNS domainmu (TTL 300, proxy Cloudflare MATI):\n");
    let srv_name = format!("_minecraft._tcp.{name}");
    match tunnel {
        Some(t) => {
            let (host, p) = t
                .rsplit_once(':')
                .and_then(|(h, p)| Some((h.to_ascii_lowercase(), p.parse::<u16>().ok()?)))
                .filter(|(h, _)| valid(h))
                .ok_or("format --tunnel harus host:port (salin dari dashboard tunnel)")?;
            println!("  SRV  {srv_name}  prioritas 0  bobot 5  port {p}  target {host}");
            checks.push((srv_name, 33, format!("{p} {host}")));
        }
        None => {
            let ip = http_text("https://api.ipify.org")?.trim().to_string();
            ip.parse::<std::net::Ipv4Addr>()
                .map_err(|_| "IP publik tidak terbaca")?;
            println!("  A    {name}  ->  {ip}");
            checks.push((name.clone(), 1, ip));
            if port != 25565 {
                println!("  SRV  {srv_name}  prioritas 0  bobot 5  port {port}  target {name}");
                checks.push((srv_name, 33, format!("{port} {name}")));
            }
            println!("\nTeruskan port {port}/TCP di router ke PC ini. Kalau IP WAN di router");
            println!("berbeda dengan IP di atas, kamu kena CGNAT: pakai mode --tunnel.");
        }
    }
    let mut ok = true;
    for (n, kind, want) in &checks {
        let body = http_text(&format!(
            "https://cloudflare-dns.com/dns-query?name={n}&type={kind}"
        ))?;
        let hit = dns_matches(&body, *kind, want);
        ok &= hit;
        println!("{} {n}", if hit { "[OK]   " } else { "[BELUM]" });
    }
    m.public_address = Some(name.clone());
    m.address_verified_host = ok.then(|| name.clone());
    m.address_verified_utc = ok.then(util::timestamp_now);
    m.save(dir)?;
    if ok {
        println!("\nDNS sudah benar. Nyalakan server, lalu tes dari data seluler: {name}");
    } else {
        println!(
            "\nRecord belum terlihat. Tunggu beberapa menit, lalu jalankan perintah yang sama."
        );
    }
    Ok(())
}

pub(crate) fn verified_line(m: &Manifest, addr: &str) -> String {
    let (host, _) = util::split_player_address(addr);
    match &m.address_verified_host {
        Some(h) if *h == host => format!(
            "[TERVERIFIKASI] kontrol DNS {host} terbukti (dikonfirmasi {})",
            m.address_verified_utc.as_deref().unwrap_or("?")
        ),
        _ => "[BELUM] belum ada bukti kontrol DNS — jalankan `mchost domain <namadomain>`"
            .to_string(),
    }
}

fn print_dns_guidance(addr: &str, port: u16) {
    let a = util::analyze_player_address(addr, port);
    if a.is_ip {
        println!("alamat berupa IP literal: tidak ada DNS yang dicek. IP ini harus IP publik mesin server dan port {port} harus terbuka dari internet.");
        return;
    }
    println!("dns {}: {}", a.host, address_dns_line(addr, port));
    if a.resolved.is_empty() {
        println!("  -> di panel DNS domainmu tambahkan: A {} -> <IP publik servermu> (atau AAAA untuk IPv6), TTL 300. Tunggu propagasi, lalu cek lagi.", a.host);
    }
    println!("  -> bukti kepemilikan/kontrol DNS: mchost address --verify (pasang TXT _mchost-verify.{}) lalu --check", a.host);
}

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
    if let Ok(m) = Manifest::load(dir) {
        if let Some(addr) = &m.public_address {
            println!("dns custom   : {}", address_dns_line(addr, port));
            println!("kepemilikan  : {}", verified_line(&m, addr));
        }
    }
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

/// Baris "label : nilai" rata, dibungkus 92 kolom dengan indentasi gantung.
fn kv(label: &str, value: impl std::fmt::Display) {
    let mut line = String::new();
    let mut lines = Vec::new();
    for word in value.to_string().split_whitespace() {
        if !line.is_empty() && line.chars().count() + word.chars().count() > 73 {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    lines.push(line);
    for (i, l) in lines.iter().enumerate() {
        let (k, sep) = if i == 0 { (label, ":") } else { ("", " ") };
        println!("  {k:<14} {sep} {}", paint("33", "[BELUM]", l));
    }
}

/// Warnai hanya di terminal yang pasti paham ANSI; hormati NO_COLOR.
fn paint(code: &str, needle: &str, text: &str) -> String {
    use std::io::IsTerminal;
    let ansi = std::io::stdout().is_terminal()
        && std::env::var_os("NO_COLOR").is_none()
        && (!cfg!(windows) || std::env::var_os("WT_SESSION").is_some());
    if ansi {
        text.replace(needle, &format!("\x1b[{code}m{needle}\x1b[0m"))
    } else {
        text.to_string()
    }
}

fn head(title: &str) {
    println!("\n{}", paint("1;36", title, title));
}

pub fn status(dir: &Path) -> Result<()> {
    let props = util::read_properties(&dir.join("server.properties"));
    let port = props
        .get("server-port")
        .cloned()
        .unwrap_or_else(|| "25565".into());
    let motd = props.get("motd").cloned().unwrap_or_default();
    let up = std::net::TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], port.parse().unwrap_or(25565))),
        std::time::Duration::from_millis(400),
    )
    .is_ok();
    let local = util::local_ip().unwrap_or_else(|| "?".into());
    head("Status instance");
    kv("folder", format_args!("{}", dir.display()));
    match Manifest::load(dir) {
        Ok(m) => {
            kv(
                "mchost",
                format_args!(
                    "{} (instance dipasang dengan {})",
                    crate::pins::MCHOST_VERSION,
                    m.mchost
                ),
            );
            kv("minecraft", format_args!("{}", m.minecraft));
            kv("fabric loader", format_args!("{}", m.fabric_loader));
            kv("fabric api", format_args!("{}", m.fabric_api));
            kv("profil memori", format_args!("{}", m.memory_profile));
            kv(
                "mod mchost",
                format_args!(
                    "{}",
                    m.core_mod_jar.as_deref().unwrap_or("(tidak terpasang)")
                ),
            );
        }
        Err(_) => println!("(manifest tidak ada — instance belum dibuat mchost install)"),
    }
    kv("motd", format_args!("{motd}"));
    kv("server", if up { "berjalan" } else { "tidak berjalan" });
    kv("port", format_args!("{port}"));
    head("Alamat untuk pemain");
    kv("LAN/default", format_args!("{local}:{port}"));
    match Manifest::load(dir).ok() {
        Some(m) => match &m.public_address {
            Some(addr) => {
                let p: u16 = port.parse().unwrap_or(25565);
                kv("Custom", format_args!("{}  (dari mchost-manifest.json; ganti: mchost address --dir {} --set <alamat>)", util::format_player_address(addr, p), dir.display()));
                kv("DNS", format_args!("{}", address_dns_line(addr, p)));
                kv("Kepemilikan", format_args!("{}", verified_line(&m, addr)));
            }
            None => {
                kv(
                    "Custom",
                    format_args!(
                        "(belum diatur — mchost address --dir {} --set play.domainkamu.com)",
                        dir.display()
                    ),
                );
            }
        },
        None => {
            kv(
                "Custom",
                format_args!(
                    "(belum diatur — mchost address --dir {} --set play.domainkamu.com)",
                    dir.display()
                ),
            );
        }
    }
    kv(
        "Contoh",
        format_args!("play.smprumah.com (port 25565, tanpa :port) / 203.0.113.10:25566"),
    );
    kv("Internet", format_args!("teruskan port {port}/TCP di router/VPS ke mesin ini ({local}), lalu domain/IP publik menunjuk ke sana"));
    if dir.exists() {
        kv(
            "footprint",
            format_args!(
                "{} (target awal < 500 MB di luar world)",
                util::format_mb(util::dir_size(dir))
            ),
        );
        if let Ok(entries) = fs::read_dir(dir.join("mods")) {
            let jars: Vec<String> = entries
                .flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect();
            kv(
                "mods",
                format_args!(
                    "({}) {}",
                    jars.len(),
                    if jars.is_empty() {
                        "(kosong)".into()
                    } else {
                        jars.join(", ")
                    }
                ),
            );
        }
    }
    Ok(())
}

pub struct AddressCheckOutcome {
    pub messages: Vec<String>,
    pub verified: bool,
}

/// Buat (bila belum ada) token tantangan TXT untuk domain custom saat ini.
/// Dipakai CLI `--verify` dan API web `POST /api/address/verify`.
pub fn ensure_verify_challenge(
    dir: &Path,
) -> std::result::Result<(String, String, String), String> {
    let mut manifest = Manifest::load(dir).map_err(|e| {
        format!(
            "manifest tidak terbaca di {} ({e}); jalankan mchost install dulu",
            dir.display()
        )
    })?;
    let addr = manifest
        .public_address
        .clone()
        .ok_or("belum ada alamat custom; atur dulu dengan --set <domain>")?;
    let (host, _) = util::split_player_address(&addr);
    if host.parse::<std::net::IpAddr>().is_ok() {
        return Err("alamat saat ini IP literal, tidak ada DNS yang perlu diverifikasi".into());
    }
    if manifest.address_verify_token.is_none() {
        manifest.address_verify_token = Some(util::verification_token());
    }
    let token = manifest.address_verify_token.clone().unwrap_or_default();
    manifest.save(dir).map_err(|e| e.to_string())?;
    let challenge_host = format!("_mchost-verify.{host}");
    Ok((host, challenge_host, format!("mchost-verify={token}")))
}

/// Baca TXT tantangan + resolve A/AAAA + bandingkan IP publik mesin.
/// Dipakai CLI `--check` dan API web `POST /api/address/check`.
pub fn run_address_check(dir: &Path) -> std::result::Result<AddressCheckOutcome, String> {
    let port = server_port_of(dir);
    let mut manifest = Manifest::load(dir).map_err(|e| {
        format!(
            "manifest tidak terbaca di {} ({e}); jalankan mchost install dulu",
            dir.display()
        )
    })?;
    let addr = manifest
        .public_address
        .clone()
        .ok_or("belum ada alamat custom; atur dulu dengan --set <domain>")?;
    let token = manifest
        .address_verify_token
        .clone()
        .ok_or("token verifikasi belum dibuat; jalankan dulu --verify")?;
    let a = util::analyze_player_address(&addr, port);
    if a.is_ip {
        return Err("alamat saat ini IP literal, tidak ada DNS yang perlu dicek".into());
    }
    let challenge_host = format!("_mchost-verify.{}", a.host);
    let expected = format!("mchost-verify={token}");
    let txts = util::dns_txt_doh(&challenge_host).unwrap_or_default();
    let txt_ok = txts.iter().any(|t| t == &expected);
    let pubip = util::public_ip();

    let mut messages = vec![format!("== cek alamat {} (port {port}) ==", a.host)];
    messages.push(format!(
        "TXT {challenge_host}: {}",
        if txts.is_empty() {
            "[BELUM ADA] record tidak ditemukan (belum dipasang / belum terpropagasi)".to_string()
        } else if txt_ok {
            "[COCOK] token terbaca publik".to_string()
        } else {
            format!(
                "[ADA, ISI BEDA] terbaca: {} (harapkan: {expected})",
                txts.join(" | ")
            )
        }
    ));
    messages.push(format!(
        "DNS A/AAAA {}: {}",
        a.host,
        if a.resolved.is_empty() {
            "[BELUM] tidak ter-resolve/tidak terarah".to_string()
        } else {
            format!(
                "[OK] -> {}",
                a.resolved
                    .iter()
                    .map(|ip| ip.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
    ));
    match &pubip {
        Some(ip) => messages.push(format!(
            "IP publik mesin ini: {ip} -> DNS {} mengarah ke mesin ini",
            if a.resolved.contains(ip) {
                "[YA]"
            } else {
                "[TIDAK]"
            }
        )),
        None => messages.push(
            "IP publik mesin ini: tidak terdeteksi (offline / layanan deteksi gagal)".to_string(),
        ),
    }
    if !txt_ok {
        return Ok(AddressCheckOutcome {
            messages,
            verified: false,
        });
    }
    manifest.address_verified_host = Some(a.host.clone());
    manifest.address_verified_utc = Some(util::timestamp_now());
    manifest.save(dir).map_err(|e| e.to_string())?;
    messages.push(format!(
        "[TERVERIFIKASI] Kamu terbukti mengontrol DNS {}. Status sekarang menandainya terverifikasi.",
        a.host
    ));
    Ok(AddressCheckOutcome {
        messages,
        verified: true,
    })
}

/// Atur/hapus/daftarkan alamat custom pemain di manifest.
/// Alamat tidak ditulis ke server.properties (bukan bind address), tapi
/// sejak sekarang mchost juga memeriksa DNS-nya, dan dengan --verify/--check
/// membuktikan kontrol DNS lewat TXT challenge (_mchost-verify.<host>).
pub fn set_address(
    dir: &Path,
    set: Option<String>,
    clear: bool,
    verify: bool,
    check: bool,
) -> Result<()> {
    let load = || {
        Manifest::load(dir).map_err(|e| {
            format!(
                "manifest tidak terbaca di {} ({e}); jalankan mchost install dulu",
                dir.display()
            )
        })
    };
    let port = server_port_of(dir);

    if clear {
        let mut manifest = load()?;
        manifest.public_address = None;
        manifest.address_verify_token = None;
        manifest.address_verified_host = None;
        manifest.address_verified_utc = None;
        manifest.save(dir)?;
        println!("alamat custom dihapus. Status kembali menampilkan IP LAN + port.");
        return Ok(());
    }

    // --verify: buat token + cetak instruksi record TXT.
    if verify {
        let (host, challenge_host, txt_value) =
            ensure_verify_challenge(dir).map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        println!("Tambahkan record TXT berikut di panel DNS untuk {host}:");
        println!("  Host / Name : {challenge_host}");
        println!("  Type        : TXT");
        println!("  Value       : {txt_value}");
        println!("  TTL         : 300");
        println!(
            "Setelah tersimpan dan terpropagasi (biasanya <1 menit s.d. beberapa menit), jalankan:"
        );
        println!("  mchost address --dir {} --check", dir.display());
        println!("Kalau TXT itu terbaca publik, mchost mencatat bahwa kamu mengontrol DNS domain ini. Kepemilikan legal domain tetap ditentukan registrar/domain account-mu — mchost tidak bisa dan tidak mengklaim membuktikannya dari teks saja.");
        return Ok(());
    }

    // --check: baca TXT publik + resolve A/AAAA + bandingkan IP publik mesin.
    if check {
        let outcome =
            run_address_check(dir).map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        for m in &outcome.messages {
            println!("{m}");
        }
        if !outcome.verified {
            return Err("verifikasi belum lolos: pasang TXT dari --verify, tunggu propagasi, lalu --check lagi".into());
        }
        return Ok(());
    }

    let addr = set
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or("pakai --set <domain-atau-ip>, --verify, --check, atau --clear")?;
    let mut manifest = load()?;
    let (new_host, _) = util::split_player_address(&addr);
    let old_host = manifest
        .public_address
        .as_deref()
        .map(|o| util::split_player_address(o).0);
    if old_host.as_deref() != Some(new_host.as_str()) {
        // Ganti domain: tantangan & verifikasi lama tidak berlaku.
        manifest.address_verify_token = None;
        manifest.address_verified_host = None;
        manifest.address_verified_utc = None;
    }
    manifest.public_address = Some(addr.clone());
    manifest.save(dir)?;
    println!(
        "alamat pemain custom: {} (player mengetik ini di Minecraft). Ganti lagi kapan saja dengan perintah yang sama.",
        util::format_player_address(&addr, port)
    );
    print_dns_guidance(&addr, port);
    Ok(())
}

/// Cetak ekor `logs/latest.log`; dengan --follow terus mengikuti baris baru
/// (dipakai menu tray "Buka Konsol (CLI)" supaya log bisa dipantau dari
/// terminal biasa tanpa membuka web).
pub fn logs(dir: &Path, lines: usize, follow: bool) -> Result<()> {
    let path = dir.join("logs").join("latest.log");
    if !path.exists() {
        return Err(format!(
            "{} tidak ditemukan; server belum pernah jalan di {}",
            path.display(),
            dir.display()
        )
        .into());
    }
    let text = fs::read_to_string(&path)?;
    let all: Vec<&str> = text.lines().collect();
    let start = all.len().saturating_sub(lines);
    for line in &all[start..] {
        println!("{line}");
    }
    if follow {
        let mut pos = text.len() as u64;
        eprintln!("-- mengikuti {} (Ctrl+C untuk berhenti) --", path.display());
        loop {
            std::thread::sleep(std::time::Duration::from_millis(500));
            let Ok(meta) = fs::metadata(&path) else {
                continue;
            };
            if meta.len() < pos {
                pos = 0; // log dirotasi server
            }
            if meta.len() > pos {
                use std::io::{Read, Seek, SeekFrom};
                if let Ok(mut f) = fs::File::open(&path) {
                    if f.seek(SeekFrom::Start(pos)).is_ok() {
                        let mut chunk = String::new();
                        if f.read_to_string(&mut chunk).is_ok() {
                            for line in chunk.lines() {
                                println!("{line}");
                            }
                            pos = meta.len();
                        }
                    }
                }
            }
        }
    }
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

pub(crate) fn update_core_from_github(dir: &Path) -> Result<Option<PathBuf>> {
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

#[cfg(test)]
mod domain_tests {
    #[test]
    fn cocokkan_record() {
        let j = r#"{"Answer":[{"type":33,"data":"0 5 1234 a.playit.gg."}]}"#;
        assert!(super::dns_matches(j, 33, "1234 a.playit.gg"));
        assert!(!super::dns_matches(j, 33, "25565 a.playit.gg"));
        assert!(!super::dns_matches("{}", 1, "203.0.113.1"));
    }
}
