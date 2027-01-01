# Hasil Desktop 0

30 Desember 2026. Flutter 3.50.4 (stable), macOS, build release. Kode uji ada di `experiments/`; ini bukan kode aplikasi.

| # | Percobaan | Jawaban | Syarat |
|---|---|---|---|
| 1 | Memakai kode `playdown-mobile` | Berhasil | Tidak ada |
| 2 | Banyak window | Berhasil | Memakai API internal Flutter |
| 3 | Terminal | Berhasil | Memakai fork `xterm` (tambalan kecil) |
| 4 | Editor | Berhasil | Memakai fork `re_editor` (satu tambalan) |
| 5 | Seleksi, shortcut, menu, drag file | Berhasil | Pembungkus kecil per blok chat; kode native kecil untuk drag file |
| 6 | Mermaid dan HTML | Berhasil | CSP dan larangan navigasi wajib dipasang |

## 1. Memakai kode `playdown-mobile`

- Seluruh aplikasi HP lolos build untuk macOS sebagai *path dependency*, tanpa mengubah apa pun (62 MB). Yang dijalankan hanya layar chat, bukan seluruh aplikasi.
- Layar chat HP jalan di atas komputer palsu: transkrip, tabel, kode, kartu pertanyaan, dan penyimpanan `sqflite`. 200 pembaruan streaming selesai dalam 1,7 detik; memori 157 MB.
- `PdLink`, `LinkHub`, dan `ChatSync` bisa dibangun dengan Flutter 3.32.8 dan 3.50.4 dari satu salinan, yaitu versi cabang `ios12`. 118 tes lolos di keduanya. Beda dengan `main` hanya penulisan parameter konstruktor (`this._kind`) di `link.dart` dan `chat_sync.dart`.
- Paket bersama belum perlu dipisah.
- Plugin kamera dan suara ikut terbawa. Belum dicoba di macOS; tombol mikrofon perlu izin di `Info.plist` atau disembunyikan.

## 2. Banyak window

- Tiga window dari satu proses: ketikan masuk ke window yang benar, data bersama tampil di semua window, ukuran bisa diubah.
- 20 window dibuka lalu ditutup tanpa crash (memori 132 ke 168 MB; kebocoran tidak diperiksa lebih jauh). Window pertama bisa ditutup dan yang lain tetap jalan.
- **Risiko:** di channel stable, `enable-windowing` ditandai *Unavailable*. Percobaan ini menyalakan `isWindowingEnabled` dari kode. Flutter menulis bahwa API ini bisa berubah bahkan di versi *patch*.
- Penanganannya: versi Flutter dikunci, semua pemakaian API window ditaruh di satu file, dan tes ini diulang sebelum menaikkan Flutter. Cadangan tetap: satu window dengan beberapa workspace.
- Setiap kolom ketik harus mengirim `viewId`. `xterm` tidak melakukannya, jadi huruf tidak sampai ke terminal sebelum ditambal.

## 3. Terminal

Diuji dengan stub satu PTY lewat unix socket, memakai pesan terminal yang sama dengan HP.

- Output 20,9 MB selesai dalam 1,5 detik tanpa frame di atas 16,7 ms. Ctrl+C saat output banjir: 0,3 detik sampai prompt.
- Lolos: IME, dead key, seleksi, klik ganda, ⌘C, ⌘V, `vim` beserta mouse. `claude` diuji hanya sampai layar pertamanya (pertanyaan percaya folder).
- Bug `xterm` 4.0.0 yang ditambal di `experiments/third_party/xterm`:
  1. `viewId` tidak dikirim (lihat nomor 2).
  2. Setelah scrollback dihapus (`clear`), nomor baris salah, sehingga seleksi tidak muncul dan salinannya kosong.
  3. Saat scrollback penuh lalu lebar window berubah, urutan baris rusak.
  4. Teks yang disalin dari layar Claude kehilangan spasi.
  5. Perintah keyboard dari `vim` dibaca sebagai garis bawah dan redup.
- Tes untuk nomor 2 sampai 5 ada di `test/playdown_test.dart`. Nomor 2 sampai 4 dipastikan gagal di versi asli. Tes bawaan `xterm` yang bisa dijalankan hasilnya sama di versi asli dan versi tambalan; dua file tidak bisa dimuat di keduanya karena butuh paket `mockito`.
- Aplikasi HP memakai `xterm` yang sama, jadi nomor 2 sampai 5 kemungkinan besar terjadi juga di sana.
- **Belum beres:** emoji gabungan (keluarga, warna kulit) tampil terpisah dan bendera tampil sebagai huruf. Teks Arab tidak tersambung.

## 4. Editor

| | 10.000 baris (0,5 MB) | 50.000 baris (2,5 MB) |
|---|---|---|
| Buka | 11 ms | 63 ms |
| Scroll, frame di atas 16,7 ms | 0 | 0 |
| Cari semua | 22 ms (8.000 hasil) | 263 ms (40.000 hasil) |
| Ganti semua | 61 ms | 280 ms |

- Lolos: split dengan isi yang sama, undo, IME, warna sintaks.
- Sebelum ditambal, pencarian di 50.000 baris makan 8 detik dan "ganti semua" tidak berbuat apa-apa selama pencarian belum selesai.
- "Ganti semua" memasukkan teks apa adanya; `$1` dari regex tidak didukung.

## 5. Seleksi, shortcut, menu, drag file

- Lolos: seleksi lintas pesan, tetap terpilih saat balasan bertambah, terus bertambah saat scroll, ⌘C, ⌘K di aplikasi, ⌘S dari menu Mac.
- Teks dari beberapa pesan tersalin **tanpa baris baru**. Pembungkus `Block` di `e3_desk/lib/chat.dart` memperbaikinya di daftar contoh. Di chat asli, pembungkus itu harus dipasang di `lib/ui/chat` milik `playdown-mobile`.
- Drag file butuh kode Swift kecil (`DropView`). Yang diuji adalah penerimaan file dan posisinya; drag sungguhan dari Finder belum dicoba.

## 6. Mermaid dan HTML

- Diagram Mermaid tampil di `WKWebView`, sekitar 1,5 detik termasuk membuka window.
- Tanpa CSP, halaman uji bisa menghubungi server lewat gambar, `fetch`, WebSocket, dan `sendBeacon`. Dengan CSP `default-src 'none'`, tidak ada yang tembus. Navigasi dan pembacaan file lokal tertolak.

## Mengulang uji

```
cd experiments/e3_desk
flutter build macos --release
./run.sh terminal|editor|chat|blocks|preview <folder hasil>
```

Window uji muncul di depan dan clipboard tertimpa selama uji berjalan.
