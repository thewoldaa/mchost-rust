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
        format!("[IP] {} is an IP literal (no DNS needed)", a.host)
    } else if a.resolved.is_empty() {
        format!(
            "[PENDING] {} does not resolve yet — add an A/AAAA record pointing to the server's public IP",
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
        .map_err(|e| format!("failed to contact {url}: {e}"))?;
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
        return Err(format!("invalid domain name: {name}").into());
    }
    let mut m = Manifest::load(dir)?;
    let port = server_port_of(dir);
    let mut checks: Vec<(String, u64, String)> = Vec::new();
    println!("Create these records in your domain's DNS panel (TTL 300, Cloudflare proxy OFF):\n");
    let srv_name = format!("_minecraft._tcp.{name}");
    match tunnel {
        Some(t) => {
            let (host, p) = t
                .rsplit_once(':')
                .and_then(|(h, p)| Some((h.to_ascii_lowercase(), p.parse::<u16>().ok()?)))
                .filter(|(h, _)| valid(h))
                .ok_or("--tunnel format must be host:port (copy it from your tunnel dashboard)")?;
            println!("  SRV  {srv_name}  priority 0  weight 5  port {p}  target {host}");
            checks.push((srv_name, 33, format!("{p} {host}")));
        }
        None => {
            let ip = http_text("https://api.ipify.org")?.trim().to_string();
            ip.parse::<std::net::Ipv4Addr>()
                .map_err(|_| "could not read the public IP")?;
            println!("  A    {name}  ->  {ip}");
            checks.push((name.clone(), 1, ip));
            if port != 25565 {
                println!("  SRV  {srv_name}  priority 0  weight 5  port {port}  target {name}");
                checks.push((srv_name, 33, format!("{port} {name}")));
            }
            println!("\nForward TCP port {port} on your router to this PC. If the router's WAN IP");
            println!("differs from the IP above, you are behind CGNAT: use --tunnel mode.");
        }
    }
    let mut ok = true;
    for (n, kind, want) in &checks {
        let body = http_text(&format!(
            "https://cloudflare-dns.com/dns-query?name={n}&type={kind}"
        ))?;
        let hit = dns_matches(&body, *kind, want);
        ok &= hit;
        println!("{} {n}", if hit { "[OK]   " } else { "[PENDING]" });
    }
    m.public_address = Some(name.clone());
    m.address_verified_host = ok.then(|| name.clone());
    m.address_verified_utc = ok.then(util::timestamp_now);
    m.save(dir)?;
    if ok {
        println!("\nDNS is correct. Start the server, then test from mobile data: {name}");
    } else {
        println!("\nRecord not visible yet. Wait a few minutes, then run the same command.");
    }
    Ok(())
}

pub(crate) fn verified_line(m: &Manifest, addr: &str) -> String {
    let (host, _) = util::split_player_address(addr);
    match &m.address_verified_host {
        Some(h) if *h == host => format!(
            "[VERIFIED] kontrol DNS {host} terbukti (dikonfirmasi {})",
            m.address_verified_utc.as_deref().unwrap_or("?")
        ),
        _ => "[PENDING] no proof of DNS control yet — run `mchost domain <domainname>`".to_string(),
    }
}

fn print_dns_guidance(addr: &str, port: u16) {
    let a = util::analyze_player_address(addr, port);
    if a.is_ip {
        println!("address is an IP literal: there is no DNS to check. This must be the server machine's public IP and port {port} must be open to the internet.");
        return;
    }
    println!("dns {}: {}", a.host, address_dns_line(addr, port));
    if a.resolved.is_empty() {
        println!("  -> in your domain's DNS panel add: A {} -> <your server's public IP> (or AAAA for IPv6), TTL 300. Wait for propagation, then check again.", a.host);
    }
    println!("  -> proof of DNS ownership/control: mchost address --verify (add the TXT _mchost-verify.{}) then --check", a.host);
}

pub fn doctor(dir: &Path) -> Result<()> {
    println!("== mchost doctor ==");
    println!("instance dir: {}", dir.display());
    match util::java_version() {
        Some((major, line)) => {
            let ok = major >= JAVA_MAJOR_MIN;
            println!(
                "java         : {} {}",
                if ok { "[OK]" } else { "[FAILED]" },
                line
            );
            if !ok {
                println!("               needs Java {}+", JAVA_MAJOR_MIN);
            }
        }
        None => println!(
            "java         : [FAILED] not found in PATH (needs Java {}+)",
            JAVA_MAJOR_MIN
        ),
    }
    match find_launch_jar(dir) {
        Some(jar) => println!("server jar   : [OK] {}", jar.display()),
        None => println!(
            "server jar   : [PENDING] run `mchost install --dir {}`",
            dir.display()
        ),
    }
    let props = util::read_properties(&dir.join("server.properties"));
    let port: u16 = props
        .get("server-port")
        .and_then(|v| v.parse().ok())
        .unwrap_or(25565);
    match TcpListener::bind(("0.0.0.0", port)) {
        Ok(_) => println!("port {port}     : [OK] free"),
        Err(e) => println!("port {port}     : [IN USE] {e}"),
    }
    let manifest_ok = Manifest::load(dir).is_ok();
    println!(
        "manifest     : {}",
        if manifest_ok {
            "[OK] mchost-manifest.json exists"
        } else {
            "[PENDING] not installed via mchost yet"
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
            "[OK] accepted"
        } else {
            "[PENDING] eula=true is missing"
        }
    );
    if dir.exists() {
        println!("footprint    : {}", util::format_mb(util::dir_size(dir)));
    }
    println!(
        "local ip     : {}",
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
        println!("  {k:<14} {sep} {}", paint("33", "[PENDING]", l));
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
                    "{} (installed with {})",
                    crate::pins::MCHOST_VERSION,
                    m.mchost
                ),
            );
            kv("minecraft", format_args!("{}", m.minecraft));
            kv("fabric loader", format_args!("{}", m.fabric_loader));
            kv("fabric api", format_args!("{}", m.fabric_api));
            kv("memory profile", format_args!("{}", m.memory_profile));
            kv(
                "mchost mod",
                format_args!("{}", m.core_mod_jar.as_deref().unwrap_or("(not installed)")),
            );
        }
        Err(_) => println!("(no manifest — this instance was not created with mchost install)"),
    }
    kv("motd", format_args!("{motd}"));
    kv("server", if up { "running" } else { "not running" });
    kv("port", format_args!("{port}"));
    head("Player addresses");
    kv("LAN/default", format_args!("{local}:{port}"));
    match Manifest::load(dir).ok() {
        Some(m) => match &m.public_address {
            Some(addr) => {
                let p: u16 = port.parse().unwrap_or(25565);
                kv("Custom", format_args!("{}  (from mchost-manifest.json; change: mchost address --dir {} --set <address>)", util::format_player_address(addr, p), dir.display()));
                kv("DNS", format_args!("{}", address_dns_line(addr, p)));
                kv("Ownership", format_args!("{}", verified_line(&m, addr)));
            }
            None => {
                kv(
                    "Custom",
                    format_args!(
                        "(not set yet — mchost address --dir {} --set play.yourdomain.com)",
                        dir.display()
                    ),
                );
            }
        },
        None => {
            kv(
                "Custom",
                format_args!(
                    "(not set yet — mchost address --dir {} --set play.yourdomain.com)",
                    dir.display()
                ),
            );
        }
    }
    kv(
        "Example",
        format_args!("play.yourserver.com (port 25565, no :port needed) / 203.0.113.10:25566"),
    );
    kv("Internet", format_args!("forward TCP port {port} on your router/VPS to this machine ({local}), then point your domain/public IP there"));
    if dir.exists() {
        kv(
            "footprint",
            format_args!(
                "{} (initial target < 500 MB excluding the world)",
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
                        "(empty)".into()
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
            "could not read manifest in {} ({e}); run mchost install first",
            dir.display()
        )
    })?;
    let addr = manifest
        .public_address
        .clone()
        .ok_or("no custom address yet; set one first with --set <domain>")?;
    let (host, _) = util::split_player_address(&addr);
    if host.parse::<std::net::IpAddr>().is_ok() {
        return Err("address is currently an IP literal; there is no DNS to verify".into());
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
            "could not read manifest in {} ({e}); run mchost install first",
            dir.display()
        )
    })?;
    let addr = manifest
        .public_address
        .clone()
        .ok_or("no custom address yet; set one first with --set <domain>")?;
    let token = manifest
        .address_verify_token
        .clone()
        .ok_or("verification token not created yet; run --verify first")?;
    let a = util::analyze_player_address(&addr, port);
    if a.is_ip {
        return Err("address is currently an IP literal; there is no DNS to check".into());
    }
    let challenge_host = format!("_mchost-verify.{}", a.host);
    let expected = format!("mchost-verify={token}");
    let txts = util::dns_txt_doh(&challenge_host).unwrap_or_default();
    let txt_ok = txts.iter().any(|t| t == &expected);
    let pubip = util::public_ip();

    let mut messages = vec![format!("== checking address {} (port {port}) ==", a.host)];
    messages.push(format!(
        "TXT {challenge_host}: {}",
        if txts.is_empty() {
            "[NOT FOUND] record not found (not added yet / not propagated yet)".to_string()
        } else if txt_ok {
            "[MATCH] token readable publicly".to_string()
        } else {
            format!(
                "[MISMATCH] terbaca: {} (harapkan: {expected})",
                txts.join(" | ")
            )
        }
    ));
    messages.push(format!(
        "DNS A/AAAA {}: {}",
        a.host,
        if a.resolved.is_empty() {
            "[PENDING] does not resolve / not pointing here".to_string()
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
            "This machine's public IP: {ip} -> DNS {} points to this machine",
            if a.resolved.contains(ip) {
                "[YES]"
            } else {
                "[NO]"
            }
        )),
        None => messages.push(
            "This machine's public IP: not detected (offline / detection service failed)"
                .to_string(),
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
        "[VERIFIED] Kamu terbukti mengontrol DNS {}. Status sekarang menandainya terverifikasi.",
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
                "could not read manifest in {} ({e}); run mchost install first",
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
        println!("custom address removed. Status shows the LAN IP + port again.");
        return Ok(());
    }

    // --verify: buat token + cetak instruksi record TXT.
    if verify {
        let (host, challenge_host, txt_value) =
            ensure_verify_challenge(dir).map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        println!("Add this TXT record in your DNS panel for {host}:");
        println!("  Host / Name : {challenge_host}");
        println!("  Type        : TXT");
        println!("  Value       : {txt_value}");
        println!("  TTL         : 300");
        println!("After saving and propagation (usually under a minute to a few minutes), run:");
        println!("  mchost address --dir {} --check", dir.display());
        println!("If that TXT is publicly readable, mchost records that you control this domain's DNS. Legal ownership of a domain is still determined by your registrar/domain account — mchost tidak bisa dan tidak mengklaim membuktikannya dari teks saja.");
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
            return Err("not verified yet: add the TXT from --verify, wait for propagation, then run --check again".into());
        }
        return Ok(());
    }

    let addr = set
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or("use --set <domain-or-ip>, --verify, --check, or --clear")?;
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
        "custom player address: {} (players type this in Minecraft). Change it anytime with the same command.",
        util::format_player_address(&addr, port)
    );
    print_dns_guidance(&addr, port);
    Ok(())
}

/// Cetak ekor `logs/latest.log`; dengan --follow terus mengikuti baris baru
/// (used by the tray "Open Console (CLI)" menu so the log can be watched from
/// terminal biasa tanpa membuka web).
pub fn logs(dir: &Path, lines: usize, follow: bool) -> Result<()> {
    let path = dir.join("logs").join("latest.log");
    if !path.exists() {
        return Err(format!(
            "{} not found; the server has never run in {}",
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
        eprintln!("-- following {} (Ctrl+C to stop) --", path.display());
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
        return Err(format!("instance folder {} does not exist", dir.display()).into());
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
        "backup done: {} ({}) — note: backups are safest while the server is stopped.",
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
        Ok((path, _)) => println!("fabric api updated: {}", path.display()),
        Err(e) => eprintln!("warning: Fabric API update failed ({e})"),
    }
    match update_core_from_github(dir) {
        Ok(Some(path)) => println!("mchost-core updated from GitHub: {}", path.display()),
        Ok(None) => {
            eprintln!("the GitHub release has no mchost-core asset yet; trying the local jar…");
            match install_core_mod(dir, core_jar.as_deref())? {
                Some(p) => println!("mchost-core (lokal): {}", p.display()),
                None => eprintln!("no local or GitHub mchost-core jar — the server will run without the mchost mod."),
            }
        }
        Err(e) => eprintln!(
            "warning: fetching mchost-core from GitHub failed ({e}); keeping the old jar."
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
