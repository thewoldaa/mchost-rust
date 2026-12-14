mod app_install;
mod install;
mod ops;
mod pins;
mod profile;
mod run;
mod tray;
mod ui;
mod util;

use std::io::{IsTerminal, Write};
use std::path::PathBuf;

use clap::{CommandFactory, Parser, Subcommand};

use install::{InstallOptions, Manifest};
use profile::MemoryProfile;
use util::Result;

/// mchost — host server Minecraft Fabric 26.1.2 yang ringan, dari PC biasa
/// sampai VPS kecil 512MB–1GB. Pemain cukup Minecraft Java 26.1.2 biasa
/// dan masuk lewat IP server — mod mchost hanya hidup di server.
#[derive(Parser)]
#[command(name = "mchost", version = "0.0.13-beta", about, long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Pasang Minecraft + Fabric Loader + Fabric API + mod mchost-core ke folder instance
    Install {
        /// Simpan seluruh data (map, mod, backup) di folder ini, diingat seterusnya
        #[arg(long, conflicts_with = "dir")]
        data_dir: Option<PathBuf>,
        /// Folder instance server (default: instances/mchost)
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Nama server / MOTD
        #[arg(long, default_value = "mchost")]
        name: String,
        /// Port server
        #[arg(long, default_value_t = 25565)]
        port: u16,
        /// Maksimum pemain (default mengikuti template)
        #[arg(long)]
        players: Option<u32>,
        /// Seed dunia (kosong = acak dari Minecraft)
        #[arg(long)]
        seed: Option<String>,
        /// Profil memori: 512M, 1G, atau 2G (default mengikuti template)
        #[arg(long)]
        memory: Option<String>,
        /// Template instance ala egg: smp (default), mini, ramai, hardcore
        #[arg(long)]
        template: Option<String>,
        /// Path jar mchost-core (default: cari di dist/ atau build mod)
        #[arg(long)]
        core_jar: Option<PathBuf>,
        /// Offline-style: teruskan port apa adanya tanpa online-mode (default server.properties online-mode=true)
        #[arg(long)]
        offline: bool,
        /// Timpa server.properties yang sudah ada
        #[arg(long)]
        force_properties: bool,
        /// Lewati unduhan Fabric API dari Modrinth
        #[arg(long)]
        skip_fabric_api: bool,
        /// Alamat custom untuk pemain, mis. play.domainkamu.com atau 203.0.113.10 (hanya ditampilkan di status)
        #[arg(long)]
        address: Option<String>,
    },
    /// Pasang domain/subdomain: tampilkan record DNS, cek, lalu simpan
    Domain {
        /// mis. play.domainkamu.com
        name: String,
        #[arg(long)]
        dir: Option<PathBuf>,
        /// host:port dari layanan tunnel (untuk jaringan CGNAT)
        #[arg(long)]
        tunnel: Option<String>,
    },
    /// Buat salinan portable di folder lain / flashdisk
    Portable { folder: PathBuf },
    /// Atur alamat custom yang dicetak `status` untuk pemain (domain/IP publik)
    Address {
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Alamat baru, mis. play.domainkamu.com atau 203.0.113.10:25566
        #[arg(long)]
        set: Option<String>,
        /// Hapus alamat custom, kembali ke IP LAN
        #[arg(long)]
        clear: bool,
        /// Buat/cetak token tantangan TXT (_mchost-verify.<domain>) untuk bukti kontrol DNS
        #[arg(long)]
        verify: bool,
        /// Periksa TXT tantangan + DNS A/AAAA domain custom saat ini
        #[arg(long)]
        check: bool,
    },
    /// Tampilkan log server (logs/latest.log); --follow mengikuti baris baru seperti tail -f
    Logs {
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Jumlah baris terakhir yang dicetak dulu
        #[arg(long, default_value_t = 50)]
        lines: usize,
        /// Terus ikuti baris baru
        #[arg(long)]
        follow: bool,
    },
    /// Jalankan server; konsol server bisa diketik langsung (stop, say, …), Ctrl+C = stop sopan
    Run {
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Restart otomatis saat crash, sebanyak N kali
        #[arg(long, default_value_t = 0)]
        restart: u32,
    },
    /// Cek kesiapan: Java, port, eula, footprint
    Doctor {
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Ringkasan instance: versi, port, alamat untuk pemain, ukuran
    Status {
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Backup world + config + mods ke folder timestamp (terbaik saat server berhenti)
    Backup {
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Folder tujuan backup (default: <parent>/backups/<nama>-<waktu>)
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Perbarui Fabric API (pin tetap) dan mchost-core (jar lokal atau GitHub Release terbaru)
    Update {
        #[arg(long)]
        dir: Option<PathBuf>,
        #[arg(long)]
        core_jar: Option<PathBuf>,
    },
    /// Buka panel kontrol web lokal (127.0.0.1): status, mulai/stop server, konsol, log — tetap dikendalikan dari CLI ini
    Ui {
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Port panel web lokal (default 8787)
        #[arg(long, default_value_t = 8787)]
        port: u16,
        /// Otomatis buka browser ke panel
        #[arg(long)]
        open: bool,
        /// Jalan tersembunyi di system tray Windows (ikon tray, tanpa jendela konsol)
        #[arg(long)]
        tray: bool,
        /// Flag internal untuk proses anak tersembunyi (detach tray); jangan dipakai manual
        #[arg(long, hide = true)]
        hidden: bool,
    },
    /// Pasang mchost sebagai aplikasi: Start Menu + Desktop shortcut (Windows) / menu aplikasi (Linux)
    InstallApp {
        /// Folder instance yang dibuka shortcut (default: instances/mchost)
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Copot mchost dari Start Menu/Desktop dan folder instalasinya
    UninstallApp,
    /// Jalan di background sebagai ikon system tray Windows: klik kanan untuk Buka Panel / Mulai-Stop Server / Keluar
    Tray {
        #[arg(long)]
        dir: Option<PathBuf>,
        #[arg(long, default_value_t = 8787)]
        port: u16,
        /// Langsung buka panel web di browser setelah tray muncul
        #[arg(long)]
        open: bool,
        /// Flag internal untuk proses anak tersembunyi (detach tray); jangan dipakai manual
        #[arg(long, hide = true)]
        hidden: bool,
    },
    /// Cetak versi yang ter-pin di beta ini
    Pins,
}

/// Pengalaman klik-ganda untuk pengguna non-CLI: exe yang dijalankan tanpa
/// argumen (mis. double-click di Explorer) membuka menu interaktif, bukan
/// help yang langsung hilang. Bukan terminal (pipe/skrip) -> tetap help
/// klasik dengan exit code 2. Paksa menu untuk tes: MCHOST_FORCE_MENU=1.
fn no_args_experience() -> Result<()> {
    let interactive = std::io::stdin().is_terminal() || std::env::var("MCHOST_FORCE_MENU").is_ok();
    if !interactive {
        let mut cmd = Cli::command();
        let _ = cmd.print_long_help();
        println!();
        std::process::exit(2);
    }
    loop {
        println!("==================================================");
        println!(
            "  mchost {} — host server Minecraft Fabric 26.1.2",
            pins::MCHOST_VERSION
        );
        println!("==================================================");
        println!("  1) Buka Panel Web            (kontrol server dari browser)");
        println!("  2) Pasang sebagai Aplikasi   (Start Menu + Desktop + tray)");
        println!("  3) Jalankan Server di sini   (konsol terminal ini)");
        println!("  4) Pasang / Perbarui Instance (Minecraft + Fabric + mod)");
        println!("  0) Keluar");
        print!("Pilih [1]: ");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        if std::io::stdin().read_line(&mut line)? == 0 {
            break; // EOF
        }
        let dir = util::resolve_dir(None);
        match line.trim() {
            "" | "1" => {
                println!("Membuka panel web di browser... (Ctrl+C untuk menutup panel)");
                ui::serve(&dir, 8787, true)?;
            }
            "2" => {
                app_install::install_app(&dir)?;
                println!("Memulai mode tray (ikon di system tray) dan membuka panel...");
                tray::run(&dir, 8787, true)?;
            }
            "3" => {
                println!("Menjalankan server... (ketik stop untuk berhenti)");
                run::run_server(&dir, 0)?;
            }
            "4" => {
                if Manifest::load(&dir).is_ok() {
                    println!(
                        "Instance sudah terpasang di {} — memperbarui komponen...",
                        dir.display()
                    );
                    ops::update(&dir, None)?;
                } else {
                    let tpl = profile::template_by_name("smp")
                        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
                    let opts = InstallOptions {
                        dir: dir.clone(),
                        name: "mchost".to_string(),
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
                    install::install(&opts)?;
                }
            }
            "0" | "q" | "keluar" => break,
            other => println!("Pilihan tidak dikenal: '{other}' — ketik angka 0-4."),
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let Some(command) = cli.command else {
        return no_args_experience();
    };
    match command {
        Commands::Install {
            data_dir,
            dir,
            name,
            port,
            players,
            seed,
            memory,
            template,
            core_jar,
            offline,
            force_properties,
            skip_fabric_api,
            address,
        } => {
            let tpl = profile::template_by_name(template.as_deref().unwrap_or("smp"))
                .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
            let mem = match &memory {
                Some(m) => MemoryProfile::parse(m)
                    .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?,
                None => tpl.memory,
            };
            if let Some(d) = &data_dir {
                util::set_data_dir(d)?;
            }
            let opts = InstallOptions {
                dir: dir.unwrap_or_else(util::default_instance_dir),
                name,
                port,
                max_players: players.unwrap_or(tpl.players),
                seed,
                profile: mem,
                online_mode: !offline,
                core_jar,
                force_properties,
                skip_fabric_api,
                public_address: address,
                template_name: tpl.name.to_string(),
                gamemode: tpl.gamemode.to_string(),
                difficulty: tpl.difficulty.to_string(),
                hardcore: tpl.hardcore,
            };
            let m: Manifest = install::install(&opts)?;
            println!(
                "manifest: mchost {} / Minecraft {} / Loader {} / API {}",
                m.mchost, m.minecraft, m.fabric_loader, m.fabric_api
            );
        }
        Commands::Logs { dir, lines, follow } => ops::logs(&util::resolve_dir(dir), lines, follow)?,
        Commands::Run { dir, restart } => run::run_server(&util::resolve_dir(dir), restart)?,
        Commands::Doctor { dir } => ops::doctor(&util::resolve_dir(dir))?,
        Commands::Status { dir } => ops::status(&util::resolve_dir(dir))?,
        Commands::Domain { name, dir, tunnel } => {
            ops::domain(&util::resolve_dir(dir), &name, tunnel)?
        }
        Commands::Portable { folder } => install::make_portable(&folder)?,
        Commands::Address {
            dir,
            set,
            clear,
            verify,
            check,
        } => ops::set_address(&util::resolve_dir(dir), set, clear, verify, check)?,
        Commands::Backup { dir, out } => ops::backup(&util::resolve_dir(dir), out)?,
        Commands::Update { dir, core_jar } => ops::update(&util::resolve_dir(dir), core_jar)?,
        Commands::Ui {
            dir,
            port,
            open,
            tray,
            hidden: _,
        } => {
            if tray {
                tray::run(&util::resolve_dir(dir), port, open)?
            } else {
                ui::serve(&util::resolve_dir(dir), port, open)?
            }
        }
        Commands::InstallApp { dir } => app_install::install_app(&util::resolve_dir(dir))?,
        Commands::UninstallApp => app_install::uninstall_app()?,
        Commands::Tray {
            dir,
            port,
            open,
            hidden: _,
        } => tray::run(&util::resolve_dir(dir), port, open)?,
        Commands::Pins => {
            println!("mchost          : {}", pins::MCHOST_VERSION);
            println!("minecraft       : {}", pins::MINECRAFT_VERSION);
            println!("fabric loader   : {}", pins::FABRIC_LOADER_VERSION);
            println!("fabric installer: {}", pins::FABRIC_INSTALLER_VERSION);
            println!("fabric api      : {}", pins::FABRIC_API_VERSION);
            println!("java minimum    : {}+", pins::JAVA_MAJOR_MIN);
        }
    }
    Ok(())
}
