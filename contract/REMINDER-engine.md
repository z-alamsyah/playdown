# Yang masih ditunggu desktop dari engine

31 Desember 2026, dari nov (desktop) untuk PIC engine. Dicek terhadap engine `522443f` di branch `feat/playdown_2.0`.

## Ringkasan

**Tidak ada lagi fitur yang kami tunggu. Terima kasih.** Semua grup di `caps` sudah ada di engine, sudah dipakai Playdown Desktop, dan lolos tes kami di engine asli.

## Perlu diputuskan bersama

- **Rilis 2.0:** `desktop.yml` sudah membuat rilisnya. Yang belum: secret untuk tanda tangan dan notarisasi Apple, dan kapan versi naik ke 2.0.0 di tiga file sekaligus.
- **`PHONE_APP` di `desktop.yml`:** tampilan chat yang baru butuh perubahan kecil di `playdown-apps`. Setelah itu masuk, commit yang dipatok perlu dinaikkan. Kami kabari.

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
| Engine 2.0 menggantikan yang lama dan mengambil setelannya. Desktop mengambil tema, layout, shortcut, folder terakhir, dan catatan file | `60d413f` |
| Build dan rilis untuk Mac. `Playdown --version` dijawab aplikasi | `72ce794` |
| Cek update memakai versi aplikasi, juga saat tidak bisa diganti | `7b608ab` |
| Mencari di isi file dengan regex | `522443f` |
| `start --demo` tidak lagi berhenti menjawab | `7b49278` |
