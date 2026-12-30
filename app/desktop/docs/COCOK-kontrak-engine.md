# Kontrak engine dan kebutuhan desktop

30 Desember 2026, dari nov (desktop) untuk PIC engine. Dicocokkan dengan `contract/CONTRACT.md` di `feat/playdown_2.0` (commit `9f5a3cc`), SPEC dan PLAN revisi 7, dan dicoba langsung di mode demo.

## Ringkasan

**Kontraknya cukup untuk menyambungkan terminal, chat, dan file sekarang.** Pemeriksa kontrak di Mac kami: 39 lolos, 0 gagal, 15 dilewati karena demo tidak membuka port. Ada **4 hal yang kami minta ditambahkan** dan beberapa usulan kecil. Tidak ada yang menahan pekerjaan kami: terminal, chat, file, Devices, pairing, dan Settings sudah tersambung ke mode demo.

## Yang diminta

| # | Kurangnya | Akibat di Desktop | Usulan |
|---|---|---|---|
| 1 | `ui_open` tidak menjawab ID chat yang dibuat. `cid` hanya dijawab untuk fork yang gagal | Desktop harus menebak dari `sessions` berikutnya. Dua chat yang dibuka bersamaan bisa tertukar tab-nya | `chat_open` `{ws, cwd?, resume?, title?, mode?, model?, effort?}` → `{id}`, seperti `term_open` |
| 2 | Terminal yang programnya berakhir tidak punya tanda. E-04 (kode exit) ada di SPEC 3.1, tapi tidak ada di `sessions` maupun K6 | Tidak bisa menampilkan "Ended" atau "Exit code 1" | Event baru, misalnya `term_end` `{id, code}`, dan kejelasan apakah barisnya tetap ada di `sessions` |
| 3 | Masalah di engine tidak dikabarkan. SPEC 8.4 dan 10.8 menyebut disk penuh, izin folder ditolak, dan `state.db` rusak, tapi kontrak tidak punya pesannya | Layarnya sudah ada di Desktop, tapi tidak tahu kapan harus tampil | Event `trouble` `{kind, path?}`; `kind`: `disk_full`, `no_access`, `data_reset`. Yang masih berlaku dikirim ulang saat menyambung |
| 4 | Setelah engine crash, tidak ada daftar sesi yang hilang. SPEC 8.2 menjanjikan tawaran resume | Desktop hanya tahu dari daftar terakhir di memorinya sendiri. Hilang bila Desktop ikut tertutup | `sessions_lost` → `[{kind, name, ws, session_id?}]` |

## Usulan kecil

| # | Hal | Usulan |
|---|---|---|
| 5 | Daftar sesi tidak menyebut apa yang sedang dikerjakan, model, dan sisa context. Tanpa membuka chat, baris hanya berisi nama, status, dan lamanya | Event khusus `engine=1`, dikirim saat berubah: `{id, now?, model?, context_left?}` |
| 6 | Chat yang gagal tidak terlihat di daftar. `status` hanya `idle`, `working`, `blocked`, `done` | Ikut di event nomor 5: `failed: true` |
| 7 | `stat` menyebut file di atas 2 MB bukan teks, sedangkan editor Desktop mampu 10 MB | Tidak perlu diubah. Kami ikuti 2 MB, kecuali mudah dinaikkan untuk `engine=1` |
| 8 | Di mode demo, `hello.tailscale` berisi alamat Tailscale asli dan `nodes` berisi nama asli komputer, padahal README menyebut alamat demo bukan milik siapa pun | Isi dengan nilai buatan. Rekaman atau screenshot dari demo bisa masuk repo publik |
| 9 | `search_in_files` hanya mencari teks biasa. Desktop punya pilihan regex | Pilihan `regex: true`. Sampai ada, Desktop menulis bahwa engine belum bisa |
| 10 | `agent_providers` menyebut akun, login, dan paket Claude Code, tapi tidak versinya | Tambah `version` di barisnya. Sampai ada, versinya tidak ditampilkan |
| 11 | `agentcfg_apply` membuat cadangan, tapi tidak ada perintah untuk melihat daftarnya dan mengembalikannya | `agentcfg_backups` → `[{id, when, what}]` dan `agentcfg_restore {id}`. Sampai ada, tombol "Backups…" disembunyikan |
| 12 | whisper.cpp dan modelnya bisa dipasang, tapi tidak bisa dihapus | `voice_remove {what: cli\|model}`. Sampai ada, tombol hapusnya disembunyikan |
| 13 | Tidak ada perintah untuk memasang perintah `playdown` di terminal, dan menyalin setelan Playdown versi lama | Perlu diputuskan siapa yang mengerjakan. Sampai itu, barisnya disembunyikan |

## Yang sudah cocok

| Kebutuhan desktop | Jawaban kontrak |
|---|---|
| Menyala, pegang, tutup, `busy` | `start --hold`, `engine_hold`, `engine_quit` (K7) |
| Terminal | `attach`, `input`, `resize`, `term_open`, `session_move`, `term_owner` |
| Chat, izin, mode, model, riwayat, fork | `ui_*`, `session_fork`, `list_skills`. Kode chat app HP dipakai tanpa diubah |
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
