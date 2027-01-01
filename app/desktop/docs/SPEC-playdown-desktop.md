# playdown-desktop: spesifikasi

Status: diusulkan, 30 Des 2026, sudah mengikuti review kedua, kecuali A1 dan A2 yang diganti konsep Master (R8.3), dan sudah disesuaikan dengan spek engine final (R8.4) dan revisi 5-nya (R8.5). Disusun dari Playdown v0.41.1, `playdown-remote` v0.12.1, dan `playdown-mobile` 1.2.1.

Untuk yang mengerjakan **desktop**: aplikasi Flutter. Semua yang dibutuhkan ada di file ini.

Jalan sendiri dengan mode demo engine (bab 5), tidak menunggu engine yang lengkap. Mulai dari **Desktop 0** (R4).

Pasangannya: `playdown-engine/docs/SPEC-playdown-engine.md`, disebut "spek engine" di sini.

Rujukan di teks: **bab 4** = Bagian A, **R4** = Bagian B, **K4** = Bagian C.

## Daftar isi

**Bagian A: Spesifikasi** (apa yang dibuat)

- [1. Tujuan](#1-tujuan)
- [2. Arsitektur](#2-arsitektur)
- [3. Fitur](#3-fitur)
- [4. Sambungan ke engine](#4-sambungan-ke-engine)
- [5. Mode demo: engine tiruan](#5-mode-demo-engine-tiruan)
- [6. Aturan tampilan](#6-aturan-tampilan)
- [7. Data milik desktop](#7-data-milik-desktop)
- [8. Syarat non-fungsional](#8-syarat-non-fungsional)

**Bagian B: RFC** (kenapa dan urutan kerjanya)

- [R1. Ringkasan](#r1-ringkasan)
- [R2. Masalah](#r2-masalah)
- [R3. Usulan](#r3-usulan)
- [R4. Tahapan](#r4-tahapan)
- [R5. Pengujian](#r5-pengujian)
- [R6. Risiko](#r6-risiko)
- [R7. Pertanyaan terbuka](#r7-pertanyaan-terbuka)
- [R8. Tanggapan review](#r8-tanggapan-review)

**Bagian C: Kontrak pesan** (salinan lama; acuannya spek engine revisi 5)

- [K1. Aturan](#k1-aturan)
- [K2. Jalur](#k2-jalur)
- [K3. Alamat HTTP](#k3-alamat-http)
- [K4. Pesan di `/ws`](#k4-pesan-di-ws)
- [K5. Perintah `rpc` yang ada](#k5-perintah-rpc-yang-ada)
- [K6. Tambahan](#k6-tambahan)
- [K7. Menjalankan engine](#k7-menjalankan-engine)
- [K8. Uji kontrak](#k8-uji-kontrak)
- [K9. Mengubah kontrak](#k9-mengubah-kontrak)

# Bagian A: Spesifikasi

## 1. Tujuan

`playdown-desktop` adalah aplikasi Flutter untuk macOS yang menggantikan Playdown versi Tauri. Linux dan Windows menyusul dari kode yang sama.

- Hanya tampilan dan interaksi. Terminal, chat, file, dan remote dikerjakan engine.
- Fokusnya dua: **chat Claude Code** dan **terminal**, ditambah editor file.
- Bisa membuka sesi di komputer ini **dan di komputer lain** yang menjalankan engine. Satu komputer menjadi **Master** dan yang lain bergabung ke sana (2.2). Desktop selalu bicara ke engine lokal; engine yang meneruskan ke komputer lain.
- Dibuat dan diuji dengan **mode demo** engine, tanpa menunggu engine yang lengkap. Pindah ke engine yang sebenarnya tidak mengubah kode Dart.

**Bukan tujuan:** logika sesi di sisi desktop, chat untuk agent selain Claude Code, akses Wi-Fi, serta fitur SSH, git, dan worktree versi Tauri.

## 2. Arsitektur

```
┌──────────────────────────────────────────────┐
│ playdown-desktop (Flutter)                   │
│                                              │
│  window, tab, split, menu, shortcut          │
│  chat     terminal     editor     panel      │
│  ──────────────────────────────────────────  │
│  lapisan data: LinkHub, PdLink, ChatSync     │  ← dipakai ulang dari playdown-mobile
│  pembuka koneksi: unix socket                │  ← baru
└─────────┬────────────────────────────────────┘
          │ engine.sock
          ▼
  engine di komputer ini  ◄── Tailscale ──►  engine di komputer lain
  (mode demo sampai siap)                    (Mac atau server Linux)
```

Pesannya proto 12, sama dengan app HP. Isi terminal dan chat komputer lain datang lewat socket yang sama.

- **Tidak ada Rust di dalam proses desktop.** Engine adalah program terpisah.
- **Satu koneksi saja,** ke engine lokal, berapa pun komputer di grup. Desktop tidak pernah membuka koneksi jaringan sendiri ke komputer lain.
- **Sesi dikenali dengan `node` + `id`,** karena ID sesi hanya unik di komputernya. Tab, layout, draf, dan anotasi menyimpan keduanya sejak Desktop 1, walau komputer lain baru tampil di Desktop 5.
- **Kode bersama tidak disalin.** Awalnya `playdown-mobile` dipakai sebagai dependensi lewat path. Paling lambat di titik gabung A, bagian bersama dipisah menjadi paket sendiri (2.1).
- **Flutter 3.50.4,** sama dengan `playdown-mobile` cabang `main`. Kode mobile butuh Dart 3.14; Flutter dari Homebrew di Mac nov (Dart 3.12) tidak cukup.

### 2.1 Susunan folder

Sampai titik gabung A, kode desktop ada di `playdown-desktop/`. Setelah itu source Flutter pindah ke folder `app/` di repo `playdown`:

```
app/
  core/      paket Dart: LinkHub, PdLink, ChatSync, model. Satu-satunya salinan
  mobile/    app HP dan tablet
  desktop/   app desktop
```

`core/` harus bisa dibangun dengan Flutter 3.50.4 **dan** 3.32.8 (Dart 3.8), karena app iOS 12 memakai versi lama itu. Sintaks Dart yang lebih baru tidak boleh dipakai di sana.

### 2.2 Master dan komputer yang bergabung

| Peran | Artinya | Yang terlihat di desktop-nya |
|---|---|---|
| Sendiri (awal) | Belum ada komputer lain | Komputer ini saja |
| **Master** | Menerima komputer lain, HP, tablet, dan browser | Semua komputer di grup |
| Bergabung (Member) | Punya satu Master | Komputer ini saja. Master-nya tampil di halaman Devices, hanya nama dan statusnya |

- **Akses satu arah.** Master membuka Member; Member tidak bisa membuka Master atau Member lain: tidak ada sesi, file, terminal, atau meters-nya. Tidak ada saklar untuk mengubahnya. Komputer yang dipakai untuk membuka komputer lain harus menjadi Master.
- Komputer yang **menampilkan kode** menjadi Master. Komputer yang **memasukkan kode** itu bergabung ke sana.
- HP, tablet, dan browser cukup di-pair sekali, ke Master, lalu bisa membuka semua komputer.
- **Browser adalah perangkat, seperti HP.** Ia di-pair dari perangkat ke Master, bukan dari engine ke engine. Jadi browser yang kebetulan dibuka di komputer Member juga boleh, dengan kode dari Master. Aplikasi Desktop di komputer itu tetap tidak bisa membuka komputer lain.
- Satu komputer hanya punya satu Master. Master tidak bisa bergabung ke Master lain sebelum semua komputernya dilepas.
- Saat sebuah komputer bergabung, perangkat yang pernah di-pair ke sana kehilangan akses. Sebelum bergabung, Desktop menyebut nama perangkat itu dan menjelaskan bahwa komputer ini tidak bisa lagi membuka komputer lain. Setelah komputer itu keluar, remote mati; begitu dinyalakan, perangkat lama bisa masuk lagi tanpa pairing ulang.
- **Bila Master mati atau tidur,** HP dan browser kehilangan akses ke semua komputer. Sesi di komputer lain tetap jalan dan tetap bisa dipakai di komputernya sendiri. Karena itu Master sebaiknya komputer yang selalu menyala.
- App HP 1.2.1 dan halaman browser sekarang hanya melihat sesi di Master. Versi baru yang melihat semua komputer **selesai bersama titik D**. App iOS 12 tetap 1.2.1, jadi hanya melihat Master.
- Selama menjadi Member, remote dan pairing tidak bisa dinyalakan. Popup pairing menyebut nama Master-nya.

## 3. Fitur

Kolom "Tahap" merujuk ke R4. Kolom "Butuh" menyebut `caps` di K6; tanda - berarti cukup pesan yang sudah ada. Bila kelompok itu tidak diumumkan engine, fiturnya disembunyikan.

### 3.1 Sesi

| ID | Fitur | Butuh | Tahap |
|---|---|---|---|
| D-01 | Render terminal (`xterm.dart`, seperti di app HP), hanya untuk terminal yang terlihat; sisanya replay dari engine | `terminal` | 1 |
| D-05 | Tab, split pane, drag, dock bawah/kanan | `terminal` | 1 |
| D-02 | Render chat: hanya chat yang terlihat dan turn di sekitar layar. Turn lama diminta lewat `ui_page` | - | 2 |
| D-03 | Composer: draf, lampiran, menu slash, riwayat pesan | `chat` untuk skill | 2 |
| D-04 | Kartu izin, tool, diff, dan workflow. "Show more" mengambil isi penuh | `row` | 2 |
| D-07 | Riwayat sesi Claude: daftar, cari, resume, fork | - | 2 |
| D-08 | Pindah terminal ⇄ chat | `chat` | 2 |
| D-06 | "In use on another device" dan "Take back here" | `terminal` | 4 |

### 3.2 Editor

| ID | Fitur | Butuh | Tahap |
|---|---|---|---|
| D-10 | Editor, tab, split, find/replace, quick open, outline | - | 3 |
| D-14 | Buffer yang belum disimpan. Milik desktop dan diamankan sebelum window ditutup | - | 3 |
| D-15 | Pohon file dan cari isi file | `files` | 3 |
| D-11 | Preview markdown, Mermaid, gambar, dan HTML. Mermaid dan HTML memakai webview sistem yang hanya dibuat saat preview dibuka | `preview` | 4 |
| D-12 | Annotate dan kirim ke agent | - | 4 |

### 3.3 Aplikasi

| ID | Fitur | Butuh | Tahap |
|---|---|---|---|
| D-20 | Multi-window, menu, command palette, shortcut, tema, zoom | - | 1 |
| D-21 | Layar Settings, termasuk pengaturan milik engine | `settings` | 1 |
| D-27 | Menjalankan engine bila belum hidup, menyambung ulang bila putus | `hold` | 1 |
| D-28 | Status engine: hidup/mati, versi, memory, jumlah sesi, tombol Stop, mode Engine | `engine` | 1 |
| D-29 | Session Detail dan grafik 1 jam, 24 jam, 7 hari | `detail`, `usage` | 3 |
| D-22 | Panel Meters, dan halaman Devices: satu daftar untuk komputer, HP, tablet, dan browser, dengan satu popup pairing (3.5) | `remote`, `quota` | 4 |
| D-23 | Notifikasi macOS saat desktop terbuka | - | 4 |
| D-24 | Voice input: mikrofon di desktop, transkripsi di engine | `voice` | 4 |
| D-25 | Agent setup dan skill browser | `setup` | 4 |
| D-26 | Update aplikasi dan pemasangan CLI | `update` | 4 |

### 3.4 Komputer lain

**Wajib sebelum titik D** (Desktop 5). Selama engine tidak mengumumkan `group`, ada satu baris "Other computers · Coming soon" di halaman Devices dan di pemilih folder, dan "Join another computer · Coming soon" di popup pairing. Tidak ada tombol yang bisa ditekan.

| ID | Fitur | Butuh | Tahap |
|---|---|---|---|
| D-30 | Bergabung ke Master dari popup **Pair a device** yang sama: tempel link, atau isi alamat dan kode (3.5) | `group` | 5 |
| D-34 | Di Master: menyetujui komputer yang bergabung, mengganti nama, dan mengeluarkannya | `group` | 5 |
| D-35 | Di komputer yang bergabung: melihat Master-nya di Devices (nama dan status saja), mengatur akses ke komputer ini (penuh atau look-only), dan keluar (Leave) | `group` | 5 |
| D-31 | Daftar komputer: label Master, tersambung atau tidak, terakhir terlihat, dan versi engine | `group` | 5 |
| D-32 | Sesi, terminal, chat, file, dan meters komputer lain, dengan layar yang sama seperti komputer ini | sama dengan fiturnya | 5 |
| D-33 | Menyalin file ke komputer lain (`import_file`) dan dari sana (`GET /file`), diteruskan engine | `group` | 5 |

- Yang **hanya untuk komputer ini**: mode Engine, tombol Stop, update, pairing, Telegram, dan transkripsi suara. Pembagiannya ada di K6.3.
- Bila sebuah komputer hanya memberi akses look-only, tombol yang menulis disembunyikan.
- Pesan untuk grup ada di spek engine revisi 5 (K6.3 sampai K6.5). Untuk mendapat isi dari Member, desktop mengirim `nodes_watch` `{on: true}`.
- "Add computer via SSH" menyusul setelah titik D. Sebelum itu server bergabung lewat CLI.

### 3.5 Popup "Pair a device"

Satu popup di halaman Devices untuk semua jenis.

| Yang masuk | Yang ditampilkan | Cara masuk |
|---|---|---|
| App HP dan tablet | QR, atau alamat dan kode 8 karakter | Disetujui di sini, setelah angka konfirmasi 6 digit dicocokkan. Penuh atau look-only |
| Browser | Alamat HTTPS dan kode 6 angka, atau link yang sudah membawa kodenya | Langsung masuk dengan izin penuh, tanpa pertanyaan. Look-only diatur setelahnya di halaman perangkat |
| Komputer lain | Kode 8 karakter yang sama, atau link khusus komputer (`computer.link`, membawa `f` = sidik jari Master) | Disetujui di sini, setelah angka konfirmasi dicocokkan |

- **Kode browser hanya ada saat HTTPS menyala.** Bila mati, barisnya berisi tombol untuk menyalakannya, dengan peringatan soal log sertifikat publik.
- **Sisa waktu dibaca dari `expires`** (sekarang 10 menit), bukan angka tetap. Kode bisa dipakai beberapa perangkat selama popup terbuka. Lima kode salah menutupnya; tampil sama seperti kode yang habis waktunya, dengan tombol **New code**.
- Bila engine tidak mengumumkan `group`, baris komputer tidak ada dan "Join another computer" bertuliskan Coming soon.

**Hasil bergabung** (`join.state`), di komputer yang bergabung:

| `state` | Yang tampil |
|---|---|
| `waiting` | "Approve on <Master>", dan angka konfirmasi |
| `approved` | Halaman Devices, dengan Master-nya |
| `denied`, `timeout` | Ditolak, atau tidak ada yang menjawab. Tombol coba lagi |
| `code` | Kembali ke isian, dengan pesan kode salah atau kedaluwarsa |
| `fingerprint` | Itu bukan komputer yang membuat link. Kode tidak dikirim |
| `removed` | Komputer ini berdiri sendiri lagi (4.2) |

## 4. Sambungan ke engine

### 4.1 Menyala dan tersambung

**Komputer ini:**

1. Desktop menjalankan `playdown-engine start --hold` (K7). Perintah itu selesai setelah socket siap.
2. Desktop membuka `/ws?engine=1` lewat unix socket, membaca `hello`, lalu mengirim `engine_hold`.
3. `caps` dibaca, dan fitur yang tidak tersedia disembunyikan.
4. Bila `caps` memuat `limits`, desktop meminta teks panjang dengan `client_limits` sebelum `ui_attach` pertama.

**Komputer lain** memakai koneksi yang sama:

1. Desktop membaca daftar komputer dari engine lokal, dan mengikuti perubahannya.
2. Pesan untuk sesi di komputer lain menyertakan `node`. Tanpa `node`, artinya komputer ini.
3. Fitur yang tidak tersedia di komputer itu disembunyikan, menurut `caps` miliknya.
4. `engine_hold` dan `engine_quit` hanya berlaku untuk engine lokal. Menutup desktop di laptop tidak menghentikan engine di server.

Gangguan di satu komputer tidak memengaruhi yang lain.

### 4.2 Yang dilihat user

| Kejadian | Perilaku |
|---|---|
| Engine belum hidup | Dijalankan otomatis. Bila gagal, tampil alasan dan tombol coba lagi |
| Koneksi putus | Isi terakhir tetap tampil, ditandai tidak tersambung. Menyambung ulang sendiri, lalu attach lagi |
| Engine crash | Dijalankan lagi, dan chat ditawari resume. Terminal yang hilang disebutkan |
| `playdown-engine` versi lebih lama | Tetap dipakai. Fitur yang belum ada disembunyikan |
| `api` tidak didukung | Tampil "Engine perlu di-restart", jumlah sesi yang akan berhenti, dan tombolnya. Tidak pernah dipaksa |
| Izin folder ditolak | Folder disebut namanya, dengan tombol ke System Settings |

**Komputer lain:**

| Kejadian | Perilaku |
|---|---|
| Tidak bisa dicapai | Isi terakhir tetap tampil selama desktop terbuka, ditandai tidak tersambung. Mencoba lagi sendiri. Desktop tidak bisa menyalakan engine di sana |
| Master tidak bisa dicapai | Komputer ini tetap bisa dipakai. Tampil bahwa HP dan browser tidak bisa masuk sampai Master kembali |
| Dikeluarkan oleh Master | Komputer ini kembali berdiri sendiri. Tersedia tombol bergabung lagi |
| App HP terlalu lama | Di daftar tertulis bahwa ia hanya membuka Master, dan perlu di-update |
| `api` tidak didukung | Tampil "Engine di komputer itu perlu di-update". Tidak ada tombol restart |
| Komputer itu masih memakai versi Tauri | Tidak bisa bergabung. Tampil bahwa ia butuh `playdown-engine` |

### 4.3 Menutup

| Kejadian | Perilaku |
|---|---|
| Satu window ditutup | Sesi tetap jalan |
| Cmd+Q atau window terakhir (bawaan) | Desktop keluar tanpa bertanya, engine dan sesi tetap jalan (mode Engine), dan ikon Playdown tetap ada di menu bar macOS |
| Desktop dimatikan paksa atau crash | Sama: engine dan ikon tetap jalan. Ikon adalah program kecil tersendiri (`macos/MenuBar`), bukan bagian dari proses desktop |
| Ikon di menu bar | Jumlah sesi, **Open Playdown**, dan **Stop engine** (bertanya dulu bila ada yang bekerja). Angka di sebelah ikon: berapa yang menunggu jawaban. Hilang saat engine dihentikan. Kalau engine crash, ikon tetap ada dengan tanda peringatan dan **Start engine**; ikon tidak pernah menyalakan engine sendiri |
| Cmd+Q atau window terakhir, "Keep running after quitting" dimatikan | Tanpa ikon. Mengirim `engine_quit`; bila ada sesi yang bekerja, tampil konfirmasi: berhenti, batal, atau **Tetap jalan di belakang** |
| Cmd+Q, engine dijalankan lewat CLI, saat login, atau systemd | Sama: `engine_quit` hanya melepas pegangan desktop, tanpa konfirmasi |
| Sesi di komputer lain sedang bekerja | Tetap jalan, dan tidak ikut dihitung di konfirmasi |
| Ada buffer belum disimpan | Ditanyakan dulu, sebelum `engine_quit` |

## 5. Mode demo: engine tiruan

Mode demo adalah `playdown-engine` yang sama, dijalankan dengan isi buatan. Dibuat **tim engine** (E1-1, E1-3, E1-4 di plan mereka), jadi desktop tidak membuat program tiruan sendiri. Ia tidak menjalankan `claude`, tidak membaca file user, tidak membuka port, dan tidak ikut di build rilis.

```bash
export PLAYDOWN_ENGINE_HOME=~/.playdown-demo
cargo run --manifest-path engine/Cargo.toml --features demo -- start --demo
```

Pindah ke engine yang sebenarnya adalah pengaturan (`PLAYDOWN_ENGINE_BIN` dan `PLAYDOWN_ENGINE_HOME`), bukan perubahan kode. **Tidak ada `if (demo)` di kode Dart.**

Satu kelompok fitur boleh pindah bila uji kontraknya lolos di mode demo dan di engine, dan uji layar desktop yang sama lolos dengan keduanya.

### 5.1 Yang diminta dari mode demo

Keduanya diterima tim engine (`--shell` di E1-8, `--scenario` di E1-9). Nama skenario mereka: `drop`, `crash`, `slow`, `busy`, `few-caps`, `empty`, `long`. Di tabel ini `flaky` = `drop`, `old` = `few-caps`, dan sebagian `heavy` = `long`. Untuk grup, demo bisa jalan sebagai Master dengan satu Member buatan, atau sebagai Member.

- **Terminal dengan shell sungguhan,** untuk menguji `vim`, `claude`, output deras, dan IME.
- **Skenario sulit:**

| Skenario | Menguji |
|---|---|
| `empty` | Belum ada sesi dan workspace |
| `heavy` | 6 chat panjang, 12 terminal, output deras |
| `slow` | Jawaban tertunda |
| `flaky` | Koneksi putus berkala, pesan ditolak (`ui_ack` dengan `busy`, `gone`) |
| `crash` | Engine mati di tengah turn |
| `old` | `caps` sedikit, seperti engine versi lama |
| `busy` | `engine_quit` dijawab `busy` |
| `view` | Akses look-only |
| `group`, `member`, `master-off`, `removed` | Komputer lain. Baru dibutuhkan di Desktop 5 |

Bila skenario tidak tersedia, desktop mengujinya dengan jawaban tiruan di dalam uji Dart. Sambungan sungguhannya lalu baru teruji dengan engine.

### 5.2 Sebelum mode demo ada

UI memakai data contoh di dalam aplikasi (`lib/data/sample/`). Penyambungannya bisa mulai tanpa menunggu:

| Kapan | Disambungkan ke | Yang bisa dikerjakan |
|---|---|---|
| Sekarang | `playdown-remote` 0.12.1 dengan Playdown tiruan, lewat TCP dan token pengembangan | Terminal, chat, file, meters, persetujuan pairing |
| Paket 1 (E1-1 sampai E1-3) | Mode demo, lewat unix socket | Menjalankan engine, status, mode Engine, Settings, popup pairing, log |
| Paket 2 (E1-4) | Mode demo | Komputer lain, Session Detail, grafik, dan kelompok K6 lainnya |

**Keadaan 30 Desember 2026:** terminal, chat, file, riwayat, meter, limit, Devices, pairing, Settings, komputer lain (group), dan suara di chat sudah tersambung ke mode demo lewat unix socket (`lib/engine/`), diuji dengan `test/engine/`. Mikrofon asli dan group antara dua komputer sungguhan belum dicoba.Yang kurang di kontrak ada di `docs/COCOK-kontrak-engine.md`.

**Bila engine tidak bisa menyala,** Desktop menampilkan log lewat `playdown-engine logs --lines <n>`, bukan membaca filenya. Selama engine hidup, log diminta lewat `engine_log`.

## 6. Aturan tampilan

- **Streaming:** gambar ulang hanya bagian terakhir pesan, dan gabungkan pembaruan maksimal 10–15 kali per detik.
- **Yang tidak terlihat tidak digambar:** chat dan terminal di tab lain melepas tampilannya (`ui_detach`, `detach`) dan mengambilnya lagi saat dibuka.
- Teks dari agent ditampilkan sebagai teks atau markdown, tidak pernah sebagai HTML.
- Pilihan izin, model, mode, dan effort hanya diambil dari engine, bukan daftar tetap di UI. Mode berbahaya selalu ditandai.
- Isi yang dipotong selalu menampilkan "Show more" atau keterangan bahwa isinya dipotong.
- Preview HTML tetap terisolasi seperti sekarang.
- **Asal sesi terlihat** begitu ada lebih dari satu komputer. Bila hanya komputer ini, tidak ada tambahan apa pun di layar.
- **Mencabut perangkat dari Master berlaku untuk semua komputer.** Dialognya menyebut jumlah komputer. Mengeluarkan komputer atau keluar dari Master tidak menghentikan sesi di sana.

## 7. Data milik desktop

| Disimpan desktop | Tidak disimpan desktop |
|---|---|
| Tema, zoom, shortcut | Percakapan (JSONL Claude Code) |
| Ukuran window, panel, dan layout tab | Daftar sesi dan nama tab (engine) |
| Pengaturan mikrofon, urutan key JSON, sidebar | Pengaturan remote, perintah agent, folder akun (engine) |
| Anotasi, buffer yang belum disimpan | Riwayat CPU/RAM (engine) |
| | Daftar komputer, perannya, dan izinnya (engine) |

- Tempatnya folder Application Support milik aplikasi, terpisah dari folder versi Tauri.
- Saat pertama dibuka, tema, layout, shortcut, dan anotasi versi Tauri disalin sekali. File lamanya tidak diubah.
- **Desktop tidak menyimpan token atau kunci komputer lain.** Semuanya di engine.
- **Cache chat di disk seperti di HP dimatikan.** Untuk komputer ini, salinannya hanya menambah tempat. Untuk komputer lain alasan itu tidak berlaku, tapi versi pertama tetap tanpa cache; diputuskan lagi setelah diukur di Desktop 5.

## 8. Syarat non-fungsional

| ID | Syarat |
|---|---|
| N-03 | 1 window dengan 6 chat panjang, terminal, dan editor terbuka: total semua proses ≤ 400 MB **termasuk engine** (di luar webview preview). Target aplikasi desktop saja (nov, 30 Des 2026): di bawah 70 MB, dan CPU paling tinggi 50% dari satu core saat dipakai (100% = satu core). Terukur dengan data contoh: istirahat 70–87 MB dan 0–0,3% CPU, animasi 60–100 fps (`lib/shell/pace.dart`) ±15% CPU di layar 120 Hz (60 fps) dan ±41% di layar 180 Hz (90 fps), berhenti 10 detik setelah sentuhan terakhir; 135–245 MB saat bergerak, puncak ±260 MB. Tidak naik terus selama 24 jam, dan tidak bertambah karena chat yang tidak terlihat |
| N-11 | Ukuran Playdown.app ≤ 60 MB dengan engine dan ikon (sekarang 9 MB; aplikasi uji Flutter 37 MB). Dicek di setiap rilis. Aplikasi desktop saja, 30 Des 2026: 28,7 MB, khusus Apple silicon (`tool/build_app.sh`). Dengan engine dan ikon, 31 Des 2026: 34,6 MB |
| N-20 | Tidak ada telemetry. Desktop hanya menyambung ke `engine.sock`. Komputer lain dan akses internet lewat engine, kecuali yang dibuka user di preview |
| N-21 | Tidak ada proses yang tersisa di komputer ini setelah desktop dan engine berhenti |
| N-22 | Semua fitur bisa dipakai dengan keyboard, dan shortcut versi Tauri dipertahankan kecuali yang sengaja diganti |
| N-23 | Uji otomatis jalan dengan mode demo, tanpa `claude`, akun, atau internet |
| N-24 | Folder data dan log desktop tidak memuat token, kunci, atau kode pairing. Dicek uji otomatis |

Target 400 MB masih perkiraan. Aplikasi uji dengan satu chat memakai 143–194 MB, puncak 318 MB, tanpa editor dan terminal. Diukur lagi di tiap akhir tahap, termasuk setelah dipakai sehari penuh.

# Bagian B: RFC

Pemilik repo sudah menyetujui spek ini dan ukuran aplikasinya, 30 Des 2026 (R7).

## R1. Ringkasan

Kami menulis ulang UI Playdown untuk macOS dengan Flutter, memakai kode dari app HP. Selama engine asli dibuat, desktop dibangun di atas **mode demo** engine, yang antarmukanya sama persis. Saat engine siap, desktop pindah ke sana tanpa mengubah kode.

## R2. Masalah

- UI Tauri memegang sesi dan logika chat, jadi tidak bisa ditutup tanpa menghentikan semuanya.
- Ada dua UI untuk hal yang sama: Svelte di desktop, Flutter di HP.
- Bila desktop menunggu engine selesai, keduanya baru bisa diuji di akhir.

## R3. Usulan

| # | Keputusan | Alasan | Pilihan lain yang ditolak |
|---|---|---|---|
| 1 | Flutter di macOS, lalu Linux dan Windows | Satu basis kode UI dengan app HP (±86.000 baris Dart), dan lebih hemat di sebagian besar pengujian | Tetap Tauri; Rune |
| 2 | Menggantikan Tauri, bukan menyambungkannya ke engine | Tidak merawat dua UI desktop | Tauri disambungkan ke engine dulu |
| 3 | Dibangun dengan mode demo engine | Kedua jalur bisa jalan bersamaan. Kode sambungannya satu, jadi tiruan dan aslinya tidak bisa berbeda | Program tiruan sendiri di jalur desktop: harus dijaga supaya tetap sama dengan engine |
| 4 | Mode demo dibuat tim engine, dan contohnya disepakati di `contract/` | Desktop bisa fokus ke tampilan, dan kebutuhannya masuk kontrak sejak awal | Stub Rust milik jalur desktop (rencana semula, dibatalkan di R8.4) |
| 5 | Pesan sama dengan app 1.2.1 | `PdLink` dan `ChatSync` sudah stabil dan bisa dipakai ulang | Protokol khusus desktop |
| 6 | `playdown-mobile` sebagai dependensi lewat path | Tidak menyalin kode | Menyalin; memisah paket sejak awal, sebelum jelas isinya |
| 7 | Satu Master; komputer lain bergabung ke sana, dan desktop hanya bicara ke engine lokal | Pairing cukup sekali untuk semua komputer, satu tempat untuk mengatur dan mencabut izin, dan desktop tidak menyimpan token | Desktop menyambung langsung ke tiap komputer (usulan review kedua, A2): tetap jalan bila Master mati, tapi tiap perangkat harus di-pair ke tiap komputer |
| 8 | Satu repo: `playdown`. Kerja lewat fork dan PR | Update user lama membaca rilis repo itu, dan perubahan kontrak cukup satu PR | Repo baru untuk desktop |
| 9 | Rilis desktop memakai tag `v*` dan akhiran nama file yang sama seperti versi Tauri | Updater dan `install.sh` versi lama memilih file dari akhirannya | Nama atau tag baru |

`fake_bridge.py` di repo `playdown-remote` sudah meniru Playdown untuk uji app HP. Ia tetap dipakai sebagai acuan kontrak dan sumber skenario, tapi bukan engine tiruan untuk desktop: ia butuh Python dan `playdown-remote`, dan tidak punya perintah tambahan untuk desktop.

### Hasil ukur Flutter dan Tauri

Dua aplikasi kecil di Mac ini, menampilkan chat yang sama (50 turn terakhir dari sesi terpanjang, 763 baris). Tiap mode diukur dua kali; angkanya jumlah semua proses aplikasi.

| | Tauri 2 | Flutter 3.44 |
|---|---|---|
| Window kosong | 72–75 MB | **39 MB** |
| Chat terbuka, diam | 101–103 MB | **53 MB** |
| Setelah menerima teks 10 detik, digambar ulang 30× per detik | 319 MB | **143–149 MB** |
| Setelah scroll 8 detik | **150 MB** | 191–194 MB |
| Puncak tertinggi | 507 MB | **318 MB** |
| CPU saat menerima teks | 26–30% | **21–22%** |
| CPU saat scroll | **11–12%** | 15% |
| Kecepatan gambar saat scroll | 60 fps | **120 fps** |
| Chat siap ditampilkan | 0,23–0,26 detik | **0,14–0,15 detik** |
| Ukuran | **4 MB** (binary) | 37 MB (aplikasi) |

Batas pengujian: layar Mac terkunci selama uji, jadi jeda otomatis WebKit dimatikan supaya keduanya tetap menggambar. CPU 100% berarti satu core. Editor, terminal, dan preview tidak termasuk, dan CPU milik sistem (WindowServer) tidak dihitung. Versi Flutter yang akan dipakai (3.50.4) belum diukur.

**Yang memburuk: ukuran.** Kenaikan dari 9 MB ke 40–60 MB sudah diterima, walau berlawanan dengan aturan "Keep Small". Batasnya N-11.

**Pertimbangan lain:**

| | Tauri | Flutter |
|---|---|---|
| Kode UI yang ada | ±27.000 baris Svelte/TypeScript | ±86.000 baris Dart; layar khusus desktop masih harus dibuat |
| Editor | CodeMirror, sudah jalan | `re_editor`, belum setara CodeMirror |
| Terminal | xterm.js, sudah jalan | `xterm.dart`, dipakai di app HP; paketnya tidak lagi dirawat |
| Mermaid dan preview HTML | Bawaan webview | Tetap butuh webview tambahan |
| Banyak window | Stabil | Masih *preview* di Flutter 3.44; dicek ulang di 3.50.4 |

### Pemakaian Tauri sekarang

Dua Mac berbeda, *physical footprint*:

| | Mac nov, v0.40.0 | Mac pemilik repo, v0.41.0 |
|---|---|---|
| Lama jalan | 3,5 hari | ±26 jam |
| Isi | 2 window, 6 proses `claude` | 3 chat |
| Webview | 1.859 MB dan 514 MB (puncak 2,9 GB dan 713 MB) | 620–755 MB |
| Proses grafis WebKit | 127 MB | 108–114 MB |
| Total desktop | ±2,5 GB | ±810–950 MB |

- Di Mac nov, 1.543 MB dari webview terbesar adalah *WebKit malloc* dan 276 MB grafis. Sekitar 1,3 GB masih benar-benar dipakai.
- **Chat hanya menjelaskan sebagian.** Halaman uji dengan 6 chat panjang memakai ±400 MB setelah dipakai; 3 chat di Mac pemilik repo memakai 232–236 MB.
- Petunjuk lain dari Mac pemilik repo: 418 layer gambar yang bertambah saat agent menjalankan perintah (halaman uji: 26), ±1.520 blok 512 KB, dan 12 konteks WebGL tanpa terminal yang jalan.
- Penyebab sisanya **tidak dicari lagi**, karena UI-nya diganti. Akibatnya, penghematan memory tidak dijanjikan; ia diukur.

## R4. Tahapan

Tiap tahap selesai dan diuji **dengan mode demo**.

| Tahap | Isi | Selesai bila |
|---|---|---|
| **Desktop 0: prototipe** | Enam percobaan di bawah | Tiap percobaan punya jawaban: jalan, atau memakai cadangannya |
| **Desktop 1: kerangka dan terminal** | Window, tab, split, menu, shortcut, Settings, status engine, start/stop/crash | Terminal bisa dipakai kerja (`vim`, `claude`, output deras). Skenario `crash`, `flaky`, `busy`, dan `old` ditangani |
| **Desktop 2: chat** | Chat, composer, izin, workflow, riwayat | Semua jenis baris dan izin tampil dan bisa dijawab. Chat ribuan turn bisa di-scroll |
| **Desktop 3: file dan editor** | Pohon file, editor, cari, Session Detail, grafik | Membuka, mengubah, dan menyimpan file, termasuk saat file berubah di luar |
| **Desktop 4: sisanya** | D-06, D-11, D-12, D-22 s/d D-26 | Semua fitur di 3.1–3.3 ada, atau sengaja dihapus dan dicatat |
| **Desktop 5: komputer lain** | D-30 s/d D-35. Bertahap: bergabung dan terminal setelah Engine 2, file bersama Engine 3, chat bersama Engine 4 | Sesi, terminal, chat, dan file tiga komputer dipakai bersamaan. Satu komputer mati tidak mengganggu yang lain |
| Desktop 6: Linux | Desktop Flutter di Linux | Menggantikan versi Tauri di Linux. Mulai setelah titik D; engine di Linux sudah ada sejak Engine 2L |
| Desktop 7: Windows | Desktop Flutter di Windows | Menggantikan versi Tauri di Windows, setelah Engine 9 |

Desktop 2 dan 3 tidak saling bergantung dan boleh ditukar atau dikerjakan bersamaan. Desktop 5 dimulai setelah Desktop 1, begitu pesan grup disepakati. Layarnya sudah dibuat dengan data contoh.

**App HP versi baru** ikut syarat titik D: menampilkan semua komputer di grup lewat Master, termasuk yang offline. Dikerjakan di `playdown-mobile` cabang `main`, setelah contoh pesan grup ada di `contract/`.

**Syarat mulai:** Desktop 0 bisa mulai sekarang. Desktop 1 menunggu K2, K4.5, K6, dan K7 disepakati kedua jalur; persetujuan di R7 nomor 1 sudah ada. UI dengan data contoh dikerjakan lebih dulu. Pesan grup sudah ada di spek engine revisi 5.

### Percobaan di Desktop 0

| Yang diuji | Kenapa | Bila gagal |
|---|---|---|
| Memakai kode `playdown-mobile` dari `playdown-desktop` | Plugin HP (kamera, suara) ikut terbawa dan mungkin tidak jalan di macOS. Diperiksa juga: `LinkHub`, `PdLink`, dan `ChatSync` bisa dibangun dengan Flutter 3.32.8 dari satu salinan | Pisahkan paket bersama lebih awal |
| Banyak window | Masih *preview* di Flutter 3.44 | Versi pertama satu window dengan beberapa workspace |
| Terminal: output deras, Unicode, IME, seleksi, TUI seperti `claude` dan `vim` | Paket `xterm` tidak dirawat, dan baru dipakai di HP | Fork, atau tampilan terminal native |
| Editor dengan file besar, find/replace, split | `re_editor` lebih sederhana dari CodeMirror | Kurangi fitur di versi pertama |
| Seleksi teks lintas pesan, shortcut, menu, drag file | Kebiasaan aplikasi Mac | Dikerjakan lewat kode native kecil |
| Preview Mermaid dan HTML | Butuh webview yang tetap terisolasi | Dibuka di browser |

Percobaan pertama dikerjakan duluan, karena hasilnya menentukan susunan kode. Terminal dicoba dengan satu PTY.

### Titik gabung dengan jalur engine

| Titik | Butuh dari desktop | Butuh dari engine | Yang diuji bersama |
|---|---|---|---|
| A | Desktop 1 | Engine 2 | Terminal; mode Engine; HP dan desktop melihat terminal yang sama |
| B | Desktop 3 | Engine 3 | File, grafik |
| C | Desktop 2 | Engine 4 | Chat dimulai di HP, dilanjutkan di desktop, tanpa turn yang hilang |
| D | Desktop 4 dan 5, dan app HP versi baru | Engine 5, Grup 3, dan halaman browser versi baru | Pengganti Tauri di macOS |

**Komputer lain wajib sebelum titik D.** Desktop baru tidak membawa fitur SSH, jadi tanpa grup ia tidak bisa membuka server sama sekali. Spek engine revisi 5 mengerjakannya bertahap: Grup 1 (bergabung, terminal) setelah Engine 2, Grup 2 (file, meters) setelah Engine 3, Grup 3 (chat) setelah Engine 4.

**Di titik gabung A, source Flutter pindah** dari `playdown-apps` ke `app/` di repo `playdown`. Perbedaan cabang `main` dan `ios12` disatukan dulu, riwayat commit dibawa, dan file IPA dibuang dari riwayatnya.

Jalur yang lebih cepat **tidak menunggu**. Desktop terus memakai mode demo untuk kelompok yang belum ada di engine.

**Titik D, pengganti Tauri, tercapai bila:**
- semua fitur di bab 3 ada atau sengaja dihapus;
- semua syarat di kedua SPEC terpenuhi;
- app HP dan halaman browser versi baru bisa membuka semua komputer di grup;
- sudah dipakai sehari-hari minimal dua minggu;
- penghapusan akses Wi-Fi diumumkan di catatan rilis satu versi sebelumnya. Di sana juga ditulis bahwa server tanpa Tailscale tidak bisa dibuka lagi;
- update dari versi Tauri terakhir ke desktop baru sudah dicoba lewat updater dan `install.sh`;
- versi Tauri tetap bisa diunduh selama satu rilis sebagai cadangan.

Sampai titik D, versi Tauri tetap dipakai untuk kerja sehari-hari dan hanya menerima perbaikan bug.

## R5. Pengujian

| Uji | Cara |
|---|---|
| Kontrak | Pemeriksa di `contract/` (K8) dijalankan ke mode demo, lewat unix socket |
| Layar | Uji otomatis dengan mode demo, untuk tiap skenario di 5.1 |
| Penggantian | Uji layar yang sama dijalankan dengan mode demo dan dengan engine |
| Komputer lain | Skenario grup: ID sesi yang sama tidak tertukar, satu komputer mati, Master mati, dikeluarkan, look-only |
| Terminal | Daftar tetap: `vim`, `htop`, `claude`, emoji, IME, tempel teks panjang, `yes` selama satu menit |
| Memory dan ukuran | N-03 dan N-11, di tiap akhir tahap |
| Pemakaian nyata | Dipakai sehari penuh sebelum tahap dianggap selesai |

## R6. Risiko

1. **Mode demo berbeda dari engine yang sebenarnya.** Pengamannya: programnya sama, dan uji kontraknya sama untuk keduanya. Kelompok tambahan desktop tidak punya acuan, jadi paling rawan; titik A dikerjakan secepat mungkin.
2. **Mode demo milik tim engine.** Bila ia terlambat atau tidak punya skenario sulit, desktop memakai data contoh lebih lama.
3. **Perbaikan terbagi.** Perubahan di kode bersama `playdown-mobile` bisa memengaruhi app HP. Tes app HP wajib lolos untuk setiap perubahan di sana, dan app 1.2.1 yang sudah rilis tidak berubah.
4. **Terminal dan editor belum setara** versi Tauri. Dijawab di Desktop 0, sebelum layar lain dibuat.
5. **Satu salinan kode untuk dua versi Flutter.** Cabang `ios12` sekarang berbeda dari `main`, termasuk di `link.dart` dan `chat_sync.dart` (penulisan constructor). Bila tidak bisa disatukan, app iOS 12 tertahan di kode lama.
6. **Titik D menunggu lebih banyak hal:** grup, app HP, dan halaman browser versi baru. Yang paling lambat menentukan tanggal rilisnya.
7. **Master adalah satu titik gagal dan titik paling sensitif.** Bila mati, HP dan browser terputus dari semua komputer. Siapa pun yang menguasainya bisa menjalankan perintah di semua komputer yang memberi akses penuh.

## R7. Pertanyaan terbuka

| # | Pertanyaan | Saran |
|---|---|---|
| 1 | Persetujuan pemilik repo untuk ukuran 40–60 MB, dan untuk spek ini | **Disetujui 30 Des 2026** (disampaikan nov) |
| 2 | Fitur Tauri mana yang sengaja tidak dibawa? | Fitur SSH, serta semua fitur git dan worktree (termasuk daftar PR), sudah diputuskan tidak dibawa. Sisanya setelah Desktop 0 |
| 3 | Lisensi MIT untuk source Flutter. `playdown-apps` belum punya lisensi | nov memutuskan sebelum titik gabung A |
| 4 | Cara menyatukan cabang `main` dan `ios12` | Dijawab dari hasil percobaan pertama Desktop 0 |
| 5 | Jadwal grup, pesan grup di kontrak, dan satu kode pairing untuk semua perangkat | **Dijawab** di revisi 5 (R8.5) |
| 6 | Versi app HP dan halaman browser yang bisa melihat semua komputer | **Diputuskan nov:** bersama titik D |
| 7 | Siapa yang mengerjakan halaman browser versi baru? | Ditanyakan ke tim engine |

**Sudah dijawab pemilik repo (30 Des 2026):** satu repo `playdown`; akses Wi-Fi dihapus; Linux dan Windows tetap di versi Tauri sampai desktop barunya siap; setelah `feat/slim-chat` versi Tauri hanya menerima perbaikan bug; iPad iOS 12 sudah dipakai lewat Tailscale.

## R8. Tanggapan review

### R8.1 Review pertama, 29 Desember 2026

Tanggapan lengkap ada di spek engine. Yang menyangkut desktop:

| Poin utama review | Yang diubah |
|---|---|
| Urutan tahap bertabrakan, dan tahap 3 terlalu besar | Desktop punya tahap sendiri dan tidak menunggu engine |
| Nasib Linux dan Windows tidak jelas | Tetap di versi Tauri terakhir, lalu pindah ke Flutter dari kode yang sama |
| Alasan memory belum terbukti | Tidak dijanjikan. Hasil ukur dua Mac dicantumkan, dan N-03 menjadi batas yang diukur |
| Pesan untuk HP tidak cukup untuk desktop | Batas potong lebih panjang bila diminta (`client_limits`), dan "Show more" lewat `ui_row` |
| Agent bisa menyetujui izinnya sendiri | Ditangani di engine. Desktop hanya mengirim keputusan user |

### R8.2 Review kedua, 30 Desember 2026

A dan D sudah disetujui pemilik repo. B dan C adalah usulan teknis, dan diterima.

| Poin | Yang diubah di spek ini | Bagian |
|---|---|---|
| A1 Member tetap menerima perangkat yang di-pair langsung | `node` + `id` sejak awal. **Sisanya diganti, lihat R8.3** | 2 |
| A2 Desktop langsung ke engine lain | **Diganti, lihat R8.3** | - |
| A3 Engine Linux dimajukan | Server Linux bisa bergabung ke Master setelah grup tersedia di engine | R4 |
| B1 Rekaman dari Playdown asli | Sasaran uji kontrak | K8 |
| B2 Engine tanpa Desktop | Cmd+Q tidak menghentikan engine yang bukan dijalankan desktop | 4.3, K7 |
| B3 Status "beku" ditunda | Syarat mulai Desktop 1 | R4, K1 |
| C Perbaikan kecil | Alamat browser, rujukan tanpa path lokal, satu salinan kontrak setelah `contract/` ada | Bagian C |
| D Strategi repo | Susunan `app/`, tag dan nama file rilis | 2.1, R3 |
| F4 Fitur SSH lama tidak dipindah | `ssh` dihapus. Desktop 5 wajib sebelum titik D | 3, R4 |

### R8.3 Kembali ke konsep Master, 30 Desember 2026

Keputusan nov, setelah review kedua. Poin A1 dan A2 di atas sudah disetujui pemilik repo, jadi **perubahan ini perlu disampaikan ke pemilik repo**.

| Sebelumnya (review kedua) | Sekarang |
|---|---|
| Desktop dan HP menyambung langsung ke tiap komputer; Master pilihan tambahan | Satu Master. Komputer lain bergabung, dan perangkat di-pair ke Master saja |
| Komputer yang bergabung tetap menerima perangkat langsung | Tidak lagi menerima perangkat |
| Desktop menyimpan token komputer lain di Keychain | Desktop hanya bicara ke engine lokal |

### R8.4 Menyesuaikan dengan spek engine final, 30 Desember 2026

| Hal | Di spek ini | Bagian |
|---|---|---|
| Grup di Engine 6, setelah macOS stabil | **Tidak diikuti** (keputusan nov). Grup langsung dikerjakan setelah Engine 2 dan wajib sebelum titik D. Menunggu persetujuan tim engine | 3.4, R4 |
| Engine tiruan dibuat tim engine sebagai mode demo | Stub Rust milik desktop dibatalkan | 5 |
| Perangkat lama kembali tanpa pairing ulang | Diikuti | 2.2 |
| Angka konfirmasi di dua layar | Tetap. Sudah ada di `playdown-remote` dan app HP 1.2.1 | 3.3 |
| Kode pairing | 8 karakter seperti app HP 1.2.1, bukan 6 angka. Satu kode untuk perangkat dan komputer diusulkan ke tim engine | 3.3 |
| Desktop di Member | Diputuskan nov: tidak bisa membuka Master atau Member lain, hanya melihat Master-nya di Devices | 2.2 |

### R8.5 Menyesuaikan dengan revisi 5 spek engine, 30 Desember 2026

Tim engine menjawab `CATATAN-untuk-engine.md`. Yang di R8.4 masih "menunggu" atau "diusulkan" digantikan tabel ini.

| Hal | Jawaban mereka | Di spek ini | Bagian |
|---|---|---|---|
| Grup dimajukan, bertahap | Diterima | Diikuti | R4 |
| Akses satu arah, Desktop di Member tidak membuka komputer lain | Diterima, ditegakkan di Master | Tetap | 2.2 |
| Browser di komputer Member | Boleh di-pair ke Master | **Disetujui nov.** Browser itu perangkat, seperti HP | 2.2 |
| Satu kode untuk semua | Sebagian: browser tetap 6 angka | Diikuti, dua kode di satu popup | 3.5 |
| Masa berlaku 5 menit | 10 menit, dari `expires` | Diikuti | 3.5 |
| `f` di link | Hanya di link untuk komputer | Diikuti, link terpisah | 3.5 |
| `session_fork` dengan `ix` | Memakai `k` (kunci turn). Yang ikut adalah percakapan **sebelum** pesan itu | Diikuti; layarnya memang sudah begitu | 3.1 |
| `group_decide` dengan `ok` | Memakai `approve` | Diikuti | 3.4 |
| App HP dan halaman browser versi baru | Disarankan bersama titik D | **Disetujui nov** | R4 |

# Bagian C: Kontrak pesan

> **Salinan ini tidak dipakai lagi.** Acuannya sekarang `contract/CONTRACT.md` di repo `playdown`. Yang sudah berubah dari salinan ini, terutama untuk K2 (Desktop hanya lewat unix socket; baris "Desktop di komputer lain" sudah tidak berlaku), K6 (`engine=1`, pesan grup, `session_fork`), dan K7 (`--shell`, `--scenario`, `logs`). Isinya sengaja tidak diubah di sini supaya tidak ada dua versi.
>
> Salinan dari `SPEC-playdown-engine-final.md`, 30 Des 2026. Rujukan ke "bab" dan "R" di bagian ini menunjuk ke spek engine. Setelah folder `contract/` ada, salinan ini dihapus dan diganti rujukan ke sana.

Status: **beku untuk K3 sampai K5**, bertambah untuk K6. Acuannya app HP 1.2.1 (`playdown-apps` `main`, commit `00a20c7`) dan `playdown-remote` 0.12.1, `proto` 12.

Ini satu-satunya salinan. Di Engine 1 bagian ini pindah ke `contract/CONTRACT.md` di repo `playdown`, dan file ini hanya merujuk ke sana. Spek desktop juga merujuk ke sana, tidak menyalin.

## K1. Aturan

1. **Format pesan = yang dipakai app 1.2.1 sekarang.** Tidak ada format baru, `proto` baru, atau penerjemah.
2. App 1.2.1 **dan halaman browser** yang tidak diubah harus jalan penuh dengan engine. Keduanya menerima pesan yang sama persis seperti hari ini, tanpa field atau event tambahan.
3. Desktop memakai pesan yang sama dengan HP, lewat unix socket (komputer ini) atau Tailscale (komputer lain).
4. Kebutuhan tambahan dibuat sebagai **perintah `rpc` baru** atau **event baru** (K6), dan hanya untuk client yang menyambung dengan `engine=1`. Field, op, dan event yang ada tidak diubah artinya dan tidak dihapus.
5. Client mengabaikan field dan event yang tidak dikenal. App 1.2.1 sudah begitu.
6. Kalau bagian ini berbeda dari perilaku versi yang dirilis, yang benar adalah **perilakunya**, dan bagian ini diperbaiki. Acuannya dua: `playdown-remote` 0.12.1 untuk koneksi, pairing, dan alamat HTTP; Playdown v0.41.1 untuk isi chat (`src/lib/claude-ui/remote.ts`, `sync.ts`) dan `rpc` (`src-tauri/src/rpc.rs`).

Rincian tiap field tidak disalin ke sini, supaya tidak ada dua versi. Sumbernya:

| Sumber | Isi |
|---|---|
| `BRIDGE_PROTOCOL.md` di repo `playdown`, tag `v0.41.1` | Sesi, terminal, chat (`ui_*`), chat sync v2, `rpc` |
| `README.md` di repo `playdown-remote`, tag `v0.12.1`, bagian "For apps" | `/info`, `/pair`, `/ws`, `/file`, `/files`, `/tunnel`, tambahan proto 4-12 |
| File yang sama, bagian "Supervisor protocol" | Isi pesan pairing dan perangkat |
| `docs/CHAT_SYNC.md` di repo `playdown-apps`, commit `00a20c7` | Aturan sisi client: simpan, gabung, kirim ulang |

## K2. Jalur

| Client | Jalur | Masuk dengan |
|---|---|---|
| Desktop di komputer ini, menubar, CLI | HTTP + WebSocket di unix socket `engine.sock` | User yang sama; tanpa token |
| HP, tablet | `http://` dan `ws://` lewat Tailscale, port 7423 | `?dt=<token>` |
| Desktop di komputer lain | Sama dengan HP | Sama dengan HP. Pairing lewat `/pair` dengan `platform` "macOS" atau "Linux", dan tercatat sebagai `app` |
| Browser | HTTPS Tailscale, atau `http://100.x` | Cookie perangkat, atau token link |

- Satu frame teks = satu JSON. Data terminal adalah base64 dari byte mentah.
- Di unix socket, URL-nya `ws://localhost/ws`. Nama host diabaikan.
- Path unix socket di macOS maksimal 103 byte.

**Sudah dicoba:** Dart 3.12 membuka `GET /info` dan `/ws` lewat unix socket dengan `HttpClient.connectionFactory`. 1.000 kali bolak-balik butuh 645 ms, dan frame 200 KB lolos. Hasilnya sama dengan Dart 3.14 dari Flutter 3.50.4 (322 ms). `PdLink` di app HP menerima pembuka koneksi dari luar (`SocketOpener`), jadi kodenya bisa dipakai tanpa diubah. Yang belum dicoba: server `axum` di sisi unix socket.

## K3. Alamat HTTP

| Alamat | Fungsi | Dipakai app 1.2.1 |
|---|---|---|
| `GET /info` | Nama, `proto`, versi, pairing terbuka atau tidak | Ya |
| `GET /auth?dt=` | Token masih berlaku (204) atau dicabut (401) | Ya |
| `POST /pair`, `POST /unpair` | Pairing dan melepas diri | Ya |
| `GET /ws` | Koneksi utama | Ya |
| `GET /file`, `GET /files` | Unduh file, daftar file project | Ya |
| `GET /tunnel` | Koneksi lewat jaringan komputer | Ya |
| `GET /`, `/assets/*`, `/api/session`, `/api/pair`, `/api/unpair`, `/web` | Halaman browser dan tab browser | Tidak, untuk browser |
| `/manifest.webmanifest`, `/sw.js`, `/icons/*`, `/apple-touch-icon.png`, `/apple-touch-icon-precomposed.png` | Halaman browser sebagai aplikasi di layar utama | Tidak, untuk browser |

Di unix socket hanya `/info` dan `/ws` yang wajib.

## K4. Pesan di `/ws`

### K4.1 Client ke engine

| Kelompok | `op` |
|---|---|
| Koneksi | `ping` (`every`, `quiet`), `part`, `unpair` |
| Daftar | `sessions` |
| Terminal | `attach` (`redraw`), `detach`, `input`, `resize`, `open`, `close`, `rename`, `interrupt` |
| Chat | `ui_attach` (`v`, `have`, `first`), `ui_detach`, `ui_page`, `ui_send` (`cid`, `files`), `ui_interrupt`, `ui_allow`, `ui_deny`, `ui_mode`, `ui_model`, `ui_effort`, `ui_open`, `ui_history`, `ui_pic`, `ui_steps` |
| Perintah | `rpc` (`rid`, `cmd`, `args`) |

### K4.2 Engine ke client

| Kelompok | `ev` |
|---|---|
| Koneksi | `hello`, `playdown`, `pong`, `part`, `bye`, `error` |
| Daftar | `sessions`, `workspaces` |
| Terminal | `scrollback`, `output` |
| Chat | `ui`, `ui_page`, `ui_ack`, `ui_answer`, `ui_history`, `ui_pic`, `ui_steps` |
| Perintah | `rpc_result`, `fs_change` |

Contoh singkat:

```json
← { "ev": "hello", "proto": 12, "version": "1.0.0", "view_only": false, "playdown": true, "home": "/Users/me", "addrs": [] }
← { "ev": "sessions", "sessions": [ { "id": "s1", "label": "claude", "status": "working", "kind": "claude-ui", "ws": "main" } ] }
→ { "op": "ui_attach", "id": "s1", "v": 2, "first": 10, "have": [[41, "1x9f"]] }
← { "ev": "ui", "id": "s1", "part": true, "n": 43, "win": [[42, "k2p0"]], "turns": [ { "ix": 42, "h": "k2p0", "rows": [ { "t": "text", "x": "Halo" } ] } ], "meta": { "busy": false } }
```

### K4.3 Urutan saat tersambung

1. `hello`
2. `sessions` terbaru, lalu `workspaces` terbaru
3. Output terminal dan isi chat hanya setelah `attach` atau `ui_attach`
4. Setelah koneksi putus: sambung lagi, lalu attach lagi

Client yang diam lebih dari 45 detik diputus (lebih lama bila `every` diberikan).

### K4.4 Isi chat

Bentuknya `turns` berisi `rows`, persis seperti yang sekarang dikirim Playdown (`text`, `think`, `note`, `compact`, `tool`, `tl`). Yang wajib sama: `ix`, `h`, `n`, `win` (maksimal 50 turn), `meta`, `pending`, `cmds`, dan potongan proto 10 (`part`, `cut`, `p`, `mp`).

`h` tidak pernah dihitung oleh client, hanya dibandingkan. Engine bebas cara menghitungnya, asal turn yang sama memberi `h` yang sama selama engine hidup.

### K4.5 Panjang teks

Formatnya sama untuk semua client. Semua koneksi mulai dengan **batas pendek**, yaitu batas yang berlaku sekarang. Client yang layarnya besar meminta batas panjang dengan `client_limits` (K6.1), sebelum `ui_attach` pertama.

| Isi | Batas pendek (seperti sekarang) | Batas panjang |
|---|---|---|
| Teks jawaban | 8.000 karakter | 200.000 |
| Pesan user, plan | 6.000 | 64.000 |
| Laporan subagent | 3.000 | 64.000 |
| Output perintah | 2.500 | 16.000 |
| Hasil tool lain | 1.500 | 16.000 |
| Perintah | 1.200 | 16.000 |
| Diff | 60 baris, 300 karakter per baris | 2.000 baris, 2.000 karakter per baris |

- Batas panjang adalah rancangan. Yang melebihi batas diminta dengan `ui_row` (K6.1).
- Turn yang isinya berbeda di kedua batas punya `h` yang berbeda, supaya client yang mengganti batas meminta ulang turn itu.

## K5. Perintah `rpc` yang ada

| Kelompok | `cmd` |
|---|---|
| Baca file | `list_dir`, `list_dir_tree`, `is_dir`, `stat`, `read_file`, `fs_read_stamped`, `read_image_data_url`, `search_in_files`, `fs_watch`, `fs_unwatch` |
| Tulis file | `write_file`, `fs_write_stamped`, `create_file`, `create_dir`, `rename_path`, `delete_path`, `import_file` |
| Git (hanya untuk client yang ada) | `is_git_repo`, `git_status`, `git_head_content` |
| Meters | `sys_sample`, `top_processes`, `kill_process`, `agent_meters`, `agent_usage`, `agent_providers`, `limits` |
| Lainnya | `workspace_open`, `agent_login`, `default_shell` |

App 1.2.1 memakai semuanya kecuali `agent_usage` dan `default_shell`. Keduanya tetap ada untuk browser dan desktop.

Perintah yang tidak dikenal dijawab `ok: false` dengan `not available remotely: <cmd>`. Perangkat look-only tidak bisa menulis dan hanya bisa membaca di folder yang terbuka.

## K6. Tambahan

Semua tambahan adalah `cmd` atau `ev` baru. **App 1.2.1 dan halaman browser tidak pernah menerimanya.**

**Client meminta tambahan dengan `engine=1` di alamat `/ws`:** `ws://localhost/ws?engine=1`, atau `ws://100.x.y.z:7423/ws?dt=<token>&engine=1`. Hanya koneksi itu yang mendapat `engine` di `hello` dan event K6:

```json
{ "ev": "hello", "proto": 12, "engine": { "version": "0.3.0", "api": 1, "node": "k3v9", "caps": ["terminal", "hold"] } }
```

- `caps` menyebut kelompok yang sudah ada **dan boleh dipakai koneksi ini**. Desktop **menyembunyikan** fitur yang kelompoknya tidak disebut. Dengan cara ini mode demo dan engine yang belum lengkap tetap bisa dipakai.
- `api` hanya naik bila ada perubahan yang tidak kompatibel. Desktop mendukung nomor sekarang dan satu sebelumnya.
- `node` adalah ID komputer. Desktop memakainya untuk mengenali bahwa dua alamat menuju engine yang sama.
- `playdown-remote` 0.12.1 mengabaikan `engine=1` dan menjawab `hello` tanpa `engine`. Desktop memperlakukannya sebagai engine tanpa kelompok tambahan.
- Tanpa `engine=1`, perintah K6 dijawab seperti perintah yang tidak dikenal: `not available remotely: <cmd>`.

### K6.1 Untuk semua client, termasuk look-only

| Kelompok | `cmd` | Jawaban |
|---|---|---|
| `limits` | `client_limits` `{size}`; `size`: `short`, `long` | Batas panjang teks untuk koneksi ini (K4.5) |
| `detail` | `session_detail` `{id}` | Isi Session Detail tanpa grafik |
| `usage` | `usage_history` `{id?, range}`; `range`: `1h`, `24h`, `7d` | Titik rata-rata dan puncak. Tanpa `id`: seluruh sistem. Celah tidak diisi |
| `usage` | `usage_watch` `{id?, on}` | Selama menyala, event `usage` tiap 5 detik |
| `row` | `ui_row` `{id, ix, path, from}` | Isi penuh satu baris chat, per potongan 64 KB. `path` = posisi baris di `rows`, termasuk `kids` |

`ui_row` menjawab `{ "text", "from", "total", "partial" }`. `partial: true` berarti tool-nya masih berjalan.

### K6.2 Untuk client berizin penuh

Lewat unix socket, atau perangkat berizin penuh lewat Tailscale. Perangkat look-only ditolak.

| Kelompok | `cmd` | Fungsi |
|---|---|---|
| `engine` | `engine_status` | Versi, memory, jumlah sesi, mode |
| `terminal` | `term_open` `{ws, cwd, agent}` → `{id}` | Buka terminal di folder tertentu dan tahu ID-nya |
| `terminal` | `session_move` `{id, position}`, `workspace_close` `{ws}` | Urutan tab, tutup workspace |
| `chat` | `term_claude`, `term_claude_take`, `claude_subagents`, `claude_subagent_read`, `claude_workflow_read`, `list_skills` | Terminal menjadi chat, transkrip subagent, skill untuk menu slash. Sama dengan perintah Tauri |
| `settings` | `settings_get`, `settings_set` `{key, value}` | Pengaturan sesi milik engine. Rahasia tidak pernah dikirim (bab 9) |
| `files` | `path_info` | Nama dan isi sama dengan perintah Tauri |
| `awake` | `keep_awake_get`, `keep_awake_set`, `keep_awake_agents` | Sama |
| `quota` | Perintah Tauri dengan awalan `quota_` | Memasang, menghubungkan, dan membaca kuota akun lewat **quota-axi**, sama seperti sekarang (E-41) |
| `setup`, `preview` | Perintah Tauri dengan awalan `agentcfg_`, `html_preview_` | Sama |

### K6.3 Hanya dari unix socket

Perintah yang mengubah siapa yang boleh masuk, atau hidup-matinya engine.

| Kelompok | `cmd` | Fungsi |
|---|---|---|
| `hold` | `engine_hold` | Desktop menjadi pemegang engine (K7) |
| `hold` | `engine_quit` `{force}` | Pamit. Di mode default, engine ikut berhenti. Bila ada yang bekerja dan `force` tidak diisi, dijawab `{busy: [id]}` dan tidak berhenti |
| `engine` | `engine_mode` `{keep, login}`, `engine_stop` `{force}` | Mode Engine dan start at login; berhenti |
| `settings` | `settings_set` untuk remote, HTTPS, dan Telegram | Pengaturan akses |
| `remote` | `remote_state`, `remote_pair`, `remote_decide`, `remote_access`, `remote_revoke`, `remote_rename` | Isi `args` sama dengan "Supervisor protocol" |
| `files` | `copy_into` | Menyalin file dari komputer yang sama |
| `voice`, `update` | Perintah Tauri dengan awalan `voice_`, `app_update_` | Sama |
| `group` | `group_*` | Engine 6 |

### K6.4 Event tambahan

| `ev` | Isi | Dikirim ke |
|---|---|---|
| `usage` | Sampel CPU/RAM baru | Client yang memakai `usage_watch` |
| `term_owner` | `{id, by}`: ukuran terminal sedang dipegang perangkat `by`, atau `null`. Untuk "In use on another device" | Client berizin penuh |
| `settings` | Pengaturan berubah, tanpa rahasia | Client berizin penuh |
| `remote` | `{line}`: `pairing`, `request`, `devices`, `https`, `urls` seperti "Supervisor protocol" | Unix socket saja |

Isi rinci tiap perintah ditetapkan **sebelum** kelompoknya dikerjakan, dengan menambah contoh ke `contract/` dan jawabannya di mode demo (K8). Kelompok `limits`, `hold`, `engine`, `terminal`, `settings`, dan `remote` ditetapkan paling awal.

### K6.5 Nama yang dicadangkan

`node` di pesan selain `hello` dicadangkan untuk Server Group. Bila tidak ada, artinya komputer yang disambungi. Isinya hanya dikirim ke client yang memintanya; caranya ditetapkan di Engine 6.

## K7. Menjalankan engine

Desktop hanya mengenal satu program dan satu socket. Mode demo dan engine yang sebenarnya adalah program yang sama:

| Perintah | Hasil |
|---|---|
| `playdown-engine start --hold` | **Dipakai Desktop.** Menjalankan engine dalam mode default bila belum jalan, lalu selesai setelah socket siap. Kode keluar 0. Bila tidak ada `engine_hold` dalam 60 detik, engine berhenti |
| `playdown-engine start` | Dipakai orang di terminal. Sama, tapi dalam mode Engine |
| `playdown-engine start --demo` | Menjalankan mode demo. Hanya ada di build pengembangan |
| `playdown-engine status --json` | `{running, pid, version, sock, mode}`; `mode`: `default`, `engine`, `demo` |
| `playdown-engine stop` | Berhenti bersih |
| `playdown-engine --version` | Versi |

Bila engine sudah jalan, `start` tidak mengubah modenya; itu tugas `mode on` atau `engine_mode`. Perintah lain (4.4) untuk orang, bukan untuk Desktop.

| Variabel | Arti |
|---|---|
| `PLAYDOWN_ENGINE_BIN` | Program yang dijalankan Desktop. Default: yang ada di dalam Playdown.app |
| `PLAYDOWN_ENGINE_HOME` | Folder data; socket-nya `<folder>/engine.sock` |

| Pemakai | Folder | Port |
|---|---|---|
| Mode demo | `~/.playdown-demo/` | Tidak ada |
| Engine selama berdampingan dengan versi Tauri | `~/.playdown-next/` | 7424 |
| Engine setelah menggantikan versi Tauri, dan engine di Linux tanpa layar | `~/.playdown/engine/` | 7423 |

**Mode demo** berisi project, terminal, dan chat buatan. Ia tidak menjalankan `claude`, tidak membaca file milik user, dan tidak membuka port. Jawabannya diambil dari contoh di `contract/`, jadi yang dilihat Desktop sama dengan yang diperiksa.

**Pemegang engine.** Setelah tersambung, desktop mengirim `engine_hold`:

- Desktop pamit dengan `engine_quit`: mode default berhenti, mode Engine tetap jalan.
- Koneksi pemegang putus tanpa pamit: desktop dianggap crash. Mode default menunggu 60 detik, lalu berhenti.

## K8. Uji kontrak

Folder `contract/` di repo `playdown` berisi contoh percakapan (`→` dikirim, `←` dijawab) dan satu program pemeriksa. Pemeriksanya dikembangkan dari `tests/ws_check.py` di repo `playdown-remote`. Program yang sama dijalankan ke tiga sasaran:

| Sasaran | Gunanya |
|---|---|
| `playdown-remote` 0.12.1 + `tests/fake_bridge.py` | Memastikan contohnya benar. Ini perilaku yang sudah stabil |
| Mode demo | Memastikan Desktop dibangun di atas perilaku yang benar |
| `playdown-engine` | Memastikan pindah dari mode demo ke engine tidak mengubah apa pun |

- Contoh K3 sampai K5 **direkam**, bukan ditulis dari ingatan, dari dua sumber: `playdown-remote` 0.12.1 untuk koneksi dan pairing, dan Playdown v0.41.1 untuk isi chat dan `rpc`. Rekaman memakai project buatan, karena repo ini publik.
- Contoh K3 sampai K5 **dibekukan** di `contract/frozen/`. CI menolak PR yang mengubahnya.
- Untuk koneksi tanpa `engine=1`, daftar field harus **sama persis**. Field tambahan dihitung sebagai kegagalan.
- Contoh K6 ditulis tangan, karena belum ada acuannya. Mode demo dan engine harus sama-sama lolos.
- Yang berubah tiap kali dijalankan (ID, waktu, `h`, versi) dicocokkan bentuknya, bukan nilainya.
- Pemeriksa melewati kelompok yang tidak ada di `caps`, dan mencetak apa yang dilewati.
- Di luar itu, app 1.2.1 dan halaman browser asli dicoba dengan engine di setiap titik gabung.

## K9. Mengubah kontrak

1. Hanya menambah. Tidak menghapus dan tidak mengubah arti.
2. Satu PR berisi semuanya: teks di `contract/CONTRACT.md`, contoh di `contract/`, dan jawaban di mode demo.
3. nov dan tim engine sama-sama menyetujui sebelum digabung.
4. K3 sampai K5 tidak diubah. Pengecualian hanya lewat keputusan pemilik repo, karena app HP dan halaman browser ikut terkena.
5. Desktop boleh meminta perintah baru kapan saja: buka PR yang berisi contohnya di `contract/`. Implementasinya menyusul.
