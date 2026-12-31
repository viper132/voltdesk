# VoltDesk

Pemantau UPS APC dan pelindung PC saat listrik padam. Pengganti APC Universal Power Console, yang kodenya masih ada di tag [`v1.0.0`](../../tree/v1.0.0).

![VoltDesk saat listrik padam, mode simulasi](docs/listrik-padam.png)

- **Mesin:** Rust dan Tauri 2. Membaca UPS langsung lewat USB, berjalan di tray walau jendela ditutup.
- **Tampilan:** React 19, TypeScript, Tailwind 4. Semua font ada di dalam aplikasi, jadi tetap tampil benar tanpa internet.

## Memasang

Unduh installer dari halaman [Releases](../../releases/latest).

## Menjalankan dari kode

```bash
npm install
npm run tauri dev          # aplikasi penuh, membaca UPS asli
npm run dev                # tampilan saja di browser, data tiruan
npm run tauri build        # membuat installer
```

Mode simulasi untuk mencoba skenario padam. Data terpisah, PC tidak pernah dimatikan:

```bash
voltdesk.exe --demo
```

## Pengujian

```bash
npm test
cd src-tauri && cargo test
cargo test live_ups -- --ignored --nocapture   # hanya membaca UPS yang terpasang
cargo test live_alarm -- --ignored --nocapture # mematikan bunyi alarm sebentar, lalu mengembalikannya
```

## Membuat rilis

Naikkan versi di `package.json`, `src-tauri/Cargo.toml`, dan `src-tauri/tauri.conf.json`, tulis `docs/releases/vX.Y.Z.md`, lalu push tag `vX.Y.Z`. GitHub Actions menjalankan tes, membuat installer, dan menerbitkannya.

## Susunan kode mesin (`src-tauri/src`)

| File | Tugas |
| --- | --- |
| `ups.rs` | Baca UPS lewat USB HID, dan UPS tiruan |
| `guard.rs` | Aturan proteksi, tanpa efek samping supaya aman diuji |
| `engine.rs` | Satu thread latar belakang: baca, catat, tes baterai, proteksi |
| `actions.rs` | Satu-satunya tempat yang menjalankan hibernate, shutdown, dan skrip |
| `store.rs` | Simpan data dan impor sekali dari aplikasi lama |
| `lib.rs` | Jendela, tray, notifikasi, perintah untuk tampilan |

Aturan yang perlu dijaga:

- Semua `#[tauri::command]` memakai `(async)`. Perintah biasa berjalan di thread jendela dan membuat jendela macet.
- UPS yang tidak terbaca bukan berarti listrik padam.
- Nilai yang gagal dibaca menjadi kosong, tidak diganti angka tebakan.

Data ada di `%LOCALAPPDATA%\com.viper132.voltdesk\data`.
