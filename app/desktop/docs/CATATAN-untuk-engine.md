# Suggestion dari desktop untuk engine

30 Desember 2026, dari nov (desktop) untuk PIC engine. Tanggapan atas `SPEC-playdown-engine-final.md` dan `PLAN-playdown-engine.md`. **Spek engine tidak kami ubah.** Nama dan bentuk di sini usulan; bentuk akhirnya ditentukan tim engine.

## Ringkasan

| Hal | Sikap desktop |
|---|---|
| Jadwal grup di Engine 6, setelah macOS stabil | **Minta dimajukan:** langsung dikerjakan setelah Engine 2, selesai sebelum titik D (bagian 0) |
| Perangkat lama bisa masuk lagi tanpa pairing ulang setelah keluar dari grup (12.3) | **Setuju,** desktop mengikuti |
| Mode demo dibuat tim engine | Kami ikuti, dengan dua permintaan (bagian 3) |
| Satu kode pairing untuk semua jenis perangkat | **Usulan** (bagian 1). Dibutuhkan di tahap pertama grup |
| Perintah yang belum ada di kontrak | **Permintaan** (bagian 2) |
| Desktop di Member pairing ke Master (12.5, K2, plan bab 12 nomor 6) | **Tidak setuju.** Desktop di Member tidak membuka komputer lain sama sekali (bagian 4) |

## 0. Jadwal grup: sebelum titik D

**Masalahnya:** desktop baru tidak membawa fitur SSH, dan penggantinya adalah grup. Bila grup baru dibuat setelah macOS stabil, desktop baru menggantikan Tauri tanpa bisa membuka Mac mini atau server.

**Permintaan:** grup langsung dikerjakan setelah Engine 2, bertahap:

| Tahap | Isi | Setelah |
|---|---|---|
| Grup 1 | Bergabung, menyetujui, mengeluarkan; daftar komputer; `node`; sesi dan **terminal** di Member | Engine 2 (untuk server Linux: Engine 2L) |
| Grup 2 | File dan meters | Engine 3 |
| Grup 3 | Chat | Engine 4 |

- Titik D menunggu ketiganya, selain Engine 5.
- Yang boleh tetap belakangan: "Add computer via SSH", dan versi baru app HP serta halaman browser yang melihat semua komputer. Di Linux cukup `group join` lewat CLI.
- Layar desktopnya sudah jadi dengan data contoh, jadi bisa langsung disambungkan begitu contoh pesannya ada di `contract/`.

Akibatnya pengganti Tauri rilis lebih lama. Itu kami terima. Bila urutan ini berat untuk tim engine, mohon diberi tahu sebelum Engine 2 selesai.

## 1. Pairing: satu kode untuk semua

Di spek sekarang ada dua jalur: `pair` untuk perangkat, dan `group invite` untuk komputer. Di desktop keduanya satu tombol, **Pair a device**. User tidak perlu tahu bedanya sebelum mulai.

**Yang tidak berubah:** semua yang dipakai app HP 1.2.1. Kode 8 huruf dan angka (`K7Q2-9XMF`), berlaku 5 menit, sekali pakai, tutup setelah 5 kali salah, link `playdown://pair?c=…&a=…&n=…`, dan angka konfirmasi 6 digit di kedua layar.

**Yang diusulkan:**

| # | Usulan | Alasan |
|---|---|---|
| 1 | Kode yang sama diterima di `/pair` (HP, tablet, browser) dan `/group/join` (komputer) | Satu popup, satu QR |
| 2 | Link dan QR ditambah `f` = sidik jari Master | Komputer yang bergabung bisa memeriksa Master (12.17). App 1.2.1 hanya membaca `c`, `a`, dan `n`, jadi tidak terganggu |
| 3 | Masa berlaku sama untuk semua: 5 menit | Kodenya satu. Undangan grup di spek sekarang 10 menit |
| 4 | Angka konfirmasi dipakai juga saat komputer bergabung, dan dihitung dengan menyertakan sidik jari kedua komputer | Kode yang diketik tidak membawa sidik jari. Angka yang sama di kedua layar memastikan komputernya benar |
| 5 | Permintaan yang masuk menyebut jenisnya: perangkat atau komputer | Dialog persetujuannya berbeda |

`playdown-engine group invite` di CLI boleh tetap ada, misalnya sebagai nama lain dari `pair`. Untuk server tanpa layar, `group approve` sebaiknya menampilkan angka konfirmasinya.

## 2. Perintah yang belum ada

Tombolnya sudah ada di desktop, tapi perintahnya belum ada di K4 sampai K6.

| Kebutuhan | Usulan | Kelompok | Paling lambat |
|---|---|---|---|
| Lihat log engine | `engine_log` `{lines}` → `{text}`, isinya sama dengan CLI `logs` | `engine` (K6.3) | Engine 2 |
| Hapus riwayat CPU/RAM. Tombolnya disebut di 10.9 | `usage_clear` | `usage`, hanya unix socket (K6.3) | Engine 3 |
| Fork sesi, dari riwayat atau dari satu pesan | `session_fork` `{id, ix?}` → `{id}`. `id` = sesi yang terbuka atau dari riwayat; `ix` = turn terakhir yang ikut. Tanpa `ix`: seluruh percakapan | `chat` (K6.2) | Engine 4 |
| Semua pesan grup | Di bawah | `group` (K6.3) | Contohnya sebelum Engine 2 selesai |

Contoh pesan dan jawaban demonya sebaiknya masuk E1-3 atau E1-4, seperti kelompok lain.

Bila engine tidak bisa menyala, log tidak bisa diminta lewat socket. Mohon ditetapkan di K7 apakah desktop membaca file lognya atau memakai `playdown-engine logs`.

**Pesan grup.** Sebaiknya masuk `contract/` dan mode demo lebih dulu, supaya desktop bisa mulai menyambungkan.

| Perintah | Isi | Untuk |
|---|---|---|
| `group_state` | Peran, dan daftar komputer. Di Member: hanya dirinya dan Master-nya | Halaman Devices |
| `group_join` `{link}` atau `{addr, code}`, `group_join_cancel` | Bergabung, atau batal menunggu | Popup di komputer yang bergabung |
| `group_decide` `{req, ok}` | Setuju atau tolak | Dialog di Master |
| `group_access` `{view}` | Look-only untuk komputer ini | Halaman This Mac, di Member |
| `group_rename` `{node, name}`, `group_remove` `{node}`, `group_leave` | Ganti nama, keluarkan, keluar | Halaman Devices |

- **Isi tiap komputer:** `node`, nama, platform, apakah Master, status (tersambung, offline, perlu update), terakhir terlihat, versi engine, latensi, `caps`, akses, tanggal bergabung, jumlah core dan RAM.
- **Event:** daftar berubah; ada permintaan bergabung (nama, platform, angka konfirmasi); hasil bergabung: menunggu, disetujui, ditolak, tidak dijawab, kode salah atau kedaluwarsa, dikeluarkan.
- **`node`** di permintaan (`ui_attach`, `attach`, `rpc`, upload, `GET /file`) = komputer tujuan; di jawaban dan event = komputer asal. Bila komputer tujuan offline, mohon dijawab dengan alasannya, bukan dibiarkan menggantung.

## 3. Mode demo

| Permintaan | Alasan |
|---|---|
| Pilihan untuk menjalankan shell sungguhan di terminal, misalnya `start --demo --shell` | Terminal buatan tidak cukup untuk menguji `vim`, `claude`, output deras, dan IME |
| Skenario sulit lewat `--scenario`: koneksi putus berkala, engine mati di tengah turn, jawaban lambat, `engine_quit` dijawab `busy`, `caps` sedikit, belum ada sesi, chat ribuan turn | Desktop harus menangani semua keadaan ini, dan mengujinya otomatis |

## 4. Akses satu arah: Member tidak membuka komputer lain

Spek 12.5 dan plan bab 12 nomor 6 membolehkan Desktop di Member pairing ke Master untuk melihat komputer lain. **Kami minta ini dihapus.** Keputusan nov:

| Duduk di | Bisa membuka |
|---|---|
| Master, dan perangkat yang di-pair ke sana | Semua komputer di grup |
| Member | Komputernya sendiri |

- **Di Member, Master hanya terlihat.** Halaman Devices menampilkan nama dan statusnya (tersambung atau tidak). Tidak ada sesi, file, terminal, atau meters-nya.
- **Cukup lewat engine lokal:** `group_state` di Member berisi komputer itu sendiri dan Master-nya, bukan Member lain. Desktop tidak pairing dan tidak menyimpan token.
- **Ditegakkan di engine,** bukan hanya disembunyikan di layar: Master menolak perintah dan permintaan data yang datang dari Member.
- **Pairing ke Master dari komputer yang sudah menjadi Member-nya ditolak,** dengan pesan yang jelas.

Desktop di komputer Standalone yang pairing ke engine lain (baris "Desktop di komputer lain" di K2) tidak kami pakai.
