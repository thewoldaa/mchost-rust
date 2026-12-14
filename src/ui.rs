//! Local web control panel (`mchost ui`).
//!
//! A mini HTTP server on `std::net::TcpListener`, bound ONLY to 127.0.0.1
//! (never to an outside network). One embedded HTML page (`src/ui.html`)
//! plus a per-session token JSON API:
//!   GET  /              panel page
//!   GET  /api/status    instance status + player address (full IP in the API,
//!                       the page masks it by default)
//!   GET  /api/logs?n=   tail of the log of the server managed by this panel
//!   POST /api/start     start the Minecraft process (managed by this panel)
//!   POST /api/stop      send a polite `stop` to that process
//!   POST /api/console   {"cmd": "..."} one command line to the server console
//!
//! This panel does not take over a `mchost run` running in another terminal;
//! the two can coexist (two different Java processes only clash if their
//! Minecraft ports collide within the same instance).

use std::collections::{HashSet, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde_json::json;

use crate::install::{find_launch_jar, Manifest};
use crate::profile::MemoryProfile;
use crate::util::{self, Result};

const UI_HTML: &str = include_str!("ui.html");
const MAX_LOG_LINES: usize = 500;

struct Managed {
    child: Child,
    pid: u32,
    started: Instant,
    stdin: Arc<Mutex<Option<std::process::ChildStdin>>>,
}

pub(crate) struct State {
    dir: PathBuf,
    token: String,
    managed: Mutex<Option<Managed>>,
    lines: Arc<Mutex<VecDeque<String>>>,
    players: Arc<Mutex<HashSet<String>>>,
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

fn valid_player_name(s: &str) -> bool {
    (3..=16).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Catat baris log + lacak pemain online dari pesan join/leave/list vanilla.
fn ingest_line(
    lines: &Arc<Mutex<VecDeque<String>>>,
    players: &Arc<Mutex<HashSet<String>>>,
    raw: String,
) {
    let line = raw.trim_end().to_string();
    if let Some((_, rest)) = line.rsplit_once(": ") {
        let mut set = players.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(name) = rest.strip_suffix(" joined the game") {
            if valid_player_name(name) {
                set.insert(name.to_string());
            }
        } else if let Some(name) = rest.strip_suffix(" left the game") {
            set.remove(name);
        } else if let Some((_, names)) = rest.split_once("players online:") {
            set.clear();
            for n in names.split(',') {
                let n = n.trim();
                if valid_player_name(n) {
                    set.insert(n.to_string());
                }
            }
        }
    }
    push_line(lines, line);
}

/// RSS proses server (MB). Windows: working set via Psapi; Linux: /proc; lain: None.
fn rss_mb(pid: u32) -> Option<f64> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::ProcessStatus::{
            GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
        };
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return None;
            }
            let mut counters: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
            counters.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            let ok = GetProcessMemoryInfo(handle, &mut counters, counters.cb);
            CloseHandle(handle);
            if ok != windows_sys::Win32::Foundation::TRUE {
                return None;
            }
            Some(counters.WorkingSetSize as f64 / 1_000_000.0)
        }
    }
    #[cfg(target_os = "linux")]
    {
        let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("VmRSS:") {
                let kb: f64 = rest.split_whitespace().next()?.parse().ok()?;
                return Some(kb / 1000.0);
            }
        }
        None
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = pid;
        None
    }
}

/// Catat aktivitas panel ke <instance>/mchost-activity.log (untuk kartu Aktivitas di UI).
pub(crate) fn activity_log(dir: &Path, msg: &str) {
    let line = format!("{} {msg}\n", util::timestamp_now());
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("mchost-activity.log"))
    {
        let _ = f.write_all(line.as_bytes());
    }
}

fn start_server(state: &State) -> std::result::Result<String, String> {
    if reap(state) {
        return Ok("server already running (managed by this panel)".to_string());
    }
    let jar = find_launch_jar(&state.dir).ok_or_else(|| {
        format!(
            "{} is not installed yet; run mchost install first",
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
        .map_err(|e| format!("failed to launch java: {e}"))?;
    let pid = child.id();
    let stdin = Arc::new(Mutex::new(child.stdin.take()));
    if let Some(out) = child.stdout.take() {
        let lines = Arc::clone(&state.lines);
        let players = Arc::clone(&state.players);
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(|r| r.ok()) {
                ingest_line(&lines, &players, line);
            }
        });
    }
    if let Some(err) = child.stderr.take() {
        let lines = Arc::clone(&state.lines);
        let players = Arc::clone(&state.players);
        std::thread::spawn(move || {
            for line in BufReader::new(err).lines().map_while(|r| r.ok()) {
                ingest_line(&lines, &players, line);
            }
        });
    }
    push_line(
        &state.lines,
        "[mchost-ui] server started from the web panel".to_string(),
    );
    activity_log(&state.dir, "server started from the web panel");
    *state.managed.lock().unwrap_or_else(|p| p.into_inner()) = Some(Managed {
        child,
        pid,
        started: Instant::now(),
        stdin,
    });
    Ok("server starting; watch the log below until 'Done'".to_string())
}

fn write_console(state: &State, cmd: &str) -> std::result::Result<(), String> {
    let clean: String = cmd.chars().filter(|c| *c != '\n' && *c != '\r').collect();
    let clean = clean.trim();
    if clean.is_empty() {
        return Err("empty command".to_string());
    }
    let mut guard = state.managed.lock().unwrap_or_else(|p| p.into_inner());
    let managed = guard
        .as_mut()
        .ok_or("server is not running in this panel")?;
    let mut slot = managed.stdin.lock().unwrap_or_else(|p| p.into_inner());
    let stdin = slot.as_mut().ok_or("server stdin is already closed")?;
    writeln!(stdin, "{clean}").map_err(|e| e.to_string())?;
    stdin.flush().map_err(|e| e.to_string())?;
    Ok(())
}

pub(crate) fn stop_server(state: &State) -> std::result::Result<String, String> {
    if !reap(state) {
        return Ok("server is not running in this panel anyway".to_string());
    }
    write_console(state, "stop")?;
    activity_log(&state.dir, "server stopped from the panel");
    Ok(
        "stop command sent; wait for the process to finish (watch for 'Stopping' in the log)"
            .to_string(),
    )
}

#[cfg_attr(not(windows), expect(dead_code, reason = "dipakai mode tray Windows"))]
pub(crate) fn dir_of(state: &State) -> &Path {
    &state.dir
}

fn doctor_json(state: &State, port: u16) -> serde_json::Value {
    let mut checks = Vec::new();
    match util::java_version() {
        Some((major, line)) => checks.push(json!({
            "name": "Java", "ok": major >= crate::pins::JAVA_MAJOR_MIN,
            "detail": format!("{line} (butuh {}+)", crate::pins::JAVA_MAJOR_MIN),
        })),
        None => checks.push(json!({"name": "Java", "ok": false, "detail": "not found in PATH"})),
    }
    match find_launch_jar(&state.dir) {
        Some(jar) => checks.push(json!({"name": "Server jar", "ok": true, "detail": jar.display().to_string()})),
        None => checks.push(json!({"name": "Server jar", "ok": false, "detail": "not installed yet — use the Install Instance button / mchost install"})),
    }
    let port_free = std::net::TcpListener::bind(("0.0.0.0", port)).is_ok();
    checks.push(json!({
        "name": format!("Port {port}"),
        "ok": port_free,
        "detail": if port_free { "bebas" } else { "sedang dipakai proses lain" },
    }));
    match Manifest::load(&state.dir) {
        Ok(m) => {
            checks.push(json!({"name": "Manifest", "ok": true, "detail": format!("mchost {} / MC {}", m.mchost, m.minecraft)}));
            if let Some(addr) = &m.public_address {
                let line = crate::ops::address_dns_line(addr, port);
                let ok = line.starts_with("[OK]") || line.starts_with("[IP]");
                checks.push(json!({"name": "Custom address DNS", "ok": ok, "detail": line}));
                checks.push(json!({"name": "Ownership domain", "ok": m.address_verified_host.is_some(), "detail": crate::ops::verified_line(&m, addr)}));
            }
        }
        Err(_) => checks.push(json!({"name": "Manifest", "ok": false, "detail": "instance not installed via mchost yet"})),
    }
    let eula_ok = std::fs::read_to_string(state.dir.join("eula.txt"))
        .map(|t| t.contains("eula=true"))
        .unwrap_or(false);
    checks.push(json!({"name": "EULA", "ok": eula_ok, "detail": if eula_ok { "accepted" } else { "eula=true is missing" }}));
    checks.push(json!({"name": "Footprint", "ok": true, "detail": util::format_mb(util::dir_size(&state.dir))}));
    json!({"checks": checks})
}

fn set_custom_address(state: &State, addr: &str) -> std::result::Result<String, String> {
    let mut manifest = Manifest::load(&state.dir).map_err(|e| e.to_string())?;
    let (new_host, _) = util::split_player_address(addr);
    let old_host = manifest
        .public_address
        .as_deref()
        .map(|o| util::split_player_address(o).0);
    if old_host.as_deref() != Some(new_host.as_str()) {
        manifest.address_verify_token = None;
        manifest.address_verified_host = None;
        manifest.address_verified_utc = None;
    }
    manifest.public_address = Some(addr.to_string());
    manifest.save(&state.dir).map_err(|e| e.to_string())?;
    activity_log(
        &state.dir,
        &format!("custom address changed to {addr} from the web panel"),
    );
    Ok(addr.to_string())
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
    // Info hidup proses yang dikelola panel: pid, uptime, RSS.
    let (pid, uptime_sec) = {
        let mut guard = state.managed.lock().unwrap_or_else(|p| p.into_inner());
        match guard.as_mut() {
            Some(m) => match m.child.try_wait() {
                Ok(Some(_)) => {
                    *guard = None;
                    (None, None)
                }
                Ok(None) => (Some(m.pid), Some(m.started.elapsed().as_secs())),
                Err(_) => {
                    *guard = None;
                    (None, None)
                }
            },
            None => (None, None),
        }
    };
    let rss_mb = pid.and_then(rss_mb).map(|v| (v * 10.0).round() / 10.0);
    let mut player_names: Vec<String> = state
        .players
        .lock()
        .map(|g| g.iter().cloned().collect())
        .unwrap_or_default();
    player_names.sort();
    let heap_mb = manifest
        .as_ref()
        .and_then(|m| MemoryProfile::parse(&m.memory_profile).ok())
        .map(|p| p.heap_mb());
    let schedules: Vec<serde_json::Value> = manifest
        .as_ref()
        .map(|m| {
            m.schedules
                .iter()
                .map(|s| {
                    json!({
                        "id": s.id,
                        "label": s.label,
                        "action": s.action,
                        "everyHours": s.every_hours,
                        "command": s.command,
                        "enabled": s.enabled,
                        "lastRun": m.schedule_last_run.get(&s.id),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    json!({
        "managedRunning": running,
        "pins": {
            "mchost": crate::pins::MCHOST_VERSION,
            "minecraft": crate::pins::MINECRAFT_VERSION,
            "loader": crate::pins::FABRIC_LOADER_VERSION,
            "installer": crate::pins::FABRIC_INSTALLER_VERSION,
            "fabricApi": crate::pins::FABRIC_API_VERSION,
            "javaMin": crate::pins::JAVA_MAJOR_MIN,
        },
        "lanAddress": lan,
        "customAddress": custom,
        "dnsLine": dns_line,
        "ownershipLine": own_line,
        "playersOnline": player_names.len(),
        "players": player_names,
        "uptimeSec": uptime_sec,
        "rssMb": rss_mb,
        "heapMb": heap_mb,
        "schedules": schedules,
        "instance": {
            "dir": state.dir.to_string_lossy(),
            "mchost": crate::pins::MCHOST_VERSION,
            "installedWith": manifest.as_ref().map(|m| m.mchost.clone()),
            "minecraft": manifest.as_ref().map(|m| m.minecraft.clone()),
            "fabric_loader": manifest.as_ref().map(|m| m.fabric_loader.clone()),
            "fabric_api": manifest.as_ref().map(|m| m.fabric_api.clone()),
            "memory_profile": manifest.as_ref().map(|m| m.memory_profile.clone()),
            "template": manifest.as_ref().and_then(|m| m.template.clone()),
            "core_mod_jar": manifest.as_ref().and_then(|m| m.core_mod_jar.clone()),
            "motd": props.get("motd").cloned().unwrap_or_default(),
            "maxPlayers": props.get("max-players").and_then(|v| v.parse::<u64>().ok()),
            "port": port,
            "footprintMb": footprint_mb,
            "mods": mods,
        }
    })
}

/// Path di dalam folder instance untuk rel-path dari API. Menolak `..`,
/// drive, dan path yang lolos dari root setelah canonicalize.
fn sandbox_path(root: &Path, rel: &str) -> std::result::Result<PathBuf, String> {
    let root_c = std::fs::canonicalize(root).map_err(|e| e.to_string())?;
    let mut p = root_c.clone();
    for part in rel.replace('\\', "/").split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || part.contains(':') {
            return Err("path outside the instance folder".to_string());
        }
        p.push(part);
    }
    let target = std::fs::canonicalize(&p).map_err(|_| "not found".to_string())?;
    if !target.starts_with(&root_c) {
        return Err("path outside the instance folder".to_string());
    }
    Ok(target)
}

fn backups_root(dir: &Path) -> PathBuf {
    dir.parent().unwrap_or(Path::new(".")).join("backups")
}

fn list_backups(dir: &Path) -> Vec<serde_json::Value> {
    let root = backups_root(dir);
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&root) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                let name = e.file_name().to_string_lossy().to_string();
                out.push(json!({
                    "name": name,
                    "sizeMb": (util::dir_size(&p) as f64 / 1_000_000.0 * 10.0).round() / 10.0,
                }));
            }
        }
    }
    out.sort_by(|a, b| b["name"].as_str().cmp(&a["name"].as_str()));
    out
}

fn set_properties(dir: &Path, updates: &[(&str, &str)]) -> std::result::Result<(), String> {
    let path = dir.join("server.properties");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    for (key, value) in updates {
        let mut found = false;
        for line in lines.iter_mut() {
            if let Some((k, _)) = line.split_once('=') {
                if k.trim() == *key {
                    *line = format!("{key}={value}");
                    found = true;
                    break;
                }
            }
        }
        if !found {
            lines.push(format!("{key}={value}"));
        }
    }
    std::fs::write(&path, lines.join("\n") + "\n").map_err(|e| e.to_string())
}

/// Backup konsisten: bekukan autosave selama menyalin (diabaikan bila server mati).
fn safe_backup(state: &State) -> std::result::Result<(), String> {
    let live = write_console(state, "save-off").is_ok();
    if live {
        let _ = write_console(state, "save-all flush");
        std::thread::sleep(std::time::Duration::from_secs(3));
    }
    let out = crate::ops::backup(&state.dir, None).map_err(|e| e.to_string());
    if live {
        let _ = write_console(state, "save-on");
    }
    out
}

fn exec_schedule(state: &State, sched: &crate::install::Schedule) -> String {
    match sched.action.as_str() {
        "backup" => match safe_backup(state) {
            Ok(()) => format!("schedule '{}': backup completed", sched.label),
            Err(e) => format!("schedule '{}': backup failed: {e}", sched.label),
        },
        "command" => {
            let cmd = sched.command.clone().unwrap_or_default();
            match write_console(state, &cmd) {
                Ok(()) => format!("schedule '{}': command '{cmd}' sent", sched.label),
                Err(e) => format!(
                    "schedule '{}': command failed (is the server running?): {e}",
                    sched.label
                ),
            }
        }
        "restart" => {
            if reap(state) {
                let _ = stop_server(state);
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(90);
                while reap(state) && std::time::Instant::now() < deadline {
                    std::thread::sleep(std::time::Duration::from_secs(1));
                }
            }
            match start_server(state) {
                Ok(m) => format!("schedule '{}': restart: {m}", sched.label),
                Err(e) => format!("schedule '{}': restart failed: {e}", sched.label),
            }
        }
        other => format!("schedule '{}': unknown action '{other}'", sched.label),
    }
}

/// Thread penjadwal: cek manifest tiap 30 detik, jalankan yang jatuh tempo.
fn scheduler_loop(state: Arc<State>) {
    loop {
        std::thread::sleep(std::time::Duration::from_secs(30));
        let Ok(mut manifest) = Manifest::load(&state.dir) else {
            continue;
        };
        let now = util::timestamp_now();
        let now_unix = util::timestamp_to_unix(&now).unwrap_or(0);
        let mut changed = false;
        for sched in manifest.schedules.clone() {
            if !sched.enabled {
                continue;
            }
            let due = match manifest.schedule_last_run.get(&sched.id) {
                None => true,
                Some(last) => {
                    let last_unix = util::timestamp_to_unix(last).unwrap_or(0);
                    now_unix - last_unix >= (sched.every_hours as i64) * 3600
                }
            };
            if due {
                let msg = exec_schedule(&state, &sched);
                activity_log(&state.dir, &msg);
                manifest
                    .schedule_last_run
                    .insert(sched.id.clone(), now.clone());
                changed = true;
            }
        }
        if changed {
            let _ = manifest.save(&state.dir);
        }
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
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

fn handle(mut stream: TcpStream, state: &Arc<State>) {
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
                &json_body(&json!({"message": "invalid token; open the URL printed by mchost ui"})),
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
            ("POST", "/api/profile") => {
                let wanted = serde_json::from_str::<serde_json::Value>(&body_text)
                    .ok()
                    .and_then(|v| {
                        v.get("profile")
                            .and_then(|c| c.as_str())
                            .map(str::to_string)
                    })
                    .unwrap_or_default();
                match MemoryProfile::parse(&wanted) {
                    Ok(profile) => match Manifest::load(&state.dir) {
                        Ok(mut m) => {
                            m.memory_profile = profile.label().to_string();
                            match m.save(&state.dir) {
                                Ok(()) => respond(
                                    &mut stream,
                                    200,
                                    "application/json",
                                    &json_body(&json!({
                                        "message": format!("RAM profile changed to {} (applies next time the server starts)", profile.label()),
                                        "profile": profile.label(),
                                    })),
                                ),
                                Err(e) => respond(
                                    &mut stream,
                                    409,
                                    "application/json",
                                    &json_body(&json!({"message": e.to_string()})),
                                ),
                            }
                        }
                        Err(e) => respond(
                            &mut stream,
                            409,
                            "application/json",
                            &json_body(&json!({"message": e.to_string()})),
                        ),
                    },
                    Err(e) => respond(
                        &mut stream,
                        409,
                        "application/json",
                        &json_body(&json!({"message": e})),
                    ),
                }
            }
            ("POST", "/api/address/verify") => {
                match crate::ops::ensure_verify_challenge(&state.dir) {
                    Ok((host, challenge_host, txt_value)) => respond(
                        &mut stream,
                        200,
                        "application/json",
                        &json_body(&json!({
                            "host": host,
                            "challengeHost": challenge_host,
                            "txtValue": txt_value,
                            "message": format!("Tambahkan TXT {challenge_host} = {txt_value} di panel DNS-mu, tunggu terpropagasi, lalu klik Cek Verifikasi."),
                        })),
                    ),
                    Err(e) => respond(
                        &mut stream,
                        409,
                        "application/json",
                        &json_body(&json!({"message": e})),
                    ),
                }
            }
            ("POST", "/api/address/check") => match crate::ops::run_address_check(&state.dir) {
                Ok(outcome) => {
                    let code = if outcome.verified { 200 } else { 409 };
                    respond(
                        &mut stream,
                        code,
                        "application/json",
                        &json_body(&json!({
                            "verified": outcome.verified,
                            "messages": outcome.messages,
                            "message": if outcome.verified { "domain verified (DNS control proven)" } else { "not verified yet; see messages" },
                        })),
                    )
                }
                Err(e) => respond(
                    &mut stream,
                    409,
                    "application/json",
                    &json_body(&json!({"message": e})),
                ),
            },
            ("GET", "/api/files") => {
                let rel = query
                    .split('&')
                    .find_map(|kv| kv.strip_prefix("path="))
                    .unwrap_or("");
                let rel_decoded = percent_decode(rel);
                match sandbox_path(&state.dir, &rel_decoded) {
                    Ok(target) => {
                        if !target.is_dir() {
                            respond(
                                &mut stream,
                                409,
                                "application/json",
                                &json_body(&json!({"message": "not a folder"})),
                            );
                        } else {
                            let mut entries = Vec::new();
                            if let Ok(rd) = std::fs::read_dir(&target) {
                                for e in rd.flatten() {
                                    let p = e.path();
                                    let meta = e.metadata().ok();
                                    entries.push(json!({
                                        "name": e.file_name().to_string_lossy(),
                                        "dir": p.is_dir(),
                                        "size": meta.map(|m| m.len()).unwrap_or(0),
                                    }));
                                }
                            }
                            entries.sort_by(|a, b| {
                                b["dir"]
                                    .as_bool()
                                    .cmp(&a["dir"].as_bool())
                                    .then(a["name"].as_str().cmp(&b["name"].as_str()))
                            });
                            respond(
                                &mut stream,
                                200,
                                "application/json",
                                &json_body(&json!({"path": rel_decoded, "entries": entries})),
                            );
                        }
                    }
                    Err(e) => respond(
                        &mut stream,
                        409,
                        "application/json",
                        &json_body(&json!({"message": e})),
                    ),
                }
            }
            ("GET", "/api/file") => {
                let rel = query
                    .split('&')
                    .find_map(|kv| kv.strip_prefix("path="))
                    .unwrap_or("");
                let rel_decoded = percent_decode(rel);
                match sandbox_path(&state.dir, &rel_decoded) {
                    Ok(target) => {
                        let meta = std::fs::metadata(&target).ok();
                        if !target.is_file() {
                            respond(
                                &mut stream,
                                409,
                                "application/json",
                                &json_body(&json!({"message": "not a file"})),
                            );
                        } else if meta.map(|m| m.len()).unwrap_or(0) > 512 * 1024 {
                            respond(
                                &mut stream,
                                409,
                                "application/json",
                                &json_body(
                                    &json!({"message": "file too large to display (>512KB)"}),
                                ),
                            );
                        } else {
                            match std::fs::read(&target) {
                                Ok(bytes) if bytes[..bytes.len().min(8192)].contains(&0) => {
                                    respond(
                                        &mut stream,
                                        409,
                                        "application/json",
                                        &json_body(
                                            &json!({"message": "binary file, not displayed"}),
                                        ),
                                    )
                                }
                                Ok(bytes) => respond(
                                    &mut stream,
                                    200,
                                    "application/json",
                                    &json_body(
                                        &json!({"path": rel_decoded, "content": String::from_utf8_lossy(&bytes)}),
                                    ),
                                ),
                                Err(e) => respond(
                                    &mut stream,
                                    409,
                                    "application/json",
                                    &json_body(&json!({"message": e.to_string()})),
                                ),
                            }
                        }
                    }
                    Err(e) => respond(
                        &mut stream,
                        409,
                        "application/json",
                        &json_body(&json!({"message": e})),
                    ),
                }
            }
            ("GET", "/api/backups") => {
                respond(
                    &mut stream,
                    200,
                    "application/json",
                    &json_body(&json!({"backups": list_backups(&state.dir)})),
                );
            }
            ("POST", "/api/backups") => match safe_backup(state) {
                Ok(()) => {
                    activity_log(&state.dir, "backup created from the web panel");
                    respond(
                        &mut stream,
                        200,
                        "application/json",
                        &json_body(
                            &json!({"message": "backup completed", "backups": list_backups(&state.dir)}),
                        ),
                    )
                }
                Err(e) => respond(
                    &mut stream,
                    409,
                    "application/json",
                    &json_body(&json!({"message": e.to_string()})),
                ),
            },
            ("POST", "/api/backup/restore") => {
                let body_v: serde_json::Value =
                    serde_json::from_str(&body_text).unwrap_or(serde_json::Value::Null);
                let name = body_v
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let confirm = body_v
                    .get("confirm")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                if reap(state) {
                    respond(
                        &mut stream,
                        409,
                        "application/json",
                        &json_body(&json!({"message": "stop the server before restoring"})),
                    );
                } else if !confirm
                    || name.is_empty()
                    || name.contains(['/', '\\', ':'])
                    || name.contains("..")
                {
                    respond(
                        &mut stream,
                        409,
                        "application/json",
                        &json_body(
                            &json!({"message": "restore butuh {name, confirm:true} yang valid"}),
                        ),
                    );
                } else {
                    let result = (|| -> std::result::Result<String, String> {
                        let src = backups_root(&state.dir).join(&name);
                        if !src.is_dir() {
                            return Err("backup folder not found".into());
                        }
                        let src_props = util::read_properties(&src.join("server.properties"));
                        let level = src_props
                            .get("level-name")
                            .cloned()
                            .unwrap_or_else(|| "world".into());
                        if level.contains(['/', '\\', ':']) || level.contains("..") {
                            return Err("level name inside the backup is invalid".into());
                        }
                        // Cadangkan keadaan sekarang dulu (bisa di-undo).
                        let pre = backups_root(&state.dir)
                            .join(format!("pre-restore-{}", util::timestamp_now()));
                        crate::ops::backup(&state.dir, Some(pre)).map_err(|e| e.to_string())?;
                        let world_dst = state.dir.join(&level);
                        if world_dst.exists() {
                            std::fs::remove_dir_all(&world_dst).map_err(|e| e.to_string())?;
                        }
                        let world_src = src.join(&level);
                        if world_src.is_dir() {
                            util::copy_dir_recursive(&world_src, &world_dst)
                                .map_err(|e| e.to_string())?;
                        }
                        let props_src = src.join("server.properties");
                        if props_src.exists() {
                            std::fs::copy(&props_src, state.dir.join("server.properties"))
                                .map_err(|e| e.to_string())?;
                        }
                        Ok(format!(
                            "backup '{name}' restored (previous state backed up as pre-restore)"
                        ))
                    })();
                    match result {
                        Ok(msg) => {
                            activity_log(&state.dir, &format!("restore backup: {msg}"));
                            respond(
                                &mut stream,
                                200,
                                "application/json",
                                &json_body(&json!({"message": msg})),
                            )
                        }
                        Err(e) => respond(
                            &mut stream,
                            409,
                            "application/json",
                            &json_body(&json!({"message": e})),
                        ),
                    }
                }
            }
            ("POST", "/api/settings") => {
                let body_v: serde_json::Value =
                    serde_json::from_str(&body_text).unwrap_or(serde_json::Value::Null);
                let mut updates: Vec<(String, String)> = Vec::new();
                let mut err: Option<String> = None;
                if let Some(motd) = body_v.get("motd").and_then(|v| v.as_str()) {
                    if motd.contains(['\n', '\r']) || motd.chars().count() > 120 {
                        err = Some("invalid motd (max 120 characters, no newlines)".into());
                    } else {
                        updates.push(("motd".into(), motd.to_string()));
                    }
                }
                if let Some(mp) = body_v.get("maxPlayers").and_then(|v| v.as_u64()) {
                    if !(1..=1000).contains(&mp) {
                        err = Some("maxPlayers harus 1..1000".into());
                    } else {
                        updates.push(("max-players".into(), mp.to_string()));
                    }
                }
                if let Some(e) = err {
                    respond(
                        &mut stream,
                        409,
                        "application/json",
                        &json_body(&json!({"message": e})),
                    );
                } else if updates.is_empty() {
                    respond(
                        &mut stream,
                        409,
                        "application/json",
                        &json_body(&json!({"message": "no settings were sent"})),
                    );
                } else {
                    let refs: Vec<(&str, &str)> = updates
                        .iter()
                        .map(|(k, v)| (k.as_str(), v.as_str()))
                        .collect();
                    match set_properties(&state.dir, &refs) {
                        Ok(()) => {
                            activity_log(
                                &state.dir,
                                &format!("settings changed from the panel: {updates:?}"),
                            );
                            respond(
                                &mut stream,
                                200,
                                "application/json",
                                &json_body(
                                    &json!({"message": "settings saved (fully applies after a server restart)", "updated": updates}),
                                ),
                            )
                        }
                        Err(e) => respond(
                            &mut stream,
                            409,
                            "application/json",
                            &json_body(&json!({"message": e})),
                        ),
                    }
                }
            }
            ("GET", "/api/schedules") => {
                let schedules = Manifest::load(&state.dir)
                    .map(|m| serde_json::to_value(&m.schedules).unwrap_or(serde_json::Value::Null))
                    .unwrap_or(serde_json::Value::Null);
                respond(
                    &mut stream,
                    200,
                    "application/json",
                    &json_body(&json!({"schedules": schedules})),
                );
            }
            ("POST", "/api/schedules") => {
                let body_v: serde_json::Value =
                    serde_json::from_str(&body_text).unwrap_or(serde_json::Value::Null);
                let label = body_v
                    .get("label")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let action = body_v
                    .get("action")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let every = body_v
                    .get("everyHours")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                let command = body_v
                    .get("command")
                    .and_then(|v| v.as_str())
                    .map(str::to_string);
                if label.is_empty()
                    || label.chars().count() > 60
                    || !["backup", "command", "restart"].contains(&action.as_str())
                    || !(1..=8760).contains(&every)
                    || (action == "command" && command.as_deref().unwrap_or("").trim().is_empty())
                {
                    respond(
                        &mut stream,
                        409,
                        "application/json",
                        &json_body(
                            &json!({"message": "invalid schedule (label, action backup/command/restart, every 1..8760 hours, command is required for the command action)"}),
                        ),
                    );
                } else {
                    match Manifest::load(&state.dir) {
                        Ok(mut m) => {
                            let id = util::sha256_hex(
                                format!("{label}{} {}", util::timestamp_now(), action).as_bytes(),
                            )[..8]
                                .to_string();
                            m.schedules.push(crate::install::Schedule {
                                id: id.clone(),
                                label: label.clone(),
                                action,
                                every_hours: every,
                                command,
                                enabled: true,
                            });
                            match m.save(&state.dir) {
                                Ok(()) => {
                                    activity_log(&state.dir, &format!("schedule created: {label}"));
                                    respond(
                                        &mut stream,
                                        200,
                                        "application/json",
                                        &json_body(
                                            &json!({"message": format!("jadwal '{label}' dibuat"), "id": id}),
                                        ),
                                    )
                                }
                                Err(e) => respond(
                                    &mut stream,
                                    409,
                                    "application/json",
                                    &json_body(&json!({"message": e.to_string()})),
                                ),
                            }
                        }
                        Err(e) => respond(
                            &mut stream,
                            409,
                            "application/json",
                            &json_body(&json!({"message": e.to_string()})),
                        ),
                    }
                }
            }
            ("POST", "/api/schedules/run") => {
                let body_v: serde_json::Value =
                    serde_json::from_str(&body_text).unwrap_or(serde_json::Value::Null);
                let id = body_v
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                match Manifest::load(&state.dir) {
                    Ok(mut m) => {
                        if let Some(sched) = m.schedules.iter().find(|s| s.id == id).cloned() {
                            let msg = exec_schedule(state, &sched);
                            m.schedule_last_run
                                .insert(id.clone(), util::timestamp_now());
                            let _ = m.save(&state.dir);
                            activity_log(&state.dir, &msg);
                            respond(
                                &mut stream,
                                200,
                                "application/json",
                                &json_body(&json!({"message": msg})),
                            )
                        } else {
                            respond(
                                &mut stream,
                                409,
                                "application/json",
                                &json_body(&json!({"message": "schedule not found"})),
                            )
                        }
                    }
                    Err(e) => respond(
                        &mut stream,
                        409,
                        "application/json",
                        &json_body(&json!({"message": e.to_string()})),
                    ),
                }
            }
            ("POST", "/api/schedules/delete") => {
                let body_v: serde_json::Value =
                    serde_json::from_str(&body_text).unwrap_or(serde_json::Value::Null);
                let id = body_v
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                match Manifest::load(&state.dir) {
                    Ok(mut m) => {
                        m.schedules.retain(|s| s.id != id);
                        m.schedule_last_run.remove(&id);
                        match m.save(&state.dir) {
                            Ok(()) => respond(
                                &mut stream,
                                200,
                                "application/json",
                                &json_body(&json!({"message": "schedule deleted"})),
                            ),
                            Err(e) => respond(
                                &mut stream,
                                409,
                                "application/json",
                                &json_body(&json!({"message": e.to_string()})),
                            ),
                        }
                    }
                    Err(e) => respond(
                        &mut stream,
                        409,
                        "application/json",
                        &json_body(&json!({"message": e.to_string()})),
                    ),
                }
            }
            ("GET", "/api/activity") => {
                let text = std::fs::read_to_string(state.dir.join("mchost-activity.log"))
                    .unwrap_or_default();
                let lines: Vec<&str> = text
                    .lines()
                    .rev()
                    .take(30)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect();
                respond(
                    &mut stream,
                    200,
                    "application/json",
                    &json_body(&json!({"lines": lines})),
                );
            }
            ("GET", "/api/doctor") => {
                respond(
                    &mut stream,
                    200,
                    "application/json",
                    &json_body(&doctor_json(state, port)),
                );
            }
            ("POST", "/api/address/set") => {
                let body_v: serde_json::Value =
                    serde_json::from_str(&body_text).unwrap_or(serde_json::Value::Null);
                let addr = body_v
                    .get("address")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if addr.is_empty() || addr.contains(char::is_whitespace) {
                    respond(
                        &mut stream,
                        409,
                        "application/json",
                        &json_body(&json!({"message": "empty/invalid address"})),
                    );
                } else {
                    match set_custom_address(state, &addr) {
                        Ok(a) => respond(
                            &mut stream,
                            200,
                            "application/json",
                            &json_body(
                                &json!({"message": format!("custom address: {}", util::format_player_address(&a, port)), "address": a}),
                            ),
                        ),
                        Err(e) => respond(
                            &mut stream,
                            409,
                            "application/json",
                            &json_body(&json!({"message": e})),
                        ),
                    }
                }
            }
            ("POST", "/api/address/clear") => match Manifest::load(&state.dir) {
                Ok(mut m) => {
                    m.public_address = None;
                    m.address_verify_token = None;
                    m.address_verified_host = None;
                    m.address_verified_utc = None;
                    match m.save(&state.dir) {
                        Ok(()) => respond(
                            &mut stream,
                            200,
                            "application/json",
                            &json_body(&json!({"message": "custom address removed"})),
                        ),
                        Err(e) => respond(
                            &mut stream,
                            409,
                            "application/json",
                            &json_body(&json!({"message": e.to_string()})),
                        ),
                    }
                }
                Err(e) => respond(
                    &mut stream,
                    409,
                    "application/json",
                    &json_body(&json!({"message": e.to_string()})),
                ),
            },
            ("POST", "/api/update") => {
                activity_log(&state.dir, "update started from the web panel");
                match crate::ops::update(&state.dir, None) {
                    Ok(()) => {
                        activity_log(&state.dir, "update finished from the web panel");
                        respond(
                            &mut stream,
                            200,
                            "application/json",
                            &json_body(
                                &json!({"message": "update done (Fabric API pin unchanged + latest mchost-core)"}),
                            ),
                        )
                    }
                    Err(e) => respond(
                        &mut stream,
                        409,
                        "application/json",
                        &json_body(&json!({"message": e.to_string()})),
                    ),
                }
            }
            ("POST", "/api/install") => {
                if Manifest::load(&state.dir).is_ok() {
                    respond(
                        &mut stream,
                        409,
                        "application/json",
                        &json_body(
                            &json!({"message": "instance already installed in this folder"}),
                        ),
                    );
                } else {
                    let body_v: serde_json::Value =
                        serde_json::from_str(&body_text).unwrap_or(serde_json::Value::Null);
                    let template_name = body_v
                        .get("template")
                        .and_then(|v| v.as_str())
                        .unwrap_or("smp")
                        .to_string();
                    let tpl = crate::profile::template_by_name(&template_name);
                    match tpl {
                        Err(e) => respond(
                            &mut stream,
                            409,
                            "application/json",
                            &json_body(&json!({"message": e})),
                        ),
                        Ok(tpl) => {
                            let st = Arc::clone(state);
                            let dir2 = state.dir.clone();
                            std::thread::spawn(move || {
                                let opts = crate::install::InstallOptions {
                                    dir: dir2.clone(),
                                    name: dir2
                                        .file_name()
                                        .map(|n| n.to_string_lossy().to_string())
                                        .unwrap_or_else(|| "mchost".into()),
                                    port: 25565,
                                    max_players: tpl.players,
                                    seed: None,
                                    profile: tpl.memory,
                                    online_mode: true,
                                    core_jar: None,
                                    force_properties: false,
                                    skip_fabric_api: false,
                                    public_address: None,
                                    template_name: tpl.name.to_string(),
                                    gamemode: tpl.gamemode.to_string(),
                                    difficulty: tpl.difficulty.to_string(),
                                    hardcore: tpl.hardcore,
                                };
                                match crate::install::install(&opts) {
                                    Ok(_) => {
                                        activity_log(&dir2, "instance installed from the web panel")
                                    }
                                    Err(e) => activity_log(
                                        &dir2,
                                        &format!("installation from the panel failed: {e}"),
                                    ),
                                }
                                let _ = st;
                            });
                            respond(
                                &mut stream,
                                200,
                                "application/json",
                                &json_body(
                                    &json!({"message": "installation running in the background (downloading Minecraft+Fabric, can take a few minutes); watch the Console/Activity tabs"}),
                                ),
                            );
                        }
                    }
                }
            }
            _ => respond(
                &mut stream,
                404,
                "application/json",
                &json_body(&json!({"message": "unknown route"})),
            ),
        }
        return;
    }

    respond(&mut stream, 404, "text/plain", "not found");
}

pub(crate) fn open_panel(url: &str) {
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

#[cfg_attr(not(windows), expect(dead_code, reason = "dipakai mode tray Windows"))]
pub(crate) fn is_running(state: &State) -> bool {
    reap(state)
}

/// Mulai server bila berhenti, stop bila jalan. Dipakai menu tray.
#[cfg_attr(not(windows), expect(dead_code, reason = "dipakai mode tray Windows"))]
pub(crate) fn toggle_managed(state: &State) -> String {
    if reap(state) {
        stop_server(state).unwrap_or_else(|e| e)
    } else {
        start_server(state).unwrap_or_else(|e| e)
    }
}

pub struct UiHandle {
    pub url: String,
    #[cfg_attr(
        not(windows),
        expect(dead_code, reason = "state dipakai mode tray Windows")
    )]
    pub state: Arc<State>,
}

/// Start the panel HTTP server on a background thread. Used by `serve` (CLI) and tray.
/// `bind` defaults to 127.0.0.1; Docker passes 0.0.0.0 inside the container.
pub fn spawn(dir: &Path, port: u16, bind: &str) -> Result<UiHandle> {
    let token = util::verification_token();
    let listener = TcpListener::bind((bind, port)).map_err(|e| {
        format!("failed to bind {bind}:{port} ({e}); the port may be used by another app")
    })?;
    let display_host = if bind == "0.0.0.0" { "127.0.0.1" } else { bind };
    let url = format!("http://{display_host}:{port}/?t={token}");
    let state = Arc::new(State {
        dir: dir.to_path_buf(),
        token,
        managed: Mutex::new(None),
        lines: Arc::new(Mutex::new(VecDeque::new())),
        players: Arc::new(Mutex::new(HashSet::new())),
    });
    let thread_state = Arc::clone(&state);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            match stream {
                Ok(s) => handle(s, &thread_state),
                Err(e) => eprintln!("mchost-ui: connection failed: {e}"),
            }
        }
    });
    let sched_state = Arc::clone(&state);
    std::thread::spawn(move || scheduler_loop(sched_state));
    Ok(UiHandle { url, state })
}

/// Jalankan panel web lokal di foreground. Ctrl+C menghentikan panel
/// (stop server dulu dari panel agar tidak yatim).
pub fn serve(dir: &Path, port: u16, bind: &str, open: bool) -> Result<()> {
    util::require_java().ok();
    let handle = spawn(dir, port, bind)?;
    println!("mchost UI (local web, 127.0.0.1 only):");
    println!("  {}", handle.url);
    println!("instance : {}", dir.display());
    println!(
        "Note: this panel can only be opened from this machine via the URL above (per-session token)."
    );
    println!("Do not forward this panel port to the internet. Stop it with Ctrl+C after stopping the server from the panel.");
    if open {
        open_panel(&handle.url);
    }
    loop {
        std::thread::sleep(std::time::Duration::from_secs(3600));
    }
}
