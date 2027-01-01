# Kontrak engine dan kebutuhan desktop

31 Desember 2026, dari nov (desktop) untuk PIC engine. Dicocokkan dengan `contract/CONTRACT.md` di `feat/playdown_2.0` (commit `522443f`) dan dicoba di mode demo dan engine asli.

## Ringkasan

**Semua grup di `caps` sekarang ada di engine, dan semuanya sudah dipakai desktop. Terima kasih.** Yang terakhir: agent setup beserta cadangannya, update aplikasi, dan `hello.engine.build`.

Tidak ada lagi yang kami tunggu. Kedua usulan kecil juga sudah selesai: pencarian regex (`522443f`, sudah dipakai desktop) dan `start --demo` yang berhenti menjawab (`7b49278`).

Usulan kecil baru (1 Jan 2027), tidak menghalangi apa-apa: catat `usage` seluruh komputer sejak engine menyala. Menurut `usage_history` sekarang tidak ada titik selama tidak ada sesi dan tidak ada yang melihat, jadi grafik satu jam terakhir berlubang saat aplikasi dibuka lagi. Desktop sendiri sudah memanggil `usage_watch` sejak window pertama ada.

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

0. Menanyakan folder engine lewat `playdown-engine status --json` (`sock`), kecuali `PLAYDOWN_ENGINE_HOME` ada. Kalau folder itu `~/.playdown/engine`, setelan tampilan Playdown lama diambil sekali.
1. Menjalankan `playdown-engine start --hold` (`PLAYDOWN_ENGINE_BIN`), lalu membuka `ws://localhost/ws?engine=1` lewat `engine.sock`.
2. Membaca `hello.engine.caps`, mengirim `engine_hold`, lalu `client_limits` `long` sebelum chat pertama.
3. Satu koneksi untuk semua window. Terminal dan chat hanya di-attach saat tab-nya terlihat.
4. Pesan diambil lewat `PdLink` dari app HP. Yang diganti hanya pembuka koneksinya.
5. Komputer lain memakai soket yang sama. Desktop memisahkan barisnya menurut `node` (di ujung baris, seperti yang ditulis engine), jadi tiap komputer punya `PdLink` sendiri. Pesan besar tetap dikirim dengan `part`; `node` ada di dalam pesan yang utuh.
