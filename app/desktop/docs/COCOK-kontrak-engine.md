# Kontrak engine dan kebutuhan desktop

31 Desember 2026, dari nov (desktop) untuk PIC engine. Dicocokkan dengan `contract/CONTRACT.md` di `feat/playdown_2.0` (commit `69f7aed`) dan dicoba di mode demo dan engine asli.

## Ringkasan

**Semua grup di `caps` sekarang ada di engine, dan semuanya sudah dipakai desktop. Terima kasih.** Yang terakhir: agent setup beserta cadangannya, update aplikasi, dan `hello.engine.build`.

Tidak ada lagi yang kami tunggu. Yang tersisa hanya 2 usulan kecil.

## Usulan kecil

| # | Hal | Usulan | Sampai ada |
|---|---|---|---|
| 1 | `search_in_files` hanya mencari teks biasa. Desktop punya pilihan regex | Pilihan `regex: true` | Desktop menulis bahwa engine belum bisa |
| 2 | `start --demo` kadang berhenti menjawab, 5 dari sekitar 30 kali tes desktop, saat `usage_history` dengan beberapa demo sekaligus. Engine-nya diam, CPU 0%, koneksi baru juga tidak dijawab. Engine tanpa `--demo` tidak pernah begitu | Dugaan: `fake_bridge.py` menunggu `drain()` sementara `bridge.rs` menunggu `write_all`, jadi tidak ada yang membaca | Tes diulang |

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
