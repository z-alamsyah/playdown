# Yang masih ditunggu desktop dari engine

31 Desember 2026, dari nov (desktop) untuk PIC engine. Dicek terhadap engine `69f7aed` di branch `feat/playdown_2.0`.

## Ringkasan

**Tidak ada lagi fitur yang kami tunggu. Terima kasih.** Semua grup di `caps` sudah ada di engine, sudah dipakai Playdown Desktop, dan lolos tes kami di engine asli.

## Perlu diputuskan bersama

- **Rilis 2.0:** dari mana diunduh, dan siapa yang menandatangani aplikasinya. Engine mencari file berakhiran `_aarch64.app.tar.gz` di rilis `z-alamsyah/playdown`.
- **Playdown lama ke 2.0:** apakah Playdown 0.41 boleh memperbarui diri ke 2.0, dan siapa yang menyalin setelannya.

## Usulan kecil

Tidak ada yang menahan pekerjaan kami.

| Hal | Usulan |
|---|---|
| Mencari di isi file dengan regex | Pilihan `regex: true` di `search_in_files` |
| `app_update_check` dengan `way: page` membandingkan rilis dengan versi engine (`0.1.0`), jadi Playdown lama `0.41.1` dianggap lebih baru | Baca versi aplikasi dari `Info.plist` juga saat itu |

## Sudah selesai

| Hal | Commit |
|---|---|
| Chat di komputer Member | `8735046` |
| Nama komputer dan nama sesi, sama di semua perangkat | `454d4bb` |
| Pesan Telegram | `f9175a9` |
| Voice, termasuk menghapus whisper.cpp dan modelnya | `5ff3e0b` |
| File pendamping halaman HTML | `5ff3e0b` |
| Agent setup, termasuk melihat dan mengembalikan cadangan | `b759eff` |
| Update aplikasi, dan `build` untuk membedakan engine | `69f7aed` |
