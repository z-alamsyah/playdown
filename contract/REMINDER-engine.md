# Yang masih ditunggu desktop dari engine

31 Desember 2026, dari nov (desktop) untuk PIC engine. Dicek terhadap engine `d53fc91` di branch `feat/playdown_2.0`.

## Ringkasan

Chat, terminal, file, meter, limit, grup, dan keep awake sudah jalan di engine asli dari Playdown Desktop. Terima kasih.

Supaya desktop 100% memakai engine asli, kami masih menunggu **7 fitur** dan **1 kepastian**. Untuk nomor 2 sampai 4, layar desktop sudah jadi dan sudah jalan di mode demo. Kontraknya juga sudah ada, jadi tidak perlu pesan baru.

| # | Yang ditunggu | Grup di `caps` | Keadaan di desktop sekarang |
|---|---|---|---|
| 1 | Kepastian: chat di komputer Member | `chat` | Tampil, dan jalan di tes kami |
| 2 | Voice, bicara jadi teks | `voice` | Bertanda "Soon" |
| 3 | Agent setup: skills, rules, subagents | `setup` | Bertanda "Soon" |
| 4 | Update aplikasi | `update` | Bertanda "Soon" |
| 5 | Pesan Telegram | belum ada | Tombolnya tampil, tapi tidak ada pesan terkirim |
| 6 | File pendamping halaman HTML | `preview` | Preview tampil tanpa gambar dan CSS dari file lain |
| 7 | Nama komputer yang bisa diubah, dan sama di semua perangkat | `group` | Hanya berubah di desktop itu sendiri |
| 8 | Nama sesi yang tersimpan setelah sesi ditutup | `chat` | Diingat oleh desktop saja |

Urutan ini usulan kami. Kalau urutan lain lebih mudah untuk kalian, silakan.

**Cara menyalakannya:** cukup tambahkan nama grupnya di `caps` setelah fiturnya jadi. Untuk nomor 2 sampai 4, layarnya langsung muncul di desktop.

## Rincian

### 1. Chat di komputer Member

README engine menulis "the chats of a Member" belum ada. Tapi `caps` Member sudah berisi `chat`. Di tes kami dengan dua engine di satu Mac, membuka chat, menjawab izin, menutup, dan melihat riwayatnya berhasil.

**Yang kami perlukan:** jawaban apakah ini sudah boleh dipakai.
- Kalau sudah, README-nya perlu diperbarui.
- Kalau belum, mohon `chat` dan `row` tidak dikirim di `caps` Member, supaya desktop menyembunyikannya.

### 2. Voice

**Perintah:** `voice_status`, `voice_install_cli`, `voice_download_model`, `voice_download_progress`, `voice_setup_stop`, `voice_transcribe`.

Desktop merekam sendiri dan mengirim WAV 16 kHz, mono, 16 bit. Rekaman tidak pernah disimpan ke disk.

**Selesai bila:** dari Mac yang belum punya whisper.cpp, orang bisa memasangnya, mengunduh model, membatalkan di tengah jalan, lalu bicara dan mendapat teksnya di kolom chat.

### 3. Agent setup

**Perintah:** `agentcfg_scan`, `agentcfg_plan`, `agentcfg_apply`, `agentcfg_repo_fetch`, `agentcfg_repo_install`, `agentcfg_repo_cancel`.

`agentcfg_rule_diff` belum kami pakai, jadi boleh menyusul.

**Selesai bila:** orang bisa melihat skills dan rules tiap agent, menyalakan atau mematikannya, mengubah rule, dan memasang skill dari repository. Kalau file berubah setelah rencana dibuat, jawabannya `changed-on-disk`.

### 4. Update aplikasi

**Perintah:** `app_update_check`, `app_update_install`, `app_update_restart`.

Hal yang berbeda dari Playdown lama:
- Engine sekarang ada **di dalam** aplikasi, di `Playdown.app/Contents/MacOS/playdown-engine`. Jadi yang diganti adalah seluruh `Playdown.app`, dan engine yang sedang jalan ikut diganti.
- Engine tetap jalan setelah aplikasi ditutup, jadi versinya perlu bisa dibedakan. Sekarang selalu `0.1.0`. Mohon versinya naik di setiap rilis, atau ada `hello.engine.build` berisi hash commit.

**Perlu diputuskan bersama:** dari mana rilis 2.0 diunduh, dan siapa yang menandatangani aplikasinya.

**Selesai bila:** Playdown versi lama menemukan versi baru, memasangnya, dan terbuka lagi dengan aplikasi dan engine yang sama-sama baru.

### 5. Pesan Telegram

Token dan chat sudah bisa disimpan lewat `settings_set`, tapi bot di `src/remote/telegram.rs` belum dijalankan. `caps` juga tidak punya nama untuk fitur ini, jadi desktop tidak bisa tahu bahwa fiturnya belum ada.

**Yang kami perlukan:**
- Bot jalan setelah token dan chat diisi, dan berhenti setelah dikosongkan.
- Nama `telegram` di `caps` setelah fiturnya jadi. Dengan itu desktop bisa menyembunyikan barisnya selama fiturnya belum ada.

**Selesai bila:** pesan sampai saat agent butuh jawaban dan saat agent selesai, juga ketika Playdown Desktop tertutup.

### 6. File pendamping halaman HTML

**Perintah:** `html_preview_file`.

Ini paling tidak mendesak. Desktop belum memanggil perintah ini. Akan kami sambungkan setelah tersedia di engine.

### 7. Nama komputer

`group_rename` dengan `node` milik sendiri sekarang menjawab `no such computer`, dan `computer_name()` selalu mengambil nama dari macOS.

**Yang kami perlukan:**
- `group_rename` menerima `node` sendiri, dan engine komputer itu menyimpan namanya.
- Nama itu dipakai di mana pun komputer ini disebut: `group_state`, `nodes`, pairing, halaman browser, dan `hello`, supaya app HP yang sudah lama tersambung juga ikut berubah.
- Nama yang diubah di Master sampai ke Member, dan sebaliknya.

**Selesai bila:** nama diubah di satu tempat, lalu terlihat sama di desktop lain, HP, tablet, dan browser.

### 8. Nama sesi

`rename` hanya berlaku selama sesi terbuka. Setelah ditutup dan dibuka lagi, judulnya kembali ke judul dari Claude Code.

**Yang kami perlukan:** nama disimpan menurut ID percakapan Claude, dipakai lagi oleh `chat_open` dan `ui_open` dengan `resume`, dan dikirim di `ui_history`. Engine sudah membaca baris `custom-title` di file percakapan, jadi menulis baris itu juga bisa menjadi cara.

**Selesai bila:** sesi diberi nama dari HP selagi desktop tertutup, ditutup, lalu dibuka lagi di browser dengan nama yang sama.

## Usulan kecil

Tidak ada yang menahan pekerjaan kami. Selama belum ada, tombolnya kami sembunyikan atau kami tulis belum bisa.

| Hal | Usulan |
|---|---|
| Mencari di isi file dengan regex | Pilihan `regex: true` di `search_in_files` |
| Mengembalikan cadangan agent setup | `agentcfg_backups` dan `agentcfg_restore {id}` |
| Menghapus whisper.cpp atau modelnya | `voice_remove {what: cli\|model}` |
| Menyalin setelan Playdown lama | Perlu diputuskan siapa yang mengerjakan |

## Setelah semuanya ada

Setiap fitur yang muncul di `caps` kami tes di engine asli, kami sesuaikan, lalu kami push ke branch yang sama. Merge ke `main` menunggu semuanya selesai.
