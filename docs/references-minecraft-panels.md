# Referensi panel hosting Minecraft (GitHub) — yang diadopsi mchost

Riset Mei→Desember 2026 dari repo & dokumentasi resmi masing-masing.
Prinsip mchost tetap: **satu binary Rust, tanpa Docker/database/daemon
terpisah, jalan di 512MB–1GB** — jadi yang diadopsi adalah pola UX &
ekosistemnya, bukan arsitektur beratnya.

## Panel yang dipelajari

| Panel | Repo | Arsitektur | Kekuatan utama |
|---|---|---|---|
| Pterodactyl Panel + Wings | github.com/pterodactyl/panel, /wings | PHP+React + MariaDB/Redis + daemon Go per node, server di Docker | Dashboard per-server, konsol live, file manager, schedules (task berurutan), backups (+restore), subuser granular, eggs (template), allocations |
| Pelican | github.com/pelican/panel, /wings | Fork Pterodactyl (Laravel/Filament + Wings), SQLite default | UX modern ala Pterodactyl tanpa MySQL wajib, egg ecosystem yang kompatibel |
| Crafty Controller | gitlab.com/crafty-controller/crafty-4 (GPLv3) | Python (Tornado) satu aplikasi, proses eksisting (tanpa container wajib) | Satu-mesin paling dekat dengan mchost: jadwal, backup terkonfigurasi + retention, kelola pemain & config dari web |
| MCSManager | github.com/MCSManager/MCSManager (Apache-2.0) | Node: panel + daemon per mesin, Docker opsional | One-click install dari template/marketplace, multi-user, dashboard kartu yang bisa disusun |
| PufferPanel | github.com/pufferpanel/pufferpanel (Apache-2.0) | Go, SQLite default, proses/container, template JSON | Template JSON per game = "egg" ringan, user punya server sendiri |

## Diadopsi di mchost (versi ringan)

| Pola referensi | Implementasi mchost |
|---|---|
| Dashboard kartu per server (Pterodactyl/MCSManager) | Kartu KPI: status, pemain online (dari log join/list), uptime, RSS proses, heap terkonfigurasi, footprint — tab Ringkasan |
| Konsol live (semua) | Tab Konsol + log langsung dari proses yang dikelola panel |
| File manager (Pterodactyl/Crafty/MCSManager) | Tab File & Backup: browse + baca file teks, dibatasi sandbox folder instance |
| Backups list/create/restore (Pterodactyl) | Daftar backup, buat dari UI, restore dengan auto-backup pra-restore; restore ditolak saat server jalan |
| Schedules/task sequence (Pterodactyl/Crafty) | Jadwal backup/command/restart tiap N jam (manifest), jalan selama panel/tray hidup, bisa run-now & hapus dari UI |
| Eggs/templates (Pterodactyl/PufferPanel/MCSManager marketplace) | Template instance bawaan ala egg: `smp`, `mini`, `ramai`, `hardcore` (profil RAM + pemain + aturan game); marketplace komunitas = roadmap |
| Settings per server (Crafty/Pterodactyl) | MOTD + maks pemain dari UI (ditulis ke server.properties), profil RAM — port/online-mode sengaja tetap di file/CLI demi keamanan |
| Permission granular & subuser (Pterodactyl/MCSManager) | **Belum** — panel lokal single-token dulu; model ini baru relevan kalau panel diekspos multi-user |
| Node/daemon terpisah, Docker, DB (Pterodactyl/MCSManager) | **Sengaja tidak diadopsi** — bertentangan dengan target satu binary <500MB di RAM 512MB–1GB |

## Yang tetap jadi pembeda mchost

- Satu binary Rust untuk install + host + tray + panel + (APK panel), bukan stack PHP/Node/Python + database.
- Instalasi server ter-pin & terverifikasi (Fabric 26.1.2), footprint fresh ~67MB di luar world.
- Mod server-only (home, kuburan auto-restore, anti-xray) — pemain cukup Minecraft Java biasa.
