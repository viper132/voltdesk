mod actions;
mod autostart;
mod energy;
mod engine;
mod events;
mod guard;
mod store;
mod ups;

use engine::{Cmd, Engine, Live, Mode, Out, Sample, Shared};
use guard::Policy;
use parking_lot::Mutex;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_notification::NotificationExt;
use ups::{DemoState, DemoUps, HidUps, UpsSource};

const WINDOW: &str = "main";
const TRAY: &str = "main";

struct AppState {
    shared: Arc<Shared>,
    cmd: Mutex<Sender<Cmd>>,
}

impl AppState {
    fn send(&self, cmd: Cmd) -> Result<(), String> {
        self.cmd.lock().send(cmd).map_err(|_| "Mesin pemantau tidak berjalan.".to_string())
    }

    fn ask<T>(&self, make: impl FnOnce(Sender<T>) -> Cmd) -> Result<T, String> {
        let (tx, rx) = mpsc::channel();
        self.send(make(tx))?;
        rx.recv_timeout(Duration::from_secs(8)).map_err(|_| "UPS tidak menjawab.".to_string())
    }
}

#[derive(Serialize)]
struct Snapshot {
    live: Live,
    history: Vec<Sample>,
    policy: Policy,
    autostart: bool,
    demo: bool,
    version: String,
    data_dir: String,
}

// Semua perintah memakai `async` supaya berjalan di luar thread jendela. Perintah
// biasa berjalan di thread jendela dan membuatnya tidak bisa ditutup selama bekerja.

#[tauri::command(async)]
fn get_snapshot(app: AppHandle, state: State<AppState>) -> Snapshot {
    let s = &state.shared;
    let live = s.live.lock().clone();
    let history = s.history.lock().iter().copied().collect();
    let policy = s.policy.lock().clone();
    Snapshot {
        live,
        history,
        policy,
        autostart: autostart::get(),
        demo: s.demo.is_some(),
        version: app.package_info().version.to_string(),
        data_dir: s.store.dir().display().to_string(),
    }
}

#[tauri::command(async)]
fn save_policy(mut policy: Policy, state: State<AppState>) -> Result<Policy, String> {
    for script in [&mut policy.pre_shutdown_script, &mut policy.post_restore_script] {
        *script = script.take().map(|s| s.trim().trim_matches('"').to_string()).filter(|s| !s.is_empty());
        if let Some(path) = script.as_ref().filter(|p| !std::path::Path::new(p).is_file()) {
            return Err(format!("File skrip tidak ditemukan: {path}"));
        }
    }
    policy.validate()?;
    let saved = {
        let mut current = state.shared.policy.lock();
        // Dua nilai ini milik mesin, bukan formulir.
        policy.last_selftest_timestamp = current.last_selftest_timestamp;
        policy.tray_hint_shown = current.tray_hint_shown;
        state.shared.store.save_policy(&policy)?;
        *current = policy;
        current.clone()
    };
    state.send(Cmd::Refresh)?;
    Ok(saved)
}

#[tauri::command(async)]
fn cancel_countdown(state: State<AppState>) -> Result<bool, String> {
    state.ask(Cmd::Cancel)
}

#[tauri::command(async)]
fn start_selftest(state: State<AppState>) -> Result<(), String> {
    state.ask(Cmd::StartTest)?
}

#[tauri::command(async)]
fn set_alarm(enabled: bool, state: State<AppState>) -> Result<(), String> {
    state.ask(|tx| Cmd::SetAlarm(enabled, tx))?
}

#[tauri::command(async)]
fn get_events(state: State<AppState>) -> Vec<events::PowerEvent> {
    state.shared.events.lock().events.clone()
}

#[tauri::command(async)]
fn clear_events(state: State<AppState>) -> Result<(), String> {
    let mut events = state.shared.events.lock();
    events.events.clear();
    state.shared.store.save_events(&events)
}

#[tauri::command(async)]
fn export_events(app: AppHandle, state: State<AppState>) -> Result<String, String> {
    let dir = app.path().download_dir().map_err(|e| e.to_string())?;
    let path = dir.join(format!("VoltDesk riwayat {}.csv", chrono::Local::now().format("%Y-%m-%d %H.%M.%S")));
    let csv = state.shared.events.lock().csv();
    std::fs::write(&path, csv).map_err(|e| format!("Gagal menyimpan CSV: {e}"))?;
    Ok(path.display().to_string())
}

#[tauri::command(async)]
fn get_energy(state: State<AppState>) -> energy::EnergyReport {
    state.shared.energy.lock().report()
}

#[tauri::command(async)]
fn reset_voltage_range(state: State<AppState>) -> Result<(), String> {
    let mut e = state.shared.energy.lock();
    e.reset_range();
    state.shared.store.save_energy(&e)
}

#[tauri::command(async)]
fn set_autostart(enabled: bool) -> Result<bool, String> {
    autostart::set(enabled).map_err(|e| format!("Gagal mengubah autostart: {e}"))?;
    Ok(autostart::get())
}

#[tauri::command(async)]
fn quit_app(app: AppHandle) {
    app.exit(0);
}

#[tauri::command(async)]
fn demo_set(linked: bool, ac: bool, battery: Option<f64>, state: State<AppState>) -> Result<(), String> {
    let demo = state.shared.demo.as_ref().ok_or("Hanya tersedia dalam mode simulasi.")?;
    {
        let mut d = demo.lock();
        d.linked = linked;
        d.ac = ac;
        if let Some(b) = battery {
            d.battery = b.clamp(0.0, 100.0);
        }
    }
    state.send(Cmd::Refresh)
}

/// Jendela dibuat baru setiap dibuka dan benar-benar dihapus saat ditutup.
/// Pembuatannya tidak boleh dilakukan langsung di dalam event handler Windows.
fn open_window(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        if let Some(w) = app.get_webview_window(WINDOW) {
            let _ = w.show();
            let _ = w.unminimize();
            let _ = w.set_focus();
            return;
        }
        let built = WebviewWindowBuilder::new(&app, WINDOW, WebviewUrl::default())
            .title("VoltDesk")
            .inner_size(1200.0, 820.0)
            .min_inner_size(900.0, 620.0)
            .center()
            .build();
        if let Err(e) = built {
            eprintln!("Jendela gagal dibuka: {e}");
        }
    });
}

fn tray_look(live: &Live) -> (&'static [u8], String) {
    const OK: &[u8] = include_bytes!("../icons/tray-ok.png");
    const WARN: &[u8] = include_bytes!("../icons/tray-warn.png");
    const BAD: &[u8] = include_bytes!("../icons/tray-bad.png");
    let battery = live
        .reading
        .as_ref()
        .and_then(|r| r.battery_pct)
        .map(|b| format!(", baterai {b:.0}%"))
        .unwrap_or_default();
    if let Some(c) = &live.countdown {
        return (BAD, format!("PC akan {} dalam {} detik", engine::action_name(c.action), c.remaining));
    }
    match live.mode {
        Mode::Starting => (WARN, "Mencari UPS".into()),
        Mode::Lost => (BAD, "UPS tidak terbaca".into()),
        Mode::Online => (OK, format!("Listrik PLN normal{battery}")),
        Mode::Testing => (WARN, format!("Tes baterai berjalan{battery}")),
        Mode::Battery => (WARN, format!("Listrik padam{battery}")),
    }
}

/// Semua urusan tampilan (jendela, tray, notifikasi) lewat satu thread ini, jadi
/// tampilan yang macet tidak pernah menahan mesin proteksi.
fn ui_loop(app: AppHandle, status: MenuItem<tauri::Wry>, rx: Receiver<Out>) {
    let mut shown: Option<(*const u8, String)> = None;
    for msg in rx {
        match msg {
            Out::Live(live) => {
                let (icon, text) = tray_look(&live);
                let key = (icon.as_ptr(), text);
                if shown.as_ref() != Some(&key) {
                    if let Some(tray) = app.tray_by_id(TRAY) {
                        if shown.as_ref().map(|s| s.0) != Some(key.0) {
                            let _ = tray.set_icon(Image::from_bytes(icon).ok());
                        }
                        let _ = tray.set_tooltip(Some(format!("VoltDesk: {}", key.1)));
                    }
                    let _ = status.set_text(&key.1);
                    shown = Some(key);
                }
                let _ = app.emit("live", live);
            }
            Out::EventsChanged => {
                let _ = app.emit("events-changed", ());
            }
            Out::PolicyChanged => {
                let policy = app.state::<AppState>().shared.policy.lock().clone();
                let _ = app.emit("policy-changed", policy);
            }
            Out::Toast { title, body } => {
                let _ = app.notification().builder().title(title).body(body).show();
            }
            Out::OpenWindow => open_window(&app),
        }
    }
}

fn data_dir(demo: bool) -> PathBuf {
    if demo {
        let dir = std::env::temp_dir().join("voltdesk-demo");
        let _ = std::fs::remove_dir_all(&dir);
        return dir;
    }
    // Bukan %LOCALAPPDATA%\VoltDesk: itu folder tempat installer memasang program.
    local_app_data().join("com.viper132.voltdesk").join("data")
}

fn local_app_data() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from)
}

pub fn run() {
    let has = |flag: &str| std::env::args().any(|a| a == flag);
    let (demo, minimized) = (has("--demo"), has("--minimized"));

    let store = store::Store::new(data_dir(demo)).expect("folder data tidak bisa dibuat");
    if !demo {
        store.import_legacy(&local_app_data());
    }

    let mut builder = tauri::Builder::default();
    if !demo {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| open_window(app)));
    }

    let app = builder
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            save_policy,
            cancel_countdown,
            start_selftest,
            set_alarm,
            get_events,
            clear_events,
            export_events,
            get_energy,
            reset_voltage_range,
            set_autostart,
            quit_app,
            demo_set,
        ])
        .setup(move |app| {
            let (out_tx, out_rx) = mpsc::channel();
            let (cmd_tx, cmd_rx) = mpsc::channel();
            let demo_state = demo.then(|| Arc::new(Mutex::new(DemoState::default())));
            let shared = Arc::new(Shared::new(store, demo_state.clone(), out_tx));
            app.manage(AppState { shared: shared.clone(), cmd: Mutex::new(cmd_tx) });

            let open = MenuItem::with_id(app, "open", "Buka VoltDesk", true, None::<&str>)?;
            let status = MenuItem::with_id(app, "status", "Mencari UPS", false, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Keluar dan hentikan proteksi", true, None::<&str>)?;
            TrayIconBuilder::with_id(TRAY)
                .icon(Image::from_bytes(include_bytes!("../icons/tray-warn.png"))?)
                .tooltip("VoltDesk")
                .menu(&Menu::with_items(app, &[&status, &open, &quit])?)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id.as_ref() {
                    "open" => open_window(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, e| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left, button_state: MouseButtonState::Up, ..
                    } = e
                    {
                        open_window(tray.app_handle());
                    }
                })
                .build(app)?;

            let handle = app.handle().clone();
            std::thread::spawn(move || ui_loop(handle, status, out_rx));

            std::thread::spawn(move || {
                let clock = Instant::now();
                loop {
                    let source: Box<dyn UpsSource> = match &demo_state {
                        Some(d) => Box::new(DemoUps(d.clone())),
                        None => Box::<HidUps>::default(),
                    };
                    let mut engine = Engine::new(source, shared.clone());
                    let run = std::panic::AssertUnwindSafe(|| engine.run(clock, &cmd_rx));
                    if std::panic::catch_unwind(run).is_ok() {
                        return;
                    }
                    shared.log("CRITICAL", "ENGINE", "Mesin pemantau sempat berhenti dan dijalankan ulang.");
                    std::thread::sleep(Duration::from_secs(2));
                }
            });

            if !minimized {
                open_window(app.handle());
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("VoltDesk gagal dijalankan");

    app.run(|app, event| match event {
        // `code` kosong berarti jendela terakhir ditutup, bukan perintah keluar.
        RunEvent::ExitRequested { code: None, api, .. } => {
            let shared = app.state::<AppState>().shared.clone();
            let mut policy = shared.policy.lock();
            if !policy.close_to_tray {
                return;
            }
            api.prevent_exit();
            if !policy.tray_hint_shown {
                policy.tray_hint_shown = true;
                let _ = shared.store.save_policy(&policy);
                shared.toast("VoltDesk tetap menjaga PC", "Aplikasi masih berjalan di tray, dekat jam.");
            }
        }
        RunEvent::Exit => app.state::<AppState>().shared.save_all(),
        _ => {}
    });
}
