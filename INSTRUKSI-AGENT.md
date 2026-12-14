# Instruksi lanjutan mchost (setelah v0.0.9)

## Sudah dikerjakan (jangan ditulis ulang)
- Web: kontrol server di atas, teks panjang tidak terpotong, chip status DNS, tombol Salin alamat, aktivitas terbaru di atas.
- CLI `status`: kolom rata, baris dibungkus, status server, warna di Windows Terminal.
- Backup dari panel/jadwal: `save-off` → `save-all flush` → salin → `save-on`.
- Versi: tampil versi biner + versi saat instance dipasang.

## Tugas berikutnya (satu per satu, `cargo test` dan `cargo clippy` tiap selesai)
1. Ganti jeda 3 detik di `safe_backup` (src/ui.rs): tunggu baris log "Saved the game", batas 60 detik. Selesai bila dunia besar ter-backup utuh.
2. Retensi backup: simpan N terbaru (default 10), jangan hapus folder `pre-restore`. Tambah unit test.
3. `safe_backup` juga dipakai restore bila server hidup, atau tolak restore dengan pesan jelas.
4. Server dari `mchost run` di terminal lain: `save-off` tidak terkirim; tampilkan peringatan saat port aktif tetapi tidak dikelola panel.
5. Uji di Windows: warna CLI, tombol Salin, backup saat server hidup.

## Aturan
Panel tetap hanya 127.0.0.1 dengan token. IP tetap disamarkan. Jangan menambah dependensi tanpa alasan.
