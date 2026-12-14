# mchost

Host server Minecraft **Fabric 26.1.2** pakai Rust — untuk PC rumahan,
laptop bekas, sampai VPS kecil **512MB–1GB RAM**, di **Linux dan Windows**,
dioperasikan penuh lewat CLI (nyaman dari SSH).

Pemain tidak perlu memasang apa pun: cukup **Minecraft Java 26.1.2 biasa**,
lalu masuk dengan **IP server**. Mod `mchost-core` hidup hanya di server.

> Beta `0.0.01`. Semua versi di-pin: Minecraft 26.1.2 · Fabric Loader 0.20.1 ·
> Fabric API 0.155.5+26.1.2 · Java 25. Desain & alasan teknis: [ARCHITECTURE.md](ARCHITECTURE.md).

## Pasang & jalankan

Butuh [Java 25](https://adoptium.net/temurin/releases/?version=25) di PATH
(Linux: `sudo apt install openjdk-25-jdk`, Windows: `winget install EclipseAdoptium.Temurin.25.JDK`).

```sh
# dari repo ini: cargo build --release, binary di target/release/mchost
mchost install --dir instances/smp --name "SMP Rumah" --memory 1G --players 20
mchost run --dir instances/smp        # konsol server bisa diketik langsung; Ctrl+C = stop sopan
mchost doctor --dir instances/smp     # cek Java/port/eula/footprint
mchost status --dir instances/smp     # alamat untuk pemain + ukuran folder
```

`install` mengunduh Minecraft + Fabric Loader (via Fabric Installer resmi),
Fabric API dari Modrinth (pin versi + verifikasi sha512), dan mod
`mchost-core` bila jar-nya sudah dibangun (`cargo build` mod: lihat bawah).
Fresh install terukur **±67 MB** di luar world — target < 500 MB tercapai
dengan ruang besar.

Profil memori (`--memory`): `512M` (view 4 / sim 3), `1G` (default, view 6 /
sim 4), `2G` (view 8 / sim 6). Detail flag JVM + trade-off: `src/profile.rs`.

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
| Mati → kuburan | Isi inventory masuk ke **peti di lokasi kematian**, lengkap dengan pesan kematian berisi koordinat. Hanya pemilik yang bisa membuka petinya. XP orb tetap jatuh seperti vanilla di lokasi kematian (di dekat kuburannya) |
| `/mchost graves` | Daftar kuburan aktif milikmu |
| `/mchost perf` | TPS & MSPT 120 tick terakhir (target MSPT < 50 ms) |
| Anti-xray | Ore terdaftar yang tidak terpapar diganti stone/deepslate **di paket chunk yang dikirim ke pemain** (dunia asli tidak berubah). Konfigurasi: `mchost-antixray.json` di folder world |

## Build mod (opsional, untuk pengembang)

```sh
cd mods/mchost-core
./gradlew build        # Java 25; hasil: build/libs/mchost-core-0.0.01.jar
./gradlew runServer    # smoke test lokal
```

Lalu `mchost install --core-jar mods/mchost-core/build/libs/mchost-core-0.0.01.jar`
(atau taruh jar di `dist/`, installer akan menemukannya).

## GitHub & rollback

Repo: `thewoldaa/mchost-rust` · CI (`.github/workflows/build.yml`) membangun
Rust (Windows+Linux) dan mod Fabric di setiap push.
Setiap beta dirilis sebagai **tag `beta-0.0.01`** + GitHub Release (binary
`.exe`/Linux + jar mod). Ada masalah? Checkout tag sebelumnya atau ambil
binary dari Release lama — rollback kode, bukan downgrade versi Minecraft
(format world 26.1.2 tidak bisa mundur). Backup world sebelum update besar.

Smoke test e2e (server hidup sungguhan sampai `Done`, lalu `stop`):

```sh
python scripts/smoke_server.py --dir instances/smp
```

## Struktur

```
src/                  binary mchost (install/run/doctor/status/backup/update)
mods/mchost-core/     mod Fabric server-only: home, kuburan, anti-xray, perf
scripts/smoke_server.py
rust/health-score-rs/ eksperimen lama: port scoring Python ke Rust via rust-anything
                        (gate lulus 1249/1249; detail: docs/legacy-rust-anything-port.md)
```
