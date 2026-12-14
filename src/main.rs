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

/// mchost — lightweight Minecraft Fabric 26.1.2 server host, from a home PC
/// to a small 512MB-1GB VPS. Players only need stock Minecraft Java 26.1.2
/// and join by the server IP — the mchost mod lives only on the server.
#[derive(Parser)]
#[command(name = "mchost", version = "0.0.16-beta", about, long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Install Minecraft + Fabric Loader + Fabric API + mchost-core mod into an instance folder
    Install {
        /// Keep all data (world, mods, backups) in this folder, remembered afterwards
        #[arg(long, conflicts_with = "dir")]
        data_dir: Option<PathBuf>,
        /// Server instance folder (default: instances/mchost)
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Server name / MOTD
        #[arg(long, default_value = "mchost")]
        name: String,
        /// Server port
        #[arg(long, default_value_t = 25565)]
        port: u16,
        /// Maximum players (default follows the template)
        #[arg(long)]
        players: Option<u32>,
        /// World seed (empty = random from Minecraft)
        #[arg(long)]
        seed: Option<String>,
        /// Memory profile: 384M, 512M, 1G, or 2G (default follows the template)
        #[arg(long)]
        memory: Option<String>,
        /// Instance template like a panel 'egg': smp (default), mini, ramai, hardcore
        #[arg(long)]
        template: Option<String>,
        /// Path to the mchost-core jar (default: search dist/ or the mod build)
        #[arg(long)]
        core_jar: Option<PathBuf>,
        /// Offline-style: keep the port as-is without online-mode (default in server.properties: online-mode=true)
        #[arg(long)]
        offline: bool,
        /// Overwrite an existing server.properties
        #[arg(long)]
        force_properties: bool,
        /// Skip downloading the Fabric API from Modrinth
        #[arg(long)]
        skip_fabric_api: bool,
        /// Custom address for players, e.g. play.yourdomain.com or 203.0.113.10 (shown in status only)
        #[arg(long)]
        address: Option<String>,
    },
    /// Set up a domain/subdomain: show the DNS records, check them, then save
    Domain {
        /// e.g. play.yourdomain.com
        name: String,
        #[arg(long)]
        dir: Option<PathBuf>,
        /// host:port from a tunnel service (for CGNAT networks)
        #[arg(long)]
        tunnel: Option<String>,
    },
    /// Create a portable copy in another folder / USB drive
    Portable { folder: PathBuf },
    /// Set the custom address printed by `status` for players (domain/public IP)
    Address {
        #[arg(long)]
        dir: Option<PathBuf>,
        /// New address, e.g. play.yourdomain.com or 203.0.113.10:25566
        #[arg(long)]
        set: Option<String>,
        /// Clear the custom address, back to the LAN IP
        #[arg(long)]
        clear: bool,
        /// Create/print the TXT challenge token (_mchost-verify.<domain>) as proof of DNS control
        #[arg(long)]
        verify: bool,
        /// Check the challenge TXT + A/AAAA DNS of the current custom domain
        #[arg(long)]
        check: bool,
    },
    /// Show the server log (logs/latest.log); --follow keeps following new lines like tail -f
    Logs {
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Number of last lines printed first
        #[arg(long, default_value_t = 50)]
        lines: usize,
        /// Keep following new lines
        #[arg(long)]
        follow: bool,
    },
    /// Run the server; type server commands right in the console (stop, say, …), Ctrl+C = graceful stop
    Run {
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Auto-restart on crash, up to N times
        #[arg(long, default_value_t = 0)]
        restart: u32,
    },
    /// Check readiness: Java, port, EULA, footprint
    Doctor {
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Instance summary: versions, port, player address, size
    Status {
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Back up world + config + mods to a timestamped folder (best while the server is stopped)
    Backup {
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Backup destination folder (default: <parent>/backups/<name>-<time>)
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Update the Fabric API (pin unchanged) and mchost-core (local jar or latest GitHub Release)
    Update {
        #[arg(long)]
        dir: Option<PathBuf>,
        #[arg(long)]
        core_jar: Option<PathBuf>,
    },
    /// Open the local web control panel (127.0.0.1): status, start/stop server, console, log — still driven from this CLI
    Ui {
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Local web panel port (default 8787)
        #[arg(long, default_value_t = 8787)]
        port: u16,
        /// Bind address for the panel (default 127.0.0.1; Docker sets 0.0.0.0 inside the container)
        #[arg(long, default_value = "127.0.0.1")]
        bind: String,
        /// Automatically open the browser to the panel
        #[arg(long)]
        open: bool,
        /// Run hidden in the Windows system tray (tray icon, no console window)
        #[arg(long)]
        tray: bool,
        /// Internal flag for the hidden detached child process (tray detach); do not use manually
        #[arg(long, hide = true)]
        hidden: bool,
    },
    /// Install mchost as an app: Start Menu + Desktop shortcuts (Windows) / app menu (Linux)
    InstallApp {
        /// Instance folder the shortcuts open (default: instances/mchost)
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Remove mchost from the Start Menu/Desktop and its installation folder
    UninstallApp,
    /// Run in the background as a Windows system tray icon: right-click for Open Panel / Start-Stop Server / Exit
    Tray {
        #[arg(long)]
        dir: Option<PathBuf>,
        #[arg(long, default_value_t = 8787)]
        port: u16,
        /// Open the web panel in the browser right after the tray appears
        #[arg(long)]
        open: bool,
        /// Internal flag for the hidden detached child process (tray detach); do not use manually
        #[arg(long, hide = true)]
        hidden: bool,
    },
    /// Print the versions pinned in this beta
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
        println!("  1) Open Web Panel            (control the server from your browser)");
        println!("  2) Install as App            (Start Menu + Desktop + tray)");
        println!("  3) Run Server here           (this terminal console)");
        println!("  4) Install / Update Instance (Minecraft + Fabric + mod)");
        println!("  0) Exit");
        print!("Choose [1]: ");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        if std::io::stdin().read_line(&mut line)? == 0 {
            break; // EOF
        }
        let dir = util::resolve_dir(None);
        match line.trim() {
            "" | "1" => {
                println!("Opening the web panel in your browser... (Ctrl+C to close the panel)");
                ui::serve(&dir, 8787, "127.0.0.1", true)?;
            }
            "2" => {
                app_install::install_app(&dir)?;
                println!("Starting tray mode (system tray icon) and opening the panel...");
                tray::run(&dir, 8787, true)?;
            }
            "3" => {
                println!("Starting the server... (type stop to quit)");
                run::run_server(&dir, 0)?;
            }
            "4" => {
                if Manifest::load(&dir).is_ok() {
                    println!(
                        "Instance already installed in {} — updating components...",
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
            "0" | "q" | "exit" | "keluar" => break,
            other => println!("Unknown choice: '{other}' — type a number 0-4."),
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
            bind,
            open,
            tray,
            hidden: _,
        } => {
            if tray {
                tray::run(&util::resolve_dir(dir), port, open)?
            } else {
                ui::serve(&util::resolve_dir(dir), port, &bind, open)?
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
