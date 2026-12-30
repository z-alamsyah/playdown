# Kontrak engine dan kebutuhan desktop

30 Desember 2026, dari nov (desktop) untuk PIC engine. Dicocokkan dengan `contract/CONTRACT.md` di `feat/playdown_2.0` (commit `a1b955f`) dan dicoba langsung di mode demo.

## Ringkasan

**Semua yang kami minta sebelumnya sudah ada, terima kasih:** `chat_open`, `term_end`, `session_info`, `trouble`, `sessions_lost`, versi Claude Code, dan alamat demo yang bukan milik siapa pun. Desktop sudah memakai semuanya. Komputer lain (`group_*`, `nodes_watch`) dan suara (`voice_transcribe`) juga sudah tersambung.

**Yang paling kami perlukan sekarang: nomor 8 dan 9, nama komputer dan nama sesi.** Orang mengharapkan nama yang mereka ubah tampil di semua perangkat, dan itu hanya bisa dari engine. Selain itu ada 5 usulan kecil dan 1 bug (nomor 7).

## Usulan kecil

| # | Hal | Usulan | Sampai ada |
|---|---|---|---|
| 1 | `search_in_files` hanya mencari teks biasa. Desktop punya pilihan regex | Pilihan `regex: true` | Desktop menulis bahwa engine belum bisa |
| 2 | `agentcfg_apply` membuat cadangan, tapi tidak ada perintah untuk melihat daftarnya dan mengembalikannya | `agentcfg_backups` → `[{id, when, what}]` dan `agentcfg_restore {id}` | Tombol "Backups…" disembunyikan |
| 3 | whisper.cpp dan modelnya bisa dipasang, tapi tidak bisa dihapus | `voice_remove {what: cli\|model}` | Tombol hapusnya disembunyikan |
| 5 | Versi engine selalu `0.1.0`. Engine tetap jalan setelah aplikasi ditutup, jadi setelah Playdown.app diganti, Desktop tidak tahu bahwa yang jalan masih engine lama | Versi naik di setiap rilis, atau `hello.engine.build` (commit atau hash) | Engine lama dipakai sampai dihentikan |
| 6 | Swap belum ada di meter komputer | `swap` (byte terpakai) di titik `usage` untuk seluruh komputer | Desktop membacanya sendiri untuk Mac ini; komputer lain tidak menampilkannya |
| 7 | **Bug:** `agent_providers` menjawab `installed: false` bila `claude` ada di folder yang hanya dikenal shell orangnya, misalnya `~/.local/node/bin`. `claude_status` di Mac yang sama menjawab `found: true`. Sebabnya `tool::find` hanya melihat PATH milik launchd dan beberapa folder tetap. | Memakai PATH dari shell, seperti `chat/env.rs` | Desktop percaya `claude_status`; email akunnya tidak tampil |
| 8 | **Nama komputer ini** selalu diambil dari macOS (`computer_name()`). `group_rename` dengan `node` milik sendiri menjawab `no such computer`. Nama yang diberikan Master untuk Member juga hanya ada di Master | `group_rename` menerima `node` sendiri. Engine komputer itu menyimpan namanya, lalu memakainya di `group_state`, `nodes`, `hello`, pairing, dan halaman browser. Member mengirimnya ke Master, dan perubahan dari Master diteruskan ke Member. App HP perlu membaca nama itu dari `hello`, karena sekarang memakai nama saat pairing | Desktop menyimpan namanya sendiri dan menawarkannya ke engine sekali setiap tersambung. Perangkat lain masih melihat nama dari macOS |
| 9 | **Nama sesi** (`rename`) hilang setelah sesi ditutup, karena `custom` hanya tersimpan selama sesi terbuka. `ui_history` dan `ui_open` tidak mengenalnya | Simpan `custom` menurut ID percakapan Claude, pakai lagi saat percakapan itu dibuka, dan kirim di `ui_history`. Pilihan lain: tulis baris `custom-title` di file percakapan, yang sudah dibaca engine | Desktop mengingatnya dan memberikannya lagi ke engine, jadi nama sesi yang terbuka sama di semua perangkat. Riwayat di HP dan browser masih memakai judul dari Claude Code, dan rename dari HP hilang bila Desktop tertutup |

## Yang sudah cocok

| Kebutuhan desktop | Jawaban kontrak |
|---|---|
| Menyala, pegang, tutup, `busy` | `start --hold`, `engine_hold`, `engine_quit` (K7) |
| Terminal | `attach`, `input`, `resize`, `term_open`, `term_end`, `session_move`, `term_owner` |
| Chat, izin, mode, model, riwayat, fork | `chat_open`, `session_info`, `ui_*`, `session_fork`, `list_skills`. Kode chat app HP dipakai tanpa diubah |
| Sesi setelah crash, masalah disk dan izin | `sessions_lost`, `sessions_reopen`, `trouble` |
| Pindah chat dan terminal | `term_claude_take`, `chat_as_terminal` |
| Teks panjang dan subagent | `client_limits`, `ui_row`, `ui_kids` |
| File | `list_dir_tree`, `fs_read_stamped`, `fs_write_stamped`, `fs_watch`, `search_in_files`, `path_info`, `copy_into` |
| CPU, RAM, dan grafik | `usage_watch`, `usage_history`, `top_processes`, `session_detail` |
| Sisa limit | `limits`, `quota_read` |
| Pairing dan komputer lain | `remote_*`, `group_*`, `nodes_watch` |
| Akun agent dan pembaca limit | `agent_providers`, `claude_meter_connect`, `agent_folder_add`, `agent_folders_found`, `quota_*` |
| Settings, skill, voice, update, keep awake, preview HTML | `settings_*`, `agentcfg_*`, `voice_*`, `app_update_*`, `keep_awake_*`, `html_preview_file` |

## Cara Desktop menyambung

1. Menjalankan `playdown-engine start --hold` (`PLAYDOWN_ENGINE_BIN`), lalu membuka `ws://localhost/ws?engine=1` lewat `engine.sock`.
2. Membaca `hello.engine.caps`, mengirim `engine_hold`, lalu `client_limits` `long` sebelum chat pertama.
3. Satu koneksi untuk semua window. Terminal dan chat hanya di-attach saat tab-nya terlihat.
4. Pesan diambil lewat `PdLink` dari app HP. Yang diganti hanya pembuka koneksinya.
5. Komputer lain memakai soket yang sama. Desktop memisahkan barisnya menurut `node` (di ujung baris, seperti yang ditulis engine), jadi tiap komputer punya `PdLink` sendiri. Pesan besar tetap dikirim dengan `part`; `node` ada di dalam pesan yang utuh.
