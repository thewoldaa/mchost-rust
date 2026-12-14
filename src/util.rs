use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256, Sha512};

use crate::pins::USER_AGENT;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub fn http_get_bytes(url: &str) -> Result<Vec<u8>> {
    let mut resp = ureq::get(url)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| format!("GET {url} gagal: {e}"))?;
    let bytes = resp.body_mut().read_to_vec()?;
    Ok(bytes)
}

pub fn http_get_text(url: &str) -> Result<String> {
    let mut resp = ureq::get(url)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| format!("GET {url} gagal: {e}"))?;
    let text = resp.body_mut().read_to_string()?;
    Ok(text)
}

pub fn download_to(url: &str, dest: &Path) -> Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let bytes = http_get_bytes(url)?;
    let mut f = fs::File::create(dest)?;
    f.write_all(&bytes)?;
    eprintln!(
        "  unduh {} ({} KB) -> {}",
        url.rsplit('/').next().unwrap_or(url),
        bytes.len() / 1024,
        dest.display()
    );
    Ok(())
}

pub fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

pub fn sha256_file(path: &Path) -> Result<String> {
    let data = fs::read(path)?;
    Ok(sha256_hex(&data))
}

/// Modrinth menerbitkan hash sha512 (bukan sha256) untuk file-nya.
pub fn sha512_file(path: &Path) -> Result<String> {
    let data = fs::read(path)?;
    let mut h = Sha512::new();
    h.update(&data);
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Ukuran total sebuah folder (rekursif), byte. Melewati symlink/file aneh.
pub fn dir_size(path: &Path) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![path.to_path_buf()];
    while let Some(p) = stack.pop() {
        let Ok(meta) = fs::metadata(&p) else { continue };
        if meta.is_dir() {
            if let Ok(entries) = fs::read_dir(&p) {
                for e in entries.flatten() {
                    stack.push(e.path());
                }
            }
        } else {
            total += meta.len();
        }
    }
    total
}

pub fn format_mb(bytes: u64) -> String {
    let mb = bytes as f64 / 1_000_000.0;
    if mb >= 1024.0 {
        format!("{:.2} GB", mb / 1000.0)
    } else {
        format!("{mb:.1} MB")
    }
}

pub fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<u64> {
    let mut copied = 0u64;
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        let meta = entry.metadata()?;
        if meta.is_dir() {
            copied += copy_dir_recursive(&from, &to)?;
        } else if meta.is_file() {
            fs::copy(&from, &to)?;
            copied += meta.len();
        }
    }
    Ok(copied)
}

/// Parse `java -version` (stderr) -> major version. "25.0.3" -> 25, "1.8.0" -> 8.
pub fn parse_java_major(version_output: &str) -> Option<u32> {
    let quoted = version_output.find('"')?;
    let rest = &version_output[quoted + 1..];
    let num: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let mut parts = num.split('.');
    let first: u32 = parts.next()?.parse().ok()?;
    if first == 1 {
        parts.next()?.parse().ok()
    } else {
        Some(first)
    }
}

pub fn java_version() -> Option<(u32, String)> {
    let out = Command::new("java").arg("-version").output().ok()?;
    let mut text = String::from_utf8_lossy(&out.stderr).to_string();
    text.push_str(&String::from_utf8_lossy(&out.stdout));
    let major = parse_java_major(&text)?;
    Some((
        major,
        text.trim().lines().next().unwrap_or("").trim().to_string(),
    ))
}

pub fn require_java() -> Result<String> {
    match java_version() {
        Some((major, first_line)) if major >= crate::pins::JAVA_MAJOR_MIN => Ok(first_line),
        Some((major, first_line)) => Err(format!(
            "Java {major} ditemukan ({first_line}), tapi Minecraft {} butuh Java {}+.\nPasang JDK/JRE 25 dulu, mis. di Linux: sudo apt install openjdk-25-jdk (atau Temurin 25), di Windows: winget install EclipseAdoptium.Temurin.25.JDK",
            crate::pins::MINECRAFT_VERSION,
            crate::pins::JAVA_MAJOR_MIN
        )
        .into()),
        None => Err(format!(
            "java tidak ditemukan di PATH.\nPasang Java {} dulu: Linux `sudo apt install openjdk-25-jdk`, Windows `winget install EclipseAdoptium.Temurin.25.JDK`.",
            crate::pins::JAVA_MAJOR_MIN
        )
        .into()),
    }
}

/// Format alamat yang diketik pemain di Minecraft.
/// Host yang sudah membawa port (ada ':') dipakai apa adanya;
/// port default 25565 tidak perlu ditulis.
pub fn format_player_address(host: &str, port: u16) -> String {
    let host = host.trim();
    if host.is_empty() || host.contains(':') || port == 25565 {
        host.to_string()
    } else {
        format!("{host}:{port}")
    }
}

/// IP lokal yang akan dipakai traffic keluar (tanpa mengirim paket).
pub fn local_ip() -> Option<String> {
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    Some(sock.local_addr().ok()?.ip().to_string())
}

/// Baca `server.properties` sederhana -> map kunci=isi.
pub fn read_properties(path: &Path) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    if let Ok(text) = fs::read_to_string(path) {
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                map.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
    }
    map
}

/// Timestamp `YYYYMMDD-HHMMSS` UTC dari UNIX time, tanpa dependensi chrono.
pub fn timestamp_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let days = secs.div_euclid(86_400);
    let tod = secs.rem_euclid(86_400);
    let (h, mi, s) = (tod / 3600, (tod % 3600) / 60, tod % 60);
    // Algoritme civil-from-days (Howard Hinnant), epoch 1970-01-01.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}{m:02}{d:02}-{h:02}{mi:02}{s:02}")
}

pub fn write_if_absent(path: &Path, content: &str, overwrite: bool) -> Result<bool> {
    if path.exists() && !overwrite {
        return Ok(false);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)?;
    Ok(true)
}

pub fn default_instance_dir() -> PathBuf {
    PathBuf::from("instances").join("mchost")
}

pub fn resolve_dir(dir: Option<PathBuf>) -> PathBuf {
    dir.unwrap_or_else(default_instance_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_known_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn java_major_parse() {
        assert_eq!(
            parse_java_major("openjdk version \"25.0.3\" 2026-04-21"),
            Some(25)
        );
        assert_eq!(parse_java_major("java version \"1.8.0_392\""), Some(8));
        assert_eq!(parse_java_major("openjdk version \"21\" 2023"), Some(21));
        assert_eq!(parse_java_major("no version here"), None);
    }

    #[test]
    fn timestamp_sane() {
        // 1970-01-01 00:00:00 UTC dan 2026-01-01 00:00:00 UTC tidak boleh
        // menghasilkan string kosong/rusak; format harus YYYYMMDD-HHMMSS.
        let t = timestamp_now();
        assert_eq!(t.len(), 15, "{t}");
        assert!(
            t.chars()
                .enumerate()
                .all(|(i, c)| if i == 8 { c == '-' } else { c.is_ascii_digit() }),
            "{t}"
        );
    }

    #[test]
    fn player_address_formatting() {
        assert_eq!(
            format_player_address("play.smprumah.com", 25565),
            "play.smprumah.com"
        );
        assert_eq!(
            format_player_address("play.smprumah.com", 25566),
            "play.smprumah.com:25566"
        );
        assert_eq!(
            format_player_address("203.0.113.10:25570", 25565),
            "203.0.113.10:25570"
        );
        assert_eq!(
            format_player_address("  mc.example.com ", 25565),
            "mc.example.com"
        );
        assert_eq!(format_player_address("", 25565), "");
    }

    #[test]
    fn dir_size_counts_files() {
        let base = std::env::temp_dir().join(format!("mchost-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("sub")).unwrap();
        fs::write(base.join("a.txt"), b"12345").unwrap();
        fs::write(base.join("sub/b.txt"), b"1234567").unwrap();
        assert_eq!(dir_size(&base), 12);
        let _ = fs::remove_dir_all(&base);
    }
}
