# mchost

A lightweight Minecraft **Fabric 26.1.2** server host in Rust — for a home PC,
an old laptop, or a small **512MB–1GB** VPS, on **Linux and Windows**,
operated entirely from the CLI (SSH-friendly).

Players install nothing: stock **Minecraft Java 26.1.2** and join by the
server IP. The `mchost-core` mod lives only on the server.

> Beta `0.0.16`. Everything is pinned: Minecraft 26.1.2 · Fabric Loader 0.20.1 ·
> Fabric API 0.155.5+26.1.2 · Java 25. Design rationale: [ARCHITECTURE.md](ARCHITECTURE.md).
> This page is English (the project's primary language); the web panel and
> the Android app let each user switch between English and Bahasa Indonesia.

## Install & run

Needs [Java 25](https://adoptium.net/temurin/releases/?version=25) on PATH
(Linux: `sudo apt install openjdk-25-jdk`, Windows: `winget install EclipseAdoptium.Temurin.25.JDK`).

```sh
# from this repo: cargo build --release → binary at target/release/mchost
mchost install --dir instances/smp --name "Home SMP" --memory 1G --players 20 --address play.yourdomain.com
mchost run --dir instances/smp        # type server commands right in the console; Ctrl+C = graceful stop
mchost doctor --dir instances/smp     # check Java/port/EULA/footprint
mchost status --dir instances/smp     # player address (LAN + custom) + folder size
mchost address --dir instances/smp --set mc.yourdomain.com   # change the custom address anytime (--clear to remove)
mchost domain play.yourdomain.com --dir instances/smp        # print the DNS records to create, check them, then save
mchost portable <usb-folder>          # portable copy: exe + marker + launcher; data lives in that folder
mchost install --data-dir <folder>    # remember your chosen data folder for all commands without --dir
```

> **Double-clicking the exe with no arguments** opens an interactive menu
> (Open Web Panel / Install as App / Run Server / Install Instance) — it no
> longer just flashes help and disappears. The first time you run it from
> Downloads, Windows SmartScreen may say *"Windows protected your PC"*
> because the exe is unsigned: click **More info → Run anyway** once.
> After `install-app`, the copy in `%LOCALAPPDATA%\Programs\mchost\`
> no longer carries that download mark.

The custom address (`--address` / `mchost address`) is only displayed to
players via `status` — e.g. domain `play.yourserver.com` or the public IP
`203.0.113.10` (append `:port` only when the port isn't 25565). It is
**not** written to `server.properties` (there `server-ip` is the bind
address); for the internet your domain/public IP must point to this machine
with TCP 25565 forwarded on the router/VPS.

**If you own a domain**, the flow is three steps:

```sh
mchost address --dir instances/smp --set play.yourdomain.com
# then in your domain's DNS panel (registrar/DNS provider):
#   A     play.yourdomain.com -> <your server's public IP>      (TTL 300)
#   TXT   _mchost-verify.play.yourdomain.com -> mchost-verify=<token from --verify>
mchost address --dir instances/smp --verify   # print the token + TXT instructions
mchost address --dir instances/smp --check    # check the public TXT + A/AAAA + direction to this machine's public IP
mchost status --dir instances/smp             # the DNS & Ownership rows update
```

`--check` reads TXT over public DNS-over-HTTPS and resolves A/AAAA,
then compares against the public IP detected from this machine. If the
TXT token matches, `status` marks the domain `[VERIFIED TXT]` — that
proves you control its DNS. **Legal ownership** of a domain is still
decided by your registrar/DNS account, not by text typed into mchost —
anyone can type someone else's domain into `--set`, but only the DNS
owner can install that TXT token and point the A record.

`install` downloads Minecraft + Fabric Loader (via the official Fabric
Installer), the Fabric API from Modrinth (pinned version + sha512
verified), and the `mchost-core` mod if its jar has been built (see
below) or fetched from GitHub Releases. Templates (`--template smp|mini|ramai|hardcore`)
pick RAM profile + player count + game rules in one name, in the spirit
of a hosting panel "egg".

Memory profiles (`--memory`): `384M` (lightest: view 3 / sim 2 + capped
metaspace/direct/code-cache, measured ~472 MB idle), `512M` (view 3 / sim 2),
`1G` (default, view 6 / sim 4), `2G` (view 8 / sim 6). JVM flag details and
trade-offs: `src/profile.rs`. Measured idle RSS on a 512M heap is ~499–501 MB;
under player load RSS approaches heap + ~300 MB of non-heap — pick the
smallest profile that stays smooth on `/mchost perf`.

## Docker (VPS / cloud / Armbian)

```sh
git clone https://github.com/thewoldaa/mchost-rust && cd mchost-rust
docker compose up -d            # pulls ghcr.io/thewoldaa/mchost-panel:beta-0.0.16
docker compose logs -f          # copy the panel URL (with token) and open it
```

Or plain docker:

```sh
docker volume create mchost-data
docker run -d --name mchost --restart unless-stopped \
  -p 8787:8787 -p 25565:25565 -v mchost-data:/data \
  ghcr.io/thewoldaa/mchost-panel:beta-0.0.16
docker logs mchost              # panel URL with token, printed at startup
```

The image is multi-arch (`linux/amd64` + `linux/arm64` — x86 VPSes,
Raspberry Pi / Armbian boards). Inside, `mchost ui` serves the panel on
`8787` (token-protected; keep it behind a firewall or an HTTPS reverse
proxy for public use) and players join on `25565`. First start: open the
panel and press **Install instance** — Minecraft, Fabric and the mod
download into the `/data` volume and survive restarts. Set the container
memory limit at least ~1G above the JVM heap profile you pick in the
panel (compose example: `mem_limit: 3g` for a 1G/2G heap). Building from
source instead of pulling: `docker compose up -d --build`.

## Install as a Windows app

```powershell
.\mchost-windows-x64.exe install-app --dir instances\smp
```

This copies the exe (with the mchost icon embedded) to
`%LOCALAPPDATA%\Programs\mchost\`, creates **Start Menu** and **Desktop**
shortcuts named "mchost" (searchable from the Windows Start menu), and
registers it in Apps & features. Clicking a shortcut starts the hidden
tray mode and opens the web panel. Uninstall via the Start Menu
"Uninstall mchost" shortcut or `mchost uninstall-app`
(the instance/world folder is never deleted). On Linux, `install-app`
installs the binary plus a `.desktop` app-menu entry.

## Local web panel (UI)

```sh
mchost ui --dir instances/smp            # print URL + token, then open in a browser
mchost ui --dir instances/smp --open     # open the browser immediately
mchost ui --dir instances/smp --port 9000
```

The panel binds only to `127.0.0.1` (never to an outside network) and its
API is protected by the per-session token printed by the CLI — do not
forward the panel port to the internet. It is tabbed like the big hosting
panels (Pterodactyl/Crafty/MCSManager — research notes in
[docs/references-minecraft-panels.md](docs/references-minecraft-panels.md)),
and **everything the CLI can do, the panel can do too**, with easier
settings and a **language switcher (EN/ID)** in the header:

- **Overview** — KPI cards (status, players online, uptime, process RAM,
  heap, footprint), instance status, player address (IP **masked by
  default**, with a show/hide toggle for safe screenshots), custom-domain
  editing + TXT verification, Start/Stop, RAM profile, recent activity,
  and a live log — pressing Play switches you to the Console tab so
  startup progress is visible immediately.
- **Console** — live server log + command input.
- **Files & Backups** — browse the instance folder (sandboxed), read text
  files, create backups, and restore (with an automatic pre-restore
  backup; restore is refused while the server runs).
- **Settings & Schedules** — MOTD/max players, readiness (doctor) checks,
  install/update components, pinned versions, and automatic schedules
  (backup/command/restart every N hours while the panel lives).

All of it stays driven from the same CLI; existing commands
(`install`, `run`, `status`, `address`, `backup`, `update`, `doctor`)
are unchanged. Automated panel test: `python scripts/check_ui.py`.

![mchost web panel](docs/ui-web-sample.png)

Terminal screenshot (`mchost status`, IPs masked too):

![mchost status terminal](docs/ui-status-sample.png)

## Windows tray mode (background, no window)

```sh
mchost tray --dir instances/smp            # or: mchost ui --dir instances/smp --tray
```

The tray command re-launches itself hidden (no console window) — all you
see is the mchost icon in the system tray. Right-click it: a status item,
**Open Web Panel**, **Open Console (CLI)** (a terminal running
`mchost logs --follow`, so you can watch the log without the web UI),
**Start/Stop Minecraft Server**, **Exit**. Double-clicking the icon also
opens the panel. For autostart, put a shortcut to `mchost.exe` with
argument `tray --dir <instance>` in the Windows Startup folder.
On Linux there is no tray; run the web panel in the background via
tmux/systemd (see ARCHITECTURE.md).

## Android app (APK panel)

The `android/` folder contains a **native Kotlin** app (no WebView/Chromium —
far lighter on phone RAM) that talks directly to the panel API: KPI cards,
**▶ Play** / **■ Stop** server, RAM profile (384M/512M/1G/2G), custom-domain
editing + TXT verification, live console log + command input, readiness
(doctor) check, component update, instance install, and a foreground
service with a persistent notification (with a Stop action) so Play keeps
the process alive in the phone's background. The app UI is available in
English and Bahasa Indonesia (follows the system language; the panel web
language can be switched independently in its header).

Build the APK: `cd android && ./gradlew assembleDebug` (needs Android SDK 35
+ JDK 17) — or download `mchost-panel.apk` from the GitHub Release (built by CI).

Honest boundary: the APK is a **control panel**, not the server itself.
The Minecraft Java process still runs where the mchost panel runs
(PC/VPS, or Termux on the same phone). Running a full JVM server inside
one APK is POJOLauncher-class work — roadmap, not this beta.

Other commands:

```sh
mchost backup --dir instances/smp     # copy world+config+mods (safest while the server is stopped)
mchost update --dir instances/smp     # refresh Fabric API + mchost-core from the latest GitHub Release
mchost run --dir instances/smp --restart 3   # auto-restart on crash
```

## In game

| Command | What it does |
|---|---|
| `/sethome [name]`, `/home [name]`, `/delhome <name>`, `/homes` | Per-player homes, stored in `mchost-data.json` in the world folder. `/home` with no match falls back: your single home teleports you; several homes are listed |
| Death → grave | Inventory goes into a **chest at the death spot** (in-game messages in EN/ID per `mchost-config.json` `"language"`). Only the owner can open it — and opening it **returns everything automatically**: XP orbs are captured and restored, armor (incl. offhand) auto-equips, other items go back to their slots/inventory, and overflow **drops as items at your feet** |
| `/mchost graves` | Your active graves |
| `/mchost perf` | TPS & MSPT over the last 120 ticks (target MSPT < 50 ms) |
| Anti-xray | Ores below the surface are disguised as stone/deepslate/netherrack **in the chunk packets only** (the world itself is unchanged); mining next to a hidden ore reveals it instantly. Config: `mchost-antixray.json` in the world folder |

## Building the mod (for developers)

```sh
cd mods/mchost-core
./gradlew build        # Java 25; output: build/libs/mchost-core-0.0.04.jar
./gradlew runServer    # local smoke test
```

Then `mchost install --core-jar mods/mchost-core/build/libs/mchost-core-0.0.04.jar`
(or drop the jar in `dist/`, the installer will find it).

## GitHub & rollback

Repo: `thewoldaa/mchost-rust` · CI (`.github/workflows/build.yml`) builds
Rust (Windows+Linux), the Fabric mod, and the Android APK on every push.
Each beta ships as a **tag `beta-0.0.16`** + GitHub Release (Windows and
Linux binaries, mod jar, APK). Trouble? Check out the previous tag or
grab binaries from the older Release — rollback means rolling back
*mchost code*, not downgrading Minecraft (a 26.1.2 world format cannot
go backwards). Back up the world before big updates.

End-to-end smoke test (real server boot to `Done`, then `stop`):

```sh
python scripts/smoke_server.py --dir instances/smp
```

## Layout

```
src/                  the mchost binary (install/run/doctor/status/backup/update/ui/tray/address)
android/              native Kotlin Android panel app (no WebView) + foreground service
mods/mchost-core/     server-only Fabric mod: homes, graves, anti-xray, perf meter
scripts/smoke_server.py, scripts/check_ui.py (end-to-end web panel test)
rust/health-score-rs/ legacy experiment: Python scoring ported to Rust via rust-anything
                        (gate passed 1249/1249; details: docs/legacy-rust-anything-port.md)
```
