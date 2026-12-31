mod actions;
mod autostart;
mod energy;
mod engine;
mod events;
mod guard;
mod lang;
mod msg;
mod store;
mod ups;

use engine::{Cmd, Engine, Live, Mode, Out, Sample, Shared};
use guard::Policy;
use lang::Lang;
use msg::Msg;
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
        self.cmd.lock().send(cmd).map_err(|_| {
            tr!(self.shared.lang(), "The monitoring engine is not running.", "Mesin pemantau tidak berjalan.")
        })
    }

    fn ask<T>(&self, make: impl FnOnce(Sender<T>) -> Cmd) -> Result<T, String> {
        let (tx, rx) = mpsc::channel();
        self.send(make(tx))?;
        rx.recv_timeout(Duration::from_secs(8))
            .map_err(|_| tr!(self.shared.lang(), "The UPS did not answer.", "UPS tidak menjawab."))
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
    policy.language = state.shared.lang();
    let lang = policy.language;
    for script in [&mut policy.pre_shutdown_script, &mut policy.post_restore_script] {
        *script = script.take().map(|s| s.trim().trim_matches('"').to_string()).filter(|s| !s.is_empty());
        if let Some(path) = script.as_ref().filter(|p| !std::path::Path::new(p).is_file()) {
            return Err(tr!(lang, "Script not found: {path}", "File skrip tidak ditemukan: {path}"));
        }
    }
    policy.validate()?;
    let saved = {
        let mut current = state.shared.policy.lock();
        // Nilai-nilai ini milik mesin, bukan formulir.
        policy.last_selftest_timestamp = current.last_selftest_timestamp;
        policy.tray_hint_shown = current.tray_hint_shown;
        policy.language = current.language;
        policy.rates = current.rates.clone();
        policy.rates.insert(current.currency.clone(), current.kwh_rate);
        policy.rates.insert(policy.currency.clone(), policy.kwh_rate);
        state.shared.store.save_policy(&policy)?;
        *current = policy;
        current.clone()
    };
    state.send(Cmd::Refresh)?;
    Ok(saved)
}

#[tauri::command(async)]
fn set_language(language: Lang, state: State<AppState>) -> Result<Policy, String> {
    let saved = {
        let mut policy = state.shared.policy.lock();
        let next = Policy { language, ..policy.clone() };
        state.shared.store.save_policy(&next)?;
        *policy = next;
        policy.clone()
    };
    state.shared.send(Out::PolicyChanged);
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
    let lang = state.shared.lang();
    state.shared.events.lock().localized(lang)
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
    let lang = state.shared.lang();
    let now = chrono::Local::now().format("%Y-%m-%d %H.%M.%S");
    let path = dir.join(tr!(lang, "VoltDesk history {now}.csv", "VoltDesk riwayat {now}.csv"));
    let csv = state.shared.events.lock().csv(lang);
    std::fs::write(&path, csv).map_err(|e| tr!(lang, "The CSV could not be saved: {e}", "Gagal menyimpan CSV: {e}"))?;
    Ok(path.display().to_string())
}

#[tauri::command(async)]
fn get_energy(state: State<AppState>) -> energy::EnergyReport {
    let policy = state.shared.policy.lock().clone();
    let report = state.shared.energy.lock().report(policy.tariff());
    report
}

#[tauri::command(async)]
fn reset_voltage_range(state: State<AppState>) -> Result<(), String> {
    let mut e = state.shared.energy.lock();
    e.reset_range();
    state.shared.store.save_energy(&e)
}

#[tauri::command(async)]
fn set_autostart(enabled: bool, state: State<AppState>) -> Result<bool, String> {
    let lang = state.shared.lang();
    autostart::set(enabled).map_err(|e| tr!(lang, "Autostart could not be changed: {e}", "Gagal mengubah autostart: {e}"))?;
    Ok(autostart::get())
}

#[tauri::command(async)]
fn quit_app(app: AppHandle) {
    app.exit(0);
}

#[tauri::command(async)]
fn demo_set(linked: bool, ac: bool, battery: Option<f64>, state: State<AppState>) -> Result<(), String> {
    let demo = state.shared.demo.as_ref().ok_or("demo mode only")?;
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
            eprintln!("window failed to open: {e}");
        }
    });
}

fn tray_look(live: &Live, lang: Lang) -> (&'static [u8], String) {
    const OK: &[u8] = include_bytes!("../icons/tray-ok.png");
    const WARN: &[u8] = include_bytes!("../icons/tray-warn.png");
    const BAD: &[u8] = include_bytes!("../icons/tray-bad.png");
    let battery = live
        .reading
        .as_ref()
        .and_then(|r| r.battery_pct)
        .map(|b| tr!(lang, ", battery {b:.0}%", ", baterai {b:.0}%"))
        .unwrap_or_default();
    if let Some(c) = &live.countdown {
        let (what, left) = (msg::countdown_title(c.action, lang), lang.duration(c.remaining as f64));
        return (BAD, tr!(lang, "{what} in {left}", "{what} dalam {left}"));
    }
    match live.mode {
        Mode::Starting => (WARN, tr!(lang, "Looking for the UPS", "Mencari UPS")),
        Mode::Lost => (BAD, tr!(lang, "UPS not detected", "UPS tidak terbaca")),
        Mode::Online => (OK, tr!(lang, "Grid power is normal{battery}", "Listrik PLN normal{battery}")),
        Mode::Testing => (WARN, tr!(lang, "Battery test running{battery}", "Tes baterai berjalan{battery}")),
        Mode::Battery => (WARN, tr!(lang, "Power outage{battery}", "Listrik padam{battery}")),
    }
}

fn tray_labels(lang: Lang) -> (String, String) {
    (
        tr!(lang, "Open VoltDesk", "Buka VoltDesk"),
        tr!(lang, "Quit and stop protection", "Keluar dan hentikan proteksi"),
    )
}

struct TrayMenu {
    status: MenuItem<tauri::Wry>,
    open: MenuItem<tauri::Wry>,
    quit: MenuItem<tauri::Wry>,
}

/// Semua urusan tampilan (jendela, tray, notifikasi) lewat satu thread ini, jadi
/// tampilan yang macet tidak pernah menahan mesin proteksi.
fn ui_loop(app: AppHandle, menu: TrayMenu, rx: Receiver<Out>) {
    let mut shown: Option<(*const u8, String)> = None;
    for msg in rx {
        match msg {
            Out::Live(live) => {
                let (icon, text) = tray_look(&live, app.state::<AppState>().shared.lang());
                let key = (icon.as_ptr(), text);
                if shown.as_ref() != Some(&key) {
                    if let Some(tray) = app.tray_by_id(TRAY) {
                        if shown.as_ref().map(|s| s.0) != Some(key.0) {
                            let _ = tray.set_icon(Image::from_bytes(icon).ok());
                        }
                        let _ = tray.set_tooltip(Some(format!("VoltDesk: {}", key.1)));
                    }
                    let _ = menu.status.set_text(&key.1);
                    shown = Some(key);
                }
                let _ = app.emit("live", live);
            }
            Out::EventsChanged => {
                let _ = app.emit("events-changed", ());
            }
            Out::PolicyChanged => {
                let policy = app.state::<AppState>().shared.policy.lock().clone();
                let (open, quit) = tray_labels(policy.language);
                let _ = menu.open.set_text(open);
                let _ = menu.quit.set_text(quit);
                let _ = app.emit("policy-changed", policy);
                // Isi riwayat ditulis ulang dalam bahasa yang baru.
                let _ = app.emit("events-changed", ());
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

    let store = store::Store::new(data_dir(demo)).expect("the data folder could not be created");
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
            set_language,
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

            let lang = shared.lang();
            let (open_text, quit_text) = tray_labels(lang);
            let searching = tr!(lang, "Looking for the UPS", "Mencari UPS");
            let open = MenuItem::with_id(app, "open", open_text, true, None::<&str>)?;
            let status = MenuItem::with_id(app, "status", searching, false, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", quit_text, true, None::<&str>)?;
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
            std::thread::spawn(move || ui_loop(handle, TrayMenu { status, open, quit }, out_rx));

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
                    shared.log(Msg::EngineRestarted);
                    std::thread::sleep(Duration::from_secs(2));
                }
            });

            if !minimized {
                open_window(app.handle());
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("VoltDesk failed to start");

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
                let lang = policy.language;
                shared.send(Out::Toast {
                    title: tr!(lang, "VoltDesk is still protecting your PC", "VoltDesk tetap menjaga PC"),
                    body: tr!(lang, "It keeps running in the tray, next to the clock.", "Aplikasi masih berjalan di tray, dekat jam."),
                });
            }
        }
        RunEvent::Exit => app.state::<AppState>().shared.save_all(),
        _ => {}
    });
}
