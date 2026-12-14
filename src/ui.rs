//! Panel kontrol web lokal (`mchost ui`).
//!
//! Server HTTP mini di atas `std::net::TcpListener`, bind HANYA ke
//! 127.0.0.1 (tidak pernah ke jaringan luar). Satu halaman HTML embedded
//! (`src/ui.html`) + API JSON bertoken per-sesi:
//!   GET  /              halaman panel
//!   GET  /api/status    status instance + alamat pemain (IP utuh di API,
//!                       halaman menyamarkannya secara default)
//!   GET  /api/logs?n=   ekor log server yang dikelola panel ini
//!   POST /api/start     mulai proses Minecraft (dikelola panel ini)
//!   POST /api/stop      kirim `stop` sopan ke proses tsb
//!   POST /api/console   {"cmd": "..."} satu baris perintah ke konsol server
//!
//! Panel ini tidak mengambil alih `mchost run` yang berjalan di terminal
//! lain; keduanya bisa hidup berdampingan (dua proses Java berbeda tidak
//! akan bentrok selama port Minecraft-nya beda instance).

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use serde_json::json;

use crate::install::{find_launch_jar, Manifest};
use crate::profile::MemoryProfile;
use crate::util::{self, Result};

const UI_HTML: &str = include_str!("ui.html");
const MAX_LOG_LINES: usize = 500;

struct Managed {
    child: Child,
    stdin: Arc<Mutex<Option<std::process::ChildStdin>>>,
}

struct State {
    dir: PathBuf,
    token: String,
    managed: Mutex<Option<Managed>>,
    lines: Arc<Mutex<VecDeque<String>>>,
}

fn reap(state: &State) -> bool {
    let mut guard = state.managed.lock().unwrap_or_else(|p| p.into_inner());
    match guard.as_mut() {
        Some(m) => match m.child.try_wait() {
            Ok(Some(_)) => {
                *guard = None;
                false
            }
            Ok(None) => true,
            Err(_) => {
                *guard = None;
                false
            }
        },
        None => false,
    }
}

fn push_line(lines: &Arc<Mutex<VecDeque<String>>>, line: String) {
    if let Ok(mut g) = lines.lock() {
        while g.len() >= MAX_LOG_LINES {
            g.pop_front();
        }
        g.push_back(line.trim_end().to_string());
    }
}

fn start_server(state: &State) -> std::result::Result<String, String> {
    if reap(state) {
        return Ok("server sudah berjalan (dikelola panel)".to_string());
    }
    let jar = find_launch_jar(&state.dir).ok_or_else(|| {
        format!(
            "{} belum terpasang; jalankan mchost install dulu",
            state.dir.display()
        )
    })?;
    util::require_java().map_err(|e| e.to_string())?;
    let profile = Manifest::load(&state.dir)
        .ok()
        .and_then(|m| MemoryProfile::parse(&m.memory_profile).ok())
        .unwrap_or(MemoryProfile::Default1g);
    let jar_abs = std::fs::canonicalize(&jar).unwrap_or(jar);
    let mut child = Command::new("java")
        .args(profile.jvm_flags())
        .arg("-jar")
        .arg(&jar_abs)
        .arg("nogui")
        .current_dir(&state.dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("gagal menjalankan java: {e}"))?;
    let stdin = Arc::new(Mutex::new(child.stdin.take()));
    if let Some(out) = child.stdout.take() {
        let lines = Arc::clone(&state.lines);
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(|r| r.ok()) {
                push_line(&lines, line);
            }
        });
    }
    if let Some(err) = child.stderr.take() {
        let lines = Arc::clone(&state.lines);
        std::thread::spawn(move || {
            for line in BufReader::new(err).lines().map_while(|r| r.ok()) {
                push_line(&lines, line);
            }
        });
    }
    push_line(
        &state.lines,
        "[mchost-ui] server dimulai via panel web".to_string(),
    );
    *state.managed.lock().unwrap_or_else(|p| p.into_inner()) = Some(Managed { child, stdin });
    Ok("server dimulai; pantau log di bawah sampai 'Done'".to_string())
}

fn write_console(state: &State, cmd: &str) -> std::result::Result<(), String> {
    let clean: String = cmd.chars().filter(|c| *c != '\n' && *c != '\r').collect();
    let clean = clean.trim();
    if clean.is_empty() {
        return Err("perintah kosong".to_string());
    }
    let mut guard = state.managed.lock().unwrap_or_else(|p| p.into_inner());
    let managed = guard.as_mut().ok_or("server tidak berjalan di panel ini")?;
    let mut slot = managed.stdin.lock().unwrap_or_else(|p| p.into_inner());
    let stdin = slot.as_mut().ok_or("stdin server sudah tertutup")?;
    writeln!(stdin, "{clean}").map_err(|e| e.to_string())?;
    stdin.flush().map_err(|e| e.to_string())?;
    Ok(())
}

fn stop_server(state: &State) -> std::result::Result<String, String> {
    if !reap(state) {
        return Ok("server memang tidak sedang berjalan di panel ini".to_string());
    }
    write_console(state, "stop")?;
    Ok("perintah stop dikirim; tunggu proses selesai (log 'Stopping')".to_string())
}

fn status_json(state: &State, port: u16) -> serde_json::Value {
    let running = reap(state);
    let props = util::read_properties(&state.dir.join("server.properties"));
    let manifest = Manifest::load(&state.dir).ok();
    let (lan, dns_line, own_line, custom) = match &manifest {
        Some(m) => {
            let lan_ip = util::local_ip().unwrap_or_else(|| "?".to_string());
            let dns = m
                .public_address
                .as_ref()
                .map(|a| crate::ops::address_dns_line(a, port));
            let own = m
                .public_address
                .as_ref()
                .map(|a| crate::ops::verified_line(m, a));
            (
                Some(format!("{lan_ip}:{port}")),
                dns,
                own,
                m.public_address.clone(),
            )
        }
        None => (None, None, None, None),
    };
    let mut mods: Vec<String> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(state.dir.join("mods")) {
        for e in entries.flatten() {
            mods.push(e.file_name().to_string_lossy().to_string());
        }
    }
    mods.sort();
    let footprint_mb = (util::dir_size(&state.dir) as f64 / 1_000_000.0 * 10.0).round() / 10.0;
    json!({
        "managedRunning": running,
        "lanAddress": lan,
        "customAddress": custom,
        "dnsLine": dns_line,
        "ownershipLine": own_line,
        "instance": {
            "dir": state.dir.to_string_lossy(),
            "mchost": manifest.as_ref().map(|m| m.mchost.clone()),
            "minecraft": manifest.as_ref().map(|m| m.minecraft.clone()),
            "fabric_loader": manifest.as_ref().map(|m| m.fabric_loader.clone()),
            "fabric_api": manifest.as_ref().map(|m| m.fabric_api.clone()),
            "memory_profile": manifest.as_ref().map(|m| m.memory_profile.clone()),
            "core_mod_jar": manifest.as_ref().and_then(|m| m.core_mod_jar.clone()),
            "motd": props.get("motd").cloned().unwrap_or_default(),
            "port": port,
            "footprintMb": footprint_mb,
            "mods": mods,
        }
    })
}

fn respond(stream: &mut TcpStream, code: u16, content_type: &str, body: &str) {
    let status = match code {
        200 => "OK",
        401 => "Unauthorized",
        404 => "Not Found",
        409 => "Conflict",
        _ => "Error",
    };
    let _ = write!(
        stream,
        "HTTP/1.1 {code} {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.flush();
}

fn json_body(v: &serde_json::Value) -> String {
    v.to_string()
}

fn handle(mut stream: TcpStream, state: &State) {
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(10)));
    let mut reader = match stream.try_clone() {
        Ok(s) => BufReader::new(s),
        Err(_) => return,
    };
    let mut first = String::new();
    if reader.read_line(&mut first).is_err() {
        return;
    }
    let mut content_length: usize = 0;
    let mut token_header = String::new();
    loop {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let t = line.trim_end();
                if t.is_empty() {
                    break;
                }
                if let Some((k, v)) = t.split_once(':') {
                    if k.eq_ignore_ascii_case("content-length") {
                        content_length = v.trim().parse().unwrap_or(0);
                    }
                    if k.eq_ignore_ascii_case("x-mchost-token") {
                        token_header = v.trim().to_string();
                    }
                }
            }
        }
    }
    let mut body = vec![0u8; content_length.min(64 * 1024)];
    let _ = reader.read_exact(&mut body);
    let body_text = String::from_utf8_lossy(&body).to_string();

    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("");
    let raw_path = parts.next().unwrap_or("/");
    let (path, query) = match raw_path.split_once('?') {
        Some((p, q)) => (p, q),
        None => (raw_path, ""),
    };

    if method == "GET" && (path == "/" || path == "/index.html") {
        respond(&mut stream, 200, "text/html; charset=utf-8", UI_HTML);
        return;
    }

    if path.starts_with("/api/") {
        if token_header != state.token {
            respond(
                &mut stream,
                401,
                "application/json",
                &json_body(
                    &json!({"message": "token tidak valid; buka URL yang dicetak mchost ui"}),
                ),
            );
            return;
        }
        let props = util::read_properties(&state.dir.join("server.properties"));
        let port: u16 = props
            .get("server-port")
            .and_then(|v| v.parse().ok())
            .unwrap_or(25565);
        match (method, path) {
            ("GET", "/api/status") => {
                respond(
                    &mut stream,
                    200,
                    "application/json",
                    &json_body(&status_json(state, port)),
                );
            }
            ("GET", "/api/logs") => {
                let n: usize = query
                    .split('&')
                    .find_map(|kv| kv.strip_prefix("n=").and_then(|v| v.parse().ok()))
                    .unwrap_or(250)
                    .min(MAX_LOG_LINES);
                let lines: Vec<String> = match state.lines.lock() {
                    Ok(g) => g.iter().rev().take(n).rev().cloned().collect(),
                    Err(p) => p.into_inner().iter().rev().take(n).rev().cloned().collect(),
                };
                respond(
                    &mut stream,
                    200,
                    "application/json",
                    &json_body(&json!({"lines": lines})),
                );
            }
            ("POST", "/api/start") => match start_server(state) {
                Ok(msg) => respond(
                    &mut stream,
                    200,
                    "application/json",
                    &json_body(&json!({"message": msg})),
                ),
                Err(e) => respond(
                    &mut stream,
                    409,
                    "application/json",
                    &json_body(&json!({"message": e})),
                ),
            },
            ("POST", "/api/stop") => match stop_server(state) {
                Ok(msg) => respond(
                    &mut stream,
                    200,
                    "application/json",
                    &json_body(&json!({"message": msg})),
                ),
                Err(e) => respond(
                    &mut stream,
                    409,
                    "application/json",
                    &json_body(&json!({"message": e})),
                ),
            },
            ("POST", "/api/console") => {
                let cmd = serde_json::from_str::<serde_json::Value>(&body_text)
                    .ok()
                    .and_then(|v| v.get("cmd").and_then(|c| c.as_str()).map(str::to_string))
                    .unwrap_or_default();
                match write_console(state, &cmd) {
                    Ok(()) => respond(
                        &mut stream,
                        200,
                        "application/json",
                        &json_body(&json!({"message": "terkirim"})),
                    ),
                    Err(e) => respond(
                        &mut stream,
                        409,
                        "application/json",
                        &json_body(&json!({"message": e})),
                    ),
                }
            }
            _ => respond(
                &mut stream,
                404,
                "application/json",
                &json_body(&json!({"message": "rute tidak dikenal"})),
            ),
        }
        return;
    }

    respond(&mut stream, 404, "text/plain", "tidak ditemukan");
}

fn open_browser(url: &str) {
    #[cfg(windows)]
    {
        let _ = Command::new("cmd").args(["/C", "start", "", url]).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(url).spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}

/// Jalankan panel web lokal. Ctrl+C menghentikan panel (proses Minecraft
/// yang dikelola panel ikut berisiko yatim — stop server dulu dari panel).
pub fn serve(dir: &Path, port: u16, open: bool) -> Result<()> {
    util::require_java().ok();
    let token = util::verification_token();
    let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|e| {
        format!("gagal bind 127.0.0.1:{port} ({e}); port mungkin dipakai aplikasi lain")
    })?;
    let url = format!("http://127.0.0.1:{port}/?t={token}");
    println!("mchost UI (web lokal, hanya 127.0.0.1):");
    println!("  {url}");
    println!("instance : {}", dir.display());
    println!(
        "Catatan: panel ini hanya bisa dibuka dari mesin ini lewat URL di atas (token per-sesi)."
    );
    println!("Jangan teruskan port panel ini ke internet. Hentikan dengan Ctrl+C setelah server distop dari panel.");
    if open {
        open_browser(&url);
    }
    let state = State {
        dir: dir.to_path_buf(),
        token,
        managed: Mutex::new(None),
        lines: Arc::new(Mutex::new(VecDeque::new())),
    };
    for stream in listener.incoming() {
        match stream {
            Ok(s) => handle(s, &state),
            Err(e) => eprintln!("mchost-ui: koneksi gagal: {e}"),
        }
    }
    Ok(())
}
