# Yang masih ditunggu desktop dari engine

31 Desember 2026, dari nov (desktop) untuk PIC engine. Dicek terhadap engine `5ff3e0b` di branch `feat/playdown_2.0`.

## Ringkasan

Enam dari delapan hal di daftar sebelumnya sudah selesai dan sudah dipakai Playdown Desktop di engine asli. Terima kasih.

Supaya desktop 100% memakai engine asli, kami tinggal menunggu **2 fitur**. Layarnya di desktop sudah jadi dan sudah jalan di mode demo. Kontraknya juga sudah ada, jadi tidak perlu pesan baru.

| # | Yang ditunggu | Grup di `caps` | Keadaan di desktop sekarang |
|---|---|---|---|
| 1 | Agent setup: skills, rules, subagents | `setup` | Bertanda "Soon" |
| 2 | Update aplikasi | `update` | Bertanda "Soon" |

**Cara menyalakannya:** cukup tambahkan nama grupnya di `caps` setelah fiturnya jadi. Layarnya langsung muncul di desktop.

## Rincian

### 1. Agent setup

**Perintah:** `agentcfg_scan`, `agentcfg_plan`, `agentcfg_apply`, `agentcfg_repo_fetch`, `agentcfg_repo_install`, `agentcfg_repo_cancel`.

`agentcfg_rule_diff` belum kami pakai, jadi boleh menyusul.

**Selesai bila:** orang bisa melihat skills dan rules tiap agent, menyalakan atau mematikannya, mengubah rule, dan memasang skill dari repository. Kalau file berubah setelah rencana dibuat, jawabannya `changed-on-disk`.

### 2. Update aplikasi

**Perintah:** `app_update_check`, `app_update_install`, `app_update_restart`.

Hal yang berbeda dari Playdown lama:
- Engine sekarang ada **di dalam** aplikasi, di `Playdown.app/Contents/MacOS/playdown-engine`. Jadi yang diganti adalah seluruh `Playdown.app`, dan engine yang sedang jalan ikut diganti.
- Engine tetap jalan setelah aplikasi ditutup, jadi versinya perlu bisa dibedakan. Sekarang selalu `0.1.0`. Mohon versinya naik di setiap rilis, atau ada `hello.engine.build` berisi hash commit.

**Perlu diputuskan bersama:** dari mana rilis 2.0 diunduh, dan siapa yang menandatangani aplikasinya.

**Selesai bila:** Playdown versi lama menemukan versi baru, memasangnya, dan terbuka lagi dengan aplikasi dan engine yang sama-sama baru.

## Sudah selesai

| Hal | Commit |
|---|---|
| Chat di komputer Member | `8735046` |
| Nama komputer dan nama sesi, sama di semua perangkat | `454d4bb` |
| Pesan Telegram | `f9175a9` |
| Voice, termasuk menghapus whisper.cpp dan modelnya | `5ff3e0b` |
| File pendamping halaman HTML | `5ff3e0b` |

## Usulan kecil

Tidak ada yang menahan pekerjaan kami. Selama belum ada, tombolnya kami sembunyikan atau kami tulis belum bisa.

| Hal | Usulan |
|---|---|
| Mencari di isi file dengan regex | Pilihan `regex: true` di `search_in_files` |
| Mengembalikan cadangan agent setup | `agentcfg_backups` dan `agentcfg_restore {id}` |
| Menyalin setelan Playdown lama | Perlu diputuskan siapa yang mengerjakan |

## Setelah semuanya ada

Setiap fitur yang muncul di `caps` kami tes di engine asli, kami sesuaikan, lalu kami push ke branch yang sama. Merge ke `main` menunggu semuanya selesai.
