# Arsitektur mchost

Tujuan: satu binary Rust kecil (`mchost`) yang memasang dan menjalankan
server Minecraft **Fabric 26.1.2** di mesin sekecil mungkin — laptop rumahan,
PC bekas, sampai VPS 512MB–1GB — di Linux maupun Windows, dioperasikan lewat
SSH/CLI. Pemain tidak memasang apa pun: Minecraft Java 26.1.2 biasa + IP
server.

## Peta komponen

```
mchost (Rust CLI, src/)
├── install   Unduh Fabric Installer -> Minecraft 26.1.2 + Loader 0.20.1,
│             Fabric API dari Modrinth (pin + verifikasi sha512),
│             mod mchost-core, eula.txt, server.properties ringan, manifest
├── run       Spawn JVM (flag profil RAM), konsol dua arah ala tmux/screen,
│             Ctrl+C -> `stop` sopan, opsi restart saat crash
├── doctor    Java >=25, port bebas, eula, footprint
├── status    Versi terpasang, MOTD/port, IP LAN untuk pemain, ukuran folder
├── backup    Salin world + config + mods (paling aman saat server stop)
├── update    Refresh Fabric API (pin tetap) + mchost-core dari GitHub Release
├── ui        Panel web lokal di 127.0.0.1 (src/ui.rs + src/ui.html embedded),
│             tab ala panel hosting besar: Ringkasan (KPI: pemain online
│             dari log, uptime, RSS proses, heap), Konsol, File & Backup
│             (file manager sandbox + backup/restore), Setelan & Jadwal
│             (MOTD/pemain max, jadwal backup/command/restart di manifest,
│             dicek thread tiap 30s). API JSON bertoken per-sesi; IP
│             termask secara default di halaman. Riset referensi panel:
│             docs/references-minecraft-panels.md.
├── install-app/uninstall-app
│             Windows: salin exe ke Programs\mchost, shortcut Start Menu +
│             Desktop (tray --open), entri registry Uninstall; icon exe
│             tertanam dari assets/mchost.ico via winres (build.rs).
│             Linux: ~/.local/bin + .desktop + icon PNG.
└── tray      Windows: ikon system tray + menu popup (Win32 manual via
              windows-sys, src/tray.rs). Proses me-detach dirinya dengan
              CREATE_NO_WINDOW + flag internal --hidden. Di Linux fallback
              ke panel web foreground (background lewat tmux/systemd).

android/      Aplikasi Kotlin NATIVE (tanpa WebView — Chromium dihapus
              agar RAM HP ringan) yang bicara langsung ke API panel:
              KPI, Play/Stop, profil RAM, alamat + verifikasi domain,
              konsol log langsung, doctor/update/install, foreground
              service ber-notifikasi. APK = panel kontrol; JVM server-nya
              tetap di host panel (PC/VPS/Termux) — embedded JVM = roadmap.

mods/mchost-core (Fabric, server-only, Java 25, tanpa mappings — 26.1 unobfuscated)
├── /home family     /sethome /home /delhome /homes (JSON di folder world)
├── Kuburan          Mati -> isi inventory masuk peti di lokasi kematian,
│                    XP orb dibatalkan & disimpan; pemilik membuka peti ->
│                    XP kembali, armor terpasang otomatis, item lain ke
│                    inventory, kelebihan jatuh di kaki pemain sebagai drop
├── Anti-xray        Konfigurasi ore tersembunyi (mchost-antixray.json);
│                    obfuscation paket chunk: lihat status di bawah
└── /mchost perf     Meter TPS/MSPT dari 120 tick terakhir
```

## Kenapa bisa ringan

1. **Heap kecil yang jujur** — profil 512M/1G/2G (`src/profile.rs`) mengatur
   `-Xms/-Xmx` + flag G1GC gaya Aikar yang dipangkas untuk heap mungil.
2. **`view-distance` + `simulation-distance` rendah** (512M: 4/3, 1G: 6/4,
   2G: 8/6) — tuas CPU/RAM terbesar di server vanilla, jauh lebih efektif
   daripada utak-atik flag JVM mana pun.
3. **`sync-chunk-writes=false`** — I/O chunk async, latency jauh lebih kecil
   di disk lambat (terima risiko saat mati paksa tanpa stop).
4. **Footprint file kecil** — installer menghapus jar installer + cache-nya,
   tidak ada panel web, tidak ada daemon. Fresh install terukur **±67 MB**
   di luar world (server.jar 60MB adalah porsi terbesar).
5. **Mod server-only** — tidak ada aset client, tidak ada render loop,
   kuburan memakai peti vanilla.

Trade-off yang disadari: view-distance kecil terasa di panoramic view;
512M hanya realistis untuk SMP rumahan beberapa pemain. Naikkan profil
hanya setelah `/mchost perf` (MSPT) benar-benar mendekati 50ms secara
konsisten — dan profil dulu (spark/lag-goggles), jangan menembak membabi buta.

## Domain & alamat publik

Alamat custom (`mchost address --set`) hanya label untuk pemain; yang
membuatnya benar-benar bisa dipakai dari internet adalah DNS + jaringan:
A/AAAA record domain → IP publik server, port TCP server terbuka
(25565 atau port lain + SRV `_minecraft._tcp` kalau bukan default).
Kepemilikan tidak bisa dibuktikan dari teks: siapa pun bisa mengetik
domain orang lain. Yang bisa dibuktikan mesin adalah **kontrol DNS saat
ini**, lewat challenge TXT `_mchost-verify.<domain>` berisi token acak
(`--verify` membuat token, `--check` membaca TXT itu dari DNS-over-HTTPS
publik, me-resolve A/AAAA, dan membandingkan dengan IP publik yang
terdeteksi dari mesin ini). Kepemilikan legal tetap wewenang
registrar/akun DNS pemilik domain.

## Map besar, latency kecil

- Seed bisa dikunci sejak install (`mchost install --seed <seed>`), jadi
  peta yang sama bisa direproduksi di mesin manapun.
- Pre-generasi chunk radius besar **belum** termasuk beta 0.0.01: di vanilla
  Fabric tidak ada perintah indisputable untuk itu tanpa mod tambahan
  (jalur yang direncanakan: mod pregen server-only yang memuat chunk dalam
  radius yang diminta saat server offline dari pemain, tanpa forceload yang
  menumpuk). Sampai itu jadi, cara termurah: nyalakan server profil 2G
  semalaman untuk memanaskan spawn area, lalu turunkan ke profil harian.
  Jangan menaikkan view-distance permanen demi "map besar" — itu menukar
  latensi semua pemain demi area yang belum tentu dijelajahi.

## Anti-xray

Pendekatan target: **obfuscation paket chunk** — saat server mengirim chunk
ke pemain, ore berharga yang tidak terpapar udara/penetrasi pandang diganti
stone/deepslate di paketnya saja (dunia asli tidak berubah). Ini cara
ringan (tanpa pekerjaan per-tick) yang dipakai engine anti-xray modern.

Status beta 0.0.01: terimplementasi dan terverifikasi terhadap sumber
26.1.2 hasil `genSources`. Hook-nya mixin ke
`ClientboundLevelChunkPacketData.extractChunkData` (titik vanilla menulis
tiap `LevelChunkSection` ke packet); untuk section yang mengandung ore
terdaftar, `AntiXrayObfuscator` menyalin section (`LevelChunkSection.copy()`),
mengganti ore yang keenam sisinya tertutup di salinannya saja, lalu menulis
salinan itu. Ore di tepi chunk diperlakukan terlihat (tidak disembunyikan).
Konfigurasi daftar ore ada di `mchost-antixray.json` (folder world).
Catatan jujur: jalur ini terverifikasi compile + boot + logika salinan
section, tetapi belum diuji dari klien Minecraft sungguhan di beta ini —
uji manual berikutnya: undang pemain, bandingkan ore yang terlihat sebelum/
sesudah mining penghalang di sekitarnya.

## Versi, rollback, rilis

- Semua versi di-pin di satu tempat: `src/pins.rs` (Rust) dan
  `gradle.properties` (mod) — Minecraft 26.1.2, Loader 0.20.1,
  Fabric API 0.155.5+26.1.2, Java 25.
- GitHub = sumber kebenaran: `main` selalu bisa dibangun CI
  (`.github/workflows/build.yml`: Rust Windows+Linux, mod Fabric).
- Setiap beta = tag `beta-0.0.01`, `beta-0.0.02`, … + GitHub Release berisi
  binary `mchost` (Windows/Linux) dan `mchost-core-*.jar`.
- Rollback = checkout tag lama / pakai binary dari Release lama. World
  dibuat versi 26.1.2 tidak boleh diturunkan versinya mundur lintas format
  dunia — rollback aman artinya rollback *kode mchost*, bukan downgrade
  Minecraft. Backup dulu sebelum update besar (`mchost backup`).

## Peta jalan setelah beta 0.0.01

1. Uji anti-xray dari klien sungguhan + pre-gen chunk server-only +
   world-border awal.
2. TUI terminal opsional ala `htop` — panel web lokal (`mchost ui`) sudah
   jadi jalur utama; konsol server langsung tetap ada di `mchost run`.
3. Panel HTTP lokal opsional (token, bind localhost) — hanya kalau CLI
   terbukti kurang.
4. Profil 384M eksperimental untuk VPS mungil (butuh bukti MSPT, bukan klaim).
