use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::install::{find_launch_jar, Manifest};
use crate::profile::MemoryProfile;
use crate::util::{self, Result};

/// Jalankan server sebagai child process, stdio diteruskan dua arah seperti
/// sesi tmux/screen di SSH: ketik perintah server (`stop`, `say`, ...) langsung.
/// Ctrl+C mengirim `stop` yang sopan ke server, bukan SIGKILL membabi buta.
pub fn run_server(dir: &Path, restarts: u32) -> Result<()> {
    let java_line = util::require_java()?;
    let jar = find_launch_jar(dir).ok_or_else(|| {
        format!(
            "{} is empty/not installed. Run first: mchost install --dir {}",
            dir.display(),
            dir.display()
        )
    })?;
    let profile = profile_for_dir(dir);
    eprintln!("mchost: {} | Java: {java_line}", jar.display());

    let mut attempt: u32 = 0;
    loop {
        attempt += 1;
        let code = run_once(dir, &jar, profile)?;
        let crashed = code != Some(0);
        if !crashed {
            eprintln!("mchost: server stopped normally.");
            return Ok(());
        }
        if attempt > restarts {
            eprintln!(
                "mchost: server stopped (code {code:?}), no restarts left. Check logs/latest.log"
            );
            return Ok(());
        }
        eprintln!("mchost: server crashed (code {code:?}), restarting {attempt}/{restarts} in 3 seconds… (Ctrl+C to quit for good)");
        // Ctrl+C kedua selama menunggu: keluar saja.
        std::thread::sleep(Duration::from_secs(3));
    }
}

fn profile_for_dir(dir: &Path) -> MemoryProfile {
    match Manifest::load(dir) {
        Ok(m) => MemoryProfile::parse(&m.memory_profile).unwrap_or(MemoryProfile::Default1g),
        Err(_) => MemoryProfile::Default1g,
    }
}

fn run_once(dir: &Path, jar: &Path, profile: MemoryProfile) -> Result<Option<i32>> {
    let stdin_slot: Arc<Mutex<Option<std::process::ChildStdin>>> = Arc::new(Mutex::new(None));
    {
        let slot = Arc::clone(&stdin_slot);
        let _ = ctrlc::set_handler(move || {
            if let Ok(mut g) = slot.lock() {
                if let Some(stdin) = g.as_mut() {
                    let _ = writeln!(stdin, "stop");
                    let _ = stdin.flush();
                }
            }
        });
    }

    // current_dir(dir) di bawah membuat path jar relatif tak bisa ditemukan
    // java; pakai path absolut.
    let jar_abs = fs::canonicalize(jar).unwrap_or_else(|_| jar.to_path_buf());
    let mut cmd = Command::new("java");
    cmd.args(profile.jvm_flags())
        .arg("-jar")
        .arg(&jar_abs)
        .arg("nogui")
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    let mut child: Child = cmd.spawn()?;
    let mut child_stdin = child.stdin.take();
    *stdin_slot.lock().map_err(|_| "stdin mutex poisoned")? = child_stdin.take();

    // Thread penerus: stdin kita -> stdin server.
    {
        let slot = Arc::clone(&stdin_slot);
        std::thread::spawn(move || {
            let stdin = io_stdin();
            let reader = BufReader::new(stdin);
            for line in reader.lines() {
                let Ok(line) = line else { break };
                let mut locked = match slot.lock() {
                    Ok(g) => g,
                    Err(_) => break,
                };
                if let Some(stdin) = locked.as_mut() {
                    if writeln!(stdin, "{line}").is_err() || stdin.flush().is_err() {
                        break;
                    }
                } else {
                    break;
                }
            }
        });
    }

    let status = child.wait()?;
    // Tutup stdin server supaya thread penerus ikut selesai.
    if let Ok(mut g) = stdin_slot.lock() {
        *g = None;
    }
    let _ = fs::metadata(dir.join("logs").join("latest.log"));
    Ok(status.code())
}

fn io_stdin() -> std::io::Stdin {
    std::io::stdin()
}
