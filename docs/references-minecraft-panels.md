# Reference Minecraft hosting panels (GitHub) — what mchost adopted

Researched from each project's own repo and documentation.
mchost's principle stays: **one Rust binary, no Docker/database/separate
daemon, runs on 512MB–1GB** — so we adopt their UX and ecosystem
patterns, not their heavy architectures.

## Panels studied

| Panel | Repo | Architecture | Main strengths |
|---|---|---|---|
| Pterodactyl Panel + Wings | github.com/pterodactyl/panel, /wings | PHP+React + MariaDB/Redis + a Go daemon per node, servers in Docker | Per-server dashboard, live console, file manager, schedules (sequenced tasks), backups (+restore), granular subusers, eggs (templates), allocations |
| Pelican | github.com/pelican/panel, /wings | Pterodactyl fork (Laravel/Filament + Wings), SQLite by default | Modern Pterodactyl UX without mandatory MySQL, Pterodactyl-compatible egg ecosystem |
| Crafty Controller | gitlab.com/crafty-controller/crafty-4 (GPLv3) | Python (Tornado) single app, host processes (no mandatory container) | Closest single-machine relative of mchost: schedules, configurable backups + retention, player & config management from the web |
| MCSManager | github.com/MCSManager/MCSManager (Apache-2.0) | Node: panel + daemon per machine, Docker optional | One-click installs from templates/marketplace, multi-user, composable dashboard cards |
| PufferPanel | github.com/pufferpanel/pufferpanel (Apache-2.0) | Go, SQLite by default, processes/containers, JSON templates | JSON templates per game = lightweight "eggs", users own their servers |

## Adopted into mchost (the lightweight version)

| Reference pattern | mchost implementation |
|---|---|
| Per-server dashboard cards (Pterodactyl/MCSManager) | Overview tab with KPI cards: status, players online (tracked from the log), uptime, process RSS, configured heap, footprint |
| Live console (all) | Console tab + live mini-log on the overview |
| File manager (Pterodactyl/Crafty/MCSManager) | Files & Backups tab: sandboxed browsing + text viewing inside the instance folder |
| Backup list/create/restore (Pterodactyl) | Backup list, create from UI, restore with automatic pre-restore backup; refuses while the server runs |
| Schedules/task sequences (Pterodactyl/Crafty) | backup/command/restart schedules every N hours (stored in the manifest), run during panel/tray lifetime, run-now + delete from the UI |
| Eggs/templates (Pterodactyl/PufferPanel/MCSManager marketplace) | Built-in instance templates (`smp`, `mini`, `ramai`, `hardcore` — RAM profile + players + game rules); community marketplace = roadmap |
| Per-server settings (Crafty/Pterodactyl) | MOTD + max players from the UI (written to server.properties), RAM profile — port/online-mode stay in the file/CLI for safety |
| Granular permissions & subusers (Pterodactyl/MCSManager) | **Not yet** — local single-token panel first; this only matters once the panel is exposed multi-user |
| Separate nodes/daemons, Docker, databases (Pterodactyl/MCSManager) | **Deliberately not adopted** — conflicts with the one-binary <500MB goal on 512MB–1GB RAM |

## What stays distinctive about mchost

- One Rust binary for install + host + tray + panel + (APK panel), not a PHP/Node/Python stack plus a database.
- Pinned, verified server installs (Fabric 26.1.2), fresh footprint ~67 MB excluding the world.
- Server-only mod (homes, auto-restoring graves, anti-xray) — players need only stock Minecraft Java.
