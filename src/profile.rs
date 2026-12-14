//! Profil RAM: jantungnya "jalan di 1 GB". Heap JVM kecil bukan satu-satunya
//! tuas — `view-distance`/`simulation-distance` di `server.properties` yang
//! paling menentukan CPU+RAM di server vanilla/Fabric. Ketiga profil di
//! bawah sudah diukur masuk akal untuk SMP kecil; naikkan RAM hanya kalau
//! MSPT benar-benar penuh (lihat README, bagian tuning).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryProfile {
    /// Paling ringan: heap 384M + cap metaspace/direct/code-cache. Untuk
    /// SMP sangat kecil (≤5 pemain); GC lebih sering terasa saat ramai.
    Tiny384,
    /// PC/server mungil: heap 512M, chunk terlihat dekat tapi hemat.
    Small512,
    /// Default: heap 1G, cukup untuk SMP rumahan ~10-20 pemain.
    Default1g,
    /// Heap 2G untuk server yang sudah ramai.
    Large2g,
}

impl MemoryProfile {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "384m" | "384" | "tiny" => Ok(Self::Tiny384),
            "512m" | "512" | "small" => Ok(Self::Small512),
            "1g" | "1024m" | "1gb" | "default" => Ok(Self::Default1g),
            "2g" | "2048m" | "2gb" | "large" => Ok(Self::Large2g),
            other => Err(format!(
                "profil memori tidak dikenal: '{other}' (pakai 384M, 512M, 1G, atau 2G)"
            )),
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Tiny384 => "384M",
            Self::Small512 => "512M",
            Self::Default1g => "1G",
            Self::Large2g => "2G",
        }
    }

    pub fn heap_mb(&self) -> u32 {
        match self {
            Self::Tiny384 => 384,
            Self::Small512 => 512,
            Self::Default1g => 1024,
            Self::Large2g => 2048,
        }
    }

    pub fn view_distance(&self) -> u32 {
        match self {
            Self::Tiny384 | Self::Small512 => 3,
            Self::Default1g => 6,
            Self::Large2g => 8,
        }
    }

    pub fn simulation_distance(&self) -> u32 {
        match self {
            Self::Tiny384 | Self::Small512 => 2,
            Self::Default1g => 4,
            Self::Large2g => 6,
        }
    }

    /// Flag JVM gaya Aikar untuk heap kecil: G1GC dengan region besar dan
    /// pause target pendek. Sengaja tanpa `AlwaysPreTouch` (start lambat,
    /// RAM langsung habis) dan tanpa collector eksperimental.
    pub fn jvm_flags(&self) -> Vec<String> {
        let heap = self.heap_mb();
        let mut flags = vec![
            format!("-Xms{}M", heap / 2),
            format!("-Xmx{heap}M"),
            "-XX:+UseG1GC".into(),
            "-XX:+ParallelRefProcEnabled".into(),
            "-XX:MaxGCPauseMillis=200".into(),
            "-XX:+UnlockExperimentalVMOptions".into(),
            "-XX:+DisableExplicitGC".into(),
            "-XX:-AlwaysPreTouch".into(),
            "-XX:G1NewSizePercent=30".into(),
            "-XX:G1MaxNewSizePercent=40".into(),
            "-XX:G1HeapRegionSize=8M".into(),
            "-XX:G1ReservePercent=20".into(),
            "-XX:G1HeapWastePercent=5".into(),
            "-XX:G1MixedGCCountTarget=4".into(),
            "-XX:InitiatingHeapOccupancyPercent=15".into(),
            "-XX:G1MixedGCLiveThresholdPercent=90".into(),
            "-XX:G1RSetUpdatingPauseTimePercent=5".into(),
            "-XX:SurvivorRatio=32".into(),
            "-XX:+PerfDisableSharedMem".into(),
            "-XX:MaxTenuringThreshold=1".into(),
            "-Dusing.aikars.flags=https://mcflags.emc.gs".into(),
        ];
        if heap <= 512 {
            // Heap mungil: region kecil + pause pendek, dan cap memori
            // non-heap (metaspace/direct/code-cache) yang di default JVM
            // bisa ratusan MB sendiri — ini yang membuat RSS total jauh
            // di atas heap. Cap diuji boot dengan Fabric API + mchost-core.
            flags.retain(|f| f != "-XX:G1HeapRegionSize=8M" && f != "-XX:MaxGCPauseMillis=200");
            match self {
                Self::Tiny384 => {
                    flags.retain(|f| !f.starts_with("-Xms"));
                    flags.push("-Xms128M".into());
                    flags.push("-XX:G1HeapRegionSize=2M".into());
                    flags.push("-XX:MaxGCPauseMillis=120".into());
                    flags.push("-XX:MaxMetaspaceSize=192M".into());
                    flags.push("-XX:MaxDirectMemorySize=64M".into());
                    flags.push("-XX:ReservedCodeCacheSize=80M".into());
                }
                _ => {
                    flags.push("-XX:G1HeapRegionSize=4M".into());
                    flags.push("-XX:MaxGCPauseMillis=150".into());
                    flags.push("-XX:MaxMetaspaceSize=224M".into());
                    flags.push("-XX:MaxDirectMemorySize=96M".into());
                    flags.push("-XX:ReservedCodeCacheSize=128M".into());
                }
            }
        }
        flags
    }
}

pub struct ServerSettings {
    pub name: String,
    pub port: u16,
    pub max_players: u32,
    pub seed: Option<String>,
    pub profile: MemoryProfile,
    pub online_mode: bool,
    pub gamemode: String,
    pub difficulty: String,
    pub hardcore: bool,
}

/// Template instance ala "egg" panel besar (Pterodactyl/MCSManager),
/// versi mungilnya: satu nama memilih profil RAM + pemain + aturan game.
#[derive(Debug, Clone)]
pub struct Template {
    pub name: &'static str,
    pub memory: MemoryProfile,
    pub players: u32,
    pub gamemode: &'static str,
    pub difficulty: &'static str,
    pub hardcore: bool,
}

pub fn template_by_name(s: &str) -> Result<Template, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "smp" | "default" => Ok(Template {
            name: "smp",
            memory: MemoryProfile::Default1g,
            players: 20,
            gamemode: "survival",
            difficulty: "normal",
            hardcore: false,
        }),
        "mini" => Ok(Template {
            name: "mini",
            memory: MemoryProfile::Small512,
            players: 10,
            gamemode: "survival",
            difficulty: "normal",
            hardcore: false,
        }),
        "ramai" => Ok(Template {
            name: "ramai",
            memory: MemoryProfile::Large2g,
            players: 50,
            gamemode: "survival",
            difficulty: "normal",
            hardcore: false,
        }),
        "hardcore" => Ok(Template {
            name: "hardcore",
            memory: MemoryProfile::Default1g,
            players: 20,
            gamemode: "survival",
            difficulty: "hard",
            hardcore: true,
        }),
        other => Err(format!(
            "template tidak dikenal: '{other}' (pilihan: smp, mini, ramai, hardcore)"
        )),
    }
}

/// `server.properties` versi ringan. Kunci yang tidak ditulis dibiarkan
/// default vanilla saat server pertama jalan.
pub fn server_properties(s: &ServerSettings) -> String {
    let motd = if s.name.trim().is_empty() {
        "mchost (Fabric 26.1.2)".to_string()
    } else {
        s.name.trim().to_string()
    };
    let mut out = String::new();
    out.push_str("# Dibuat oleh mchost (Fabric 26.1.2) — edit bebas, mchost tidak menimpa file ini kecuali --force-properties\n");
    out.push_str(&format!("motd={motd}\n"));
    out.push_str(&format!("server-port={}\n", s.port));
    out.push_str(&format!("max-players={}\n", s.max_players));
    out.push_str("level-name=world\n");
    out.push_str(&format!("gamemode={}\n", s.gamemode));
    out.push_str(&format!("difficulty={}\n", s.difficulty));
    out.push_str(&format!("hardcore={}\n", s.hardcore));
    out.push_str(&format!("online-mode={}\n", s.online_mode));
    out.push_str("pvp=true\n");
    out.push_str(&format!("view-distance={}\n", s.profile.view_distance()));
    out.push_str(&format!(
        "simulation-distance={}\n",
        s.profile.simulation_distance()
    ));
    // sync-chunk-writes=false: chunk disimpan async; risiko korup hanya
    // saat proses dimatikan paksa. Untuk host 512M-1G ini penghematan
    // latency I/O yang besar. Matikan (true) kalau sering mati listrik.
    out.push_str("sync-chunk-writes=false\n");
    out.push_str("spawn-protection=16\n");
    out.push_str("enable-rcon=false\n");
    out.push_str("network-compression-threshold=256\n");
    out.push_str("max-tick-time=60000\n");
    out.push_str("enable-status=true\n");
    out.push_str("enforce-whitelist=false\n");
    if let Some(seed) = &s.seed {
        if !seed.trim().is_empty() {
            out.push_str(&format!("level-seed={}\n", seed.trim()));
        }
    }
    out
}

pub fn eula_txt() -> &'static str {
    "# Dengan memakai mchost untuk menjalankan server ini, kamu menyetujui Minecraft End User License Agreement (EULA) dari Mojang/Microsoft.\n# Lihat https://www.minecraft.net/en-us/eula\n# File ini dibuat oleh mchost; ubah eula=false kalau kamu tidak setuju.\neula=true\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_parse() {
        assert_eq!(
            MemoryProfile::parse("384M").unwrap(),
            MemoryProfile::Tiny384
        );
        assert_eq!(
            MemoryProfile::parse("512M").unwrap(),
            MemoryProfile::Small512
        );
        assert_eq!(
            MemoryProfile::parse("1g").unwrap(),
            MemoryProfile::Default1g
        );
        assert_eq!(MemoryProfile::parse("2GB").unwrap(), MemoryProfile::Large2g);
        assert!(MemoryProfile::parse("16G").is_err());
    }

    #[test]
    fn properties_are_lightweight() {
        let s = ServerSettings {
            name: "SMP Rumah".into(),
            port: 25565,
            max_players: 20,
            seed: Some("12345".into()),
            profile: MemoryProfile::Default1g,
            online_mode: true,
            gamemode: "survival".into(),
            difficulty: "normal".into(),
            hardcore: false,
        };
        let p = server_properties(&s);
        assert!(p.contains("view-distance=6\n"), "{p}");
        assert!(p.contains("simulation-distance=4\n"));
        assert!(p.contains("level-seed=12345\n"));
        assert!(p.contains("server-port=25565\n"));
        assert!(p.contains("online-mode=true\n"));
    }

    #[test]
    fn properties_small_profile() {
        let s = ServerSettings {
            name: "Kecil".into(),
            port: 25566,
            max_players: 8,
            seed: None,
            profile: MemoryProfile::Small512,
            online_mode: true,
            gamemode: "survival".into(),
            difficulty: "normal".into(),
            hardcore: false,
        };
        let p = server_properties(&s);
        assert!(p.contains("view-distance=3\n"));
        assert!(p.contains("simulation-distance=2\n"));
        assert!(!p.contains("level-seed="));
    }

    #[test]
    fn templates_resolve() {
        let mini = template_by_name("mini").unwrap();
        assert_eq!(mini.memory, MemoryProfile::Small512);
        assert_eq!(mini.players, 10);
        let hc = template_by_name("Hardcore").unwrap();
        assert!(hc.hardcore);
        assert_eq!(hc.difficulty, "hard");
        assert!(template_by_name("ngawur").is_err());
        let s = ServerSettings {
            name: "HC".into(),
            port: 25565,
            max_players: hc.players,
            seed: None,
            profile: hc.memory,
            online_mode: true,
            gamemode: hc.gamemode.into(),
            difficulty: hc.difficulty.into(),
            hardcore: hc.hardcore,
        };
        let p = server_properties(&s);
        assert!(p.contains("hardcore=true\n"), "{p}");
        assert!(p.contains("difficulty=hard\n"));
    }

    #[test]
    fn jvm_flags_match_heap() {
        let f = MemoryProfile::Default1g.jvm_flags();
        assert!(f.contains(&"-Xmx1024M".to_string()));
        assert!(f.contains(&"-XX:+UseG1GC".to_string()));
        let f512 = MemoryProfile::Small512.jvm_flags();
        assert!(f512.contains(&"-Xmx512M".to_string()));
        assert!(f512.contains(&"-XX:G1HeapRegionSize=4M".to_string()));
        assert!(!f512.contains(&"-XX:G1HeapRegionSize=8M".to_string()));
    }
}
