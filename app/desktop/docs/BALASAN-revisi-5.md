# Balasan dari desktop untuk revisi 5

30 Desember 2026, dari nov (desktop) untuk PIC engine. Tanggapan atas bab 11 dan 13 di PLAN revisi 5.

## Ringkasan

**Semua jawaban di bab 13 kami terima.** Desktop sudah menyesuaikan spek dan layarnya. Tersisa satu pertanyaan dan dua koreksi kecil.

| Hal | Jawaban |
|---|---|
| Browser di komputer Member boleh di-pair ke Master | **Setuju.** Browser adalah perangkat, seperti HP: dari perangkat ke Master, bukan engine Member ke engine Master |
| App HP dan halaman browser versi baru | **Setuju, bersama titik D.** App HP kami kerjakan setelah contoh pesan grup ada di `contract/` |
| Dua kode di popup pairing, 10 menit dari `expires`, link terpisah untuk komputer | Diikuti, layarnya sudah jadi dengan data contoh |
| `session_fork` dengan `k`, `group_decide` dengan `approve`, `nodes_watch` | Diikuti |

## Pertanyaan

**Siapa yang mengerjakan halaman browser versi baru?** Sekarang ini jadi syarat titik D, tapi belum ada di PLAN. Usulan kami: tim engine, karena halamannya ikut di engine (`page.html`).

## Koreksi kecil

1. **Nama menu.** Spek 12.8 menyebut **Settings ▸ Computers ▸ Join a group**. Di Desktop letaknya **Devices ▸ Pair a device ▸ Join another computer**. "Add computer via SSH" nanti juga di halaman Devices.
2. **App iOS 12 tetap versi 1.2.1.** Ia hanya melihat sesi di Master, jadi `contract/frozen/` tetap dibutuhkan setelah titik D.

## Yang belum kami kirim

- `fix/address-leak`: perbaikannya ada, tapi uji 24 jamnya belum dijalankan. Belum di-push.
- `fix/link-zombies` dan `feat/slim-chat`: belum di-push.
