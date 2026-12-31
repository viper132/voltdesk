# VoltDesk

An APC UPS monitor that protects your PC during power outages. It replaces APC Universal Power Console, whose code is still available at tag [`v1.0.0`](../../tree/v1.0.0).

![VoltDesk during a power outage, demo mode](docs/outage.png)

- **Engine:** Rust and Tauri 2. Reads the UPS directly over USB and keeps running in the tray after the window is closed.
- **Interface:** React 19, TypeScript, Tailwind 4. English by default, with Bahasa Indonesia in Settings. Works offline.

Tested with an APC Back-UPS BGM2200-MSX on Windows 11.

## Install

Download the installer from [Releases](../../releases/latest).

## Run from source

```bash
npm install
npm run tauri dev          # full app, reads the real UPS
npm run dev                # interface only, in a browser with sample data
npm run tauri build        # builds the installer
```

Demo mode lets you try an outage. It uses separate data and never turns the PC off:

```bash
voltdesk.exe --demo
```

## Test

```bash
npm test
cd src-tauri && cargo test
cargo test live_ups -- --ignored --nocapture   # only reads the connected UPS
cargo test live_alarm -- --ignored --nocapture # turns the alarm sound off briefly, then restores it
```

## Release

Raise the version in `package.json`, `src-tauri/Cargo.toml`, and `src-tauri/tauri.conf.json`, write `docs/releases/vX.Y.Z.md`, and push `main`. Then push the tag `vX.Y.Z` on its own. GitHub Actions runs the tests, builds the installer, and publishes it.

## Engine layout (`src-tauri/src`)

| File | Purpose |
| --- | --- |
| `ups.rs` | Reads the UPS over USB HID, and the demo UPS |
| `guard.rs` | Protection rules, free of side effects so they are safe to test |
| `engine.rs` | One background thread: reading, recording, battery tests, protection |
| `actions.rs` | The only place that runs hibernate, shutdown, and scripts |
| `msg.rs`, `lang.rs` | History and notification text in both languages |
| `store.rs` | Saves data and imports it once from the previous app |
| `lib.rs` | Window, tray, notifications, commands for the interface |

Rules to keep:

- Every `#[tauri::command]` uses `(async)`. A plain command runs on the window thread and freezes the window.
- A UPS that cannot be read does not mean the power is out.
- A value that cannot be read stays empty. It is never replaced with a guess.
- Text is always written as an English and Indonesian pair, with `tr(...)` in TypeScript and `tr!(...)` in Rust.

Data is stored in `%LOCALAPPDATA%\com.viper132.voltdesk\data`.
