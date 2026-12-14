# mchost

Host server Minecraft **Fabric 26.1.2** pakai Rust — untuk PC rumahan,
laptop bekas, sampai VPS kecil **512MB–1GB RAM**, di **Linux dan Windows**,
dioperasikan penuh lewat CLI (nyaman dari SSH).

Pemain tidak perlu memasang apa pun: cukup **Minecraft Java 26.1.2 biasa**,
lalu masuk dengan **IP server**. Mod `mchost-core` hidup hanya di server.

> Beta `0.0.14`. Semua versi di-pin: Minecraft 26.1.2 · Fabric Loader 0.20.1 ·
> Fabric API 0.155.5+26.1.2 · Java 25. Desain & alasan teknis: [ARCHITECTURE.md](ARCHITECTURE.md).

## Pasang & jalankan

Butuh [Java 25](https://adoptium.net/temurin/releases/?version=25) di PATH
(Linux: `sudo apt install openjdk-25-jdk`, Windows: `winget install EclipseAdoptium.Temurin.25.JDK`).

```sh
# dari repo ini: cargo build --release, binary di target/release/mchost
mchost install --dir instances/smp --name "SMP Rumah" --memory 1G --players 20 --address play.domainkamu.com
mchost run --dir instances/smp        # konsol server bisa diketik langsung; Ctrl+C = stop sopan
mchost doctor --dir instances/smp     # cek Java/port/eula/footprint
mchost status --dir instances/smp     # alamat untuk pemain (LAN + custom) + ukuran folder
mchost address --dir instances/smp --set mc.domainkamu.com   # ganti alamat custom kapan saja (--clear untuk hapus)
mchost domain play.domainkamu.com --dir instances/smp        # tampilkan record DNS yang harus dibuat, cek, lalu simpan
mchost portable <folder-flashdisk>                           # salinan portable: exe + marker + peluncur; data ikut di folder itu
mchost install --data-dir <folder>                           # ingat folder data pilihanmu untuk semua perintah tanpa --dir
```

Alamat custom (`--address` / `mchost address`) murni untuk ditampilkan ke
pemain lewat `status` — misalnya domain `play.smprumah.com` atau IP publik
`203.0.113.10` (tambah `:port` hanya kalau port-nya bukan 25565). Alamat itu
**tidak** ditulis ke `server.properties` (di sana `server-ip` adalah alamat
bind); untuk internet, domain/IP publikmu harus menunjuk ke mesin ini
dengan port 25565/TCP yang diteruskan di router/VPS.

**Kalau kamu punya domain sendiri**, alurnya tiga langkah:

```sh
mchost address --dir instances/smp --set play.domainkamu.com
# lalu di panel DNS domainmu (registrar/DNS provider):
#   A     play.domainkamu.com -> <IP publik servermu>      (TTL 300)
#   TXT   _mchost-verify.play.domainkamu.com -> mchost-verify=<token dari --verify>
mchost address --dir instances/smp --verify   # cetak token + instruksi TXT
mchost address --dir instances/smp --check    # cek TXT publik + DNS A/AAAA + arah ke IP publik mesin ini
mchost status --dir instances/smp             # baris DNS & Kepemilikan ikut berubah
```

`--check` membaca TXT lewat DNS-over-HTTPS publik dan me-resolve A/AAAA
domainmu, lalu membandingkannya dengan IP publik yang terdeteksi dari
mesin ini. Kalau token TXT cocok, `status` menandai domain itu
`[TERVERIFIKASI TXT]` — artinya kamu terbukti mengontrol DNS-nya.
Penting: **kepemilikan legal** atas domain ditentukan registrar/akun
DNS-mu, bukan oleh teks yang diketik ke mchost — siapa pun bisa mengetik
domain orang lain ke `--set`, tapi hanya pemilik DNS yang bisa memasang
TXT token itu dan mengarahkan A record-nya.

`install` mengunduh Minecraft + Fabric Loader (via Fabric Installer resmi),
Fabric API dari Modrinth (pin versi + verifikasi sha512), dan mod
`mchost-core` bila jar-nya sudah dibangun (`cargo build` mod: lihat bawah).
Fresh install terukur **±67 MB** di luar world — target < 500 MB tercapai
dengan ruang besar.

Profil memori (`--memory`): `384M` (paling ringan: view 3 / sim 2 + cap
metaspace/direct/code-cache, terukur idle ±472 MB), `512M` (view 3 / sim 2),
`1G` (default, view 6 / sim 4), `2G` (view 8 / sim 6). Detail flag JVM +
trade-off: `src/profile.rs`. RSS idle 512M terukur ±499–501 MB; saat pemain
aktif memuat chunk, RSS mendekati heap + ±300 MB non-heap — pilih profil
paling kecil yang masih lancar di `/mchost perf`.

## Pasang sebagai aplikasi Windows

Exe hasil unduhan dari GitHub Release tidak otomatis muncul di Start Menu.
Pasang dirinya sekali saja:

> **Double-click exe tanpa argumen sekarang membuka menu interaktif**
> (Buka Panel Web / Pasang sebagai Aplikasi / Jalankan Server / Pasang
> Instance) — tidak lagi help yang langsung hilang. Pertama kali dijalankan
> dari Downloads, Windows SmartScreen bisa berkata "Windows protected your
> PC" karena exe belum ditandatangani: klik **More info → Run anyway**
> sekali saja. Setelah `install-app`, salinan di `%LOCALAPPDATA%\Programs\mchost\`
> tidak membawa tanda unduhan itu lagi.

```powershell
.\mchost-windows-x64.exe install-app --dir instances\smp
```

Itu menyalin exe (dengan icon mchost tertanam) ke
`%LOCALAPPDATA%\Programs\mchost\`, membuat shortcut **Start Menu** dan
**Desktop** bernama "mchost" (bisa dicari dari Start Windows), dan
mendaftarkannya di Apps & features. Mengklik shortcut menjalankan mode
tray tersembunyi dan langsung membuka panel web. Copot lewat shortcut
"Uninstall mchost" di Start Menu atau `mchost uninstall-app`.
Di Linux, `install-app` memasang binary + entri menu aplikasi `.desktop`.

## Panel web lokal (UI)

```sh
mchost ui --dir instances/smp            # cetak URL + token, lalu buka di browser
mchost ui --dir instances/smp --open     # langsung buka browser
mchost ui --dir instances/smp --port 9000
```

Panel jalan hanya di `127.0.0.1` (tidak pernah ke jaringan luar) dan
API-nya dilindungi token per-sesi yang dicetak CLI saat start — jangan
teruskan port panel ini ke internet. Panelnya kini bertab ala panel
hosting besar (Pterodactyl/Crafty/MCSManager — risetnya di
[docs/references-minecraft-panels.md](docs/references-minecraft-panels.md)):

- **Ringkasan** — kartu KPI (status, pemain online, uptime, RAM proses,
  heap, footprint), status instance, alamat pemain (IP **disamarkan
  secara default** + tombol tampilkan), kontrol Mulai/Stop, profil RAM,
  verifikasi domain, dan aktivitas terakhir.
- **Konsol** — log langsung + kirim perintah ke server.
- **File & Backup** — jelajahi file instance (sandbox), baca file teks,
  buat backup, dan restore backup (dengan auto-backup pra-restore;
  restore ditolak saat server jalan).
- **Setelan & Jadwal** — MOTD/maks pemain, plus jadwal otomatis
  (backup/perintah/restart tiap N jam) yang jalan selama panel hidup.

Semua tetap dikendalikan dari CLI yang sama; perintah lama
(`install`, `run`, `status`, `address`, `backup`, `update`, `doctor`)
tidak berubah. Uji otomatis panel: `python scripts/check_ui.py`.

![Panel web lokal mchost](docs/ui-web-sample.png)

Screenshot terminal (`mchost status`, IP juga ter-mask):

![UI terminal mchost status](docs/ui-status-sample.png)

## Mode tray Windows (background tanpa jendela)

```sh
mchost tray --dir instances/smp            # atau: mchost ui --dir instances/smp --tray
```

Perintah tray me-launch dirinya tersembunyi (tanpa jendela konsol) —
yang terlihat hanya ikon mchost di system tray. Klik kanan ikonnya:
item status server, **Buka Panel Web**, **Buka Konsol (CLI)** (terminal
yang mengikuti log server — tanpa perlu membuka web), **Mulai/Stop
Server Minecraft**, **Keluar**. Klik dua kali ikon juga membuka panel.
Cocok dibuat jalan otomatis:
buat shortcut ke `mchost.exe` dengan argumen `tray --dir <instance>`
dan taruh di folder Startup Windows. Di Linux, tray tidak tersedia —
panel web tetap bisa jalan di background lewat tmux/systemd (lihat ARCHITECTURE.md).

## Aplikasi Android (APK panel)

Folder `android/` berisi aplikasi **Kotlin native** (tanpa WebView/Chromium
— jauh lebih ringan di RAM HP) yang bicara langsung ke API panel:
kartu KPI (status, pemain online, uptime, RAM proses), **▶ Play** /
**■ Stop** server, profil RAM 384M/512M/1G/2G, ganti alamat custom +
verifikasi domain (token TXT), konsol log langsung + kirim perintah,
cek kesiapan (doctor), perbarui komponen, pasang instance, dan tombol
buka panel web penuh di browser untuk file manager. Saat Play ditekan,
foreground service berjalan dengan notifikasi persisten (ada aksi Stop di
notifikasi) supaya proses aplikasi tetap hidup di background sistem HP.

Build APK: `cd android && ./gradlew assembleDebug` (butuh Android SDK 35 +
JDK 17) — atau unduh `mchost-panel.apk` dari GitHub Release (dibangun CI).

Batasan jujur: APK ini adalah **panel kontrol**, bukan mesin server-nya.
Proses Minecraft Java tetap berjalan di tempat panel mchost berjalan
(PC/VPS, atau Termux di HP yang sama). Menjalankan JVM server penuh di
dalam satu APK adalah pekerjaan sekelas POJOLauncher — roadmap, bukan
beta ini.

Perintah lain:

```sh
mchost backup --dir instances/smp     # salin world+config+mods (paling aman saat server stop)
mchost update --dir instances/smp     # refresh Fabric API + mchost-core dari GitHub Release
mchost run --dir instances/smp --restart 3   # auto-restart saat crash
```

## Di dalam game

| Perintah | Fungsi |
|---|---|
| `/sethome [nama]`, `/home [nama]`, `/delhome <nama>`, `/homes` | Home per pemain, tersimpan di `mchost-data.json` folder world |
| Mati → kuburan | Isi inventory masuk ke **peti di lokasi kematian** + pesan kematian berisi koordinat. Hanya pemilik yang bisa membuka petinya — dan saat dibuka, **semua otomatis kembali**: XP yang tadinya jadi orb dipulihkan, armor (termasuk offhand) langsung terpasang, item lain masuk slot asal/inventory, sisanya yang tidak muat **jatuh sebagai item drop di kaki pemain** |
| `/mchost graves` | Daftar kuburan aktif milikmu |
| `/mchost perf` | TPS & MSPT 120 tick terakhir (target MSPT < 50 ms) |
| Anti-xray | Ore terdaftar yang tidak terpapar diganti stone/deepslate **di paket chunk yang dikirim ke pemain** (dunia asli tidak berubah). Konfigurasi: `mchost-antixray.json` di folder world |

## Build mod (opsional, untuk pengembang)

```sh
cd mods/mchost-core
./gradlew build        # Java 25; hasil: build/libs/mchost-core-0.0.02.jar
./gradlew runServer    # smoke test lokal
```

Lalu `mchost install --core-jar mods/mchost-core/build/libs/mchost-core-0.0.02.jar`
(atau taruh jar di `dist/`, installer akan menemukannya).

## GitHub & rollback

Repo: `thewoldaa/mchost-rust` · CI (`.github/workflows/build.yml`) membangun
Rust (Windows+Linux) dan mod Fabric di setiap push.
Setiap beta dirilis sebagai **tag `beta-0.0.14`** + GitHub Release (binary
`.exe`/Linux + jar mod). Ada masalah? Checkout tag sebelumnya atau ambil
binary dari Release lama — rollback kode, bukan downgrade versi Minecraft
(format world 26.1.2 tidak bisa mundur). Backup world sebelum update besar.

Smoke test e2e (server hidup sungguhan sampai `Done`, lalu `stop`):

```sh
python scripts/smoke_server.py --dir instances/smp
```

## Struktur

```
src/                  binary mchost (install/run/doctor/status/backup/update/ui/tray/address)
android/              aplikasi Android panel native Kotlin (tanpa WebView) + foreground service
mods/mchost-core/     mod Fabric server-only: home, kuburan, anti-xray, perf
scripts/smoke_server.py, scripts/check_ui.py (uji panel web end-to-end)
rust/health-score-rs/ eksperimen lama: port scoring Python ke Rust via rust-anything
                        (gate lulus 1249/1249; detail: docs/legacy-rust-anything-port.md)
```
