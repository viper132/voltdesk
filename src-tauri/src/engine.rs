//! Mesin latar belakang: satu thread yang memegang UPS dan menjalankan proteksi.
//! Tampilan tidak pernah menunggu thread ini, dan sebaliknya.

use crate::actions::{self, Outcome};
use crate::energy::Energy;
use crate::events::EventLog;
use crate::guard::{Action, Effect, Guard, Policy, Trigger};
use crate::store::Store;
use crate::ups::{cause_text, DemoState, DeviceInfo, Reading, TestCode, UpsSource};
use parking_lot::Mutex;
use serde::Serialize;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_secs(2);
const POLL_TESTING: Duration = Duration::from_millis(500);
/// Gagal baca berturut-turut sebelum UPS dinyatakan putus.
const LOST_AFTER: u32 = 3;
const TEST_LIMIT_SECS: f64 = 30.0;
/// Satu jam riwayat grafik.
const HISTORY: usize = 1800;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Starting,
    Online,
    Battery,
    Testing,
    Lost,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CountdownView {
    pub remaining: u64,
    pub total: u64,
    pub trigger: Trigger,
    pub action: Action,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Live {
    pub at: i64,
    pub mode: Mode,
    pub reading: Option<Reading>,
    pub device: Option<DeviceInfo>,
    pub outage_secs: Option<u64>,
    pub countdown: Option<CountdownView>,
    pub muted: Vec<Trigger>,
    pub executing: bool,
    pub test_secs: Option<f64>,
}

impl Live {
    fn starting() -> Self {
        Self {
            at: 0,
            mode: Mode::Starting,
            reading: None,
            device: None,
            outage_secs: None,
            countdown: None,
            muted: Vec::new(),
            executing: false,
            test_secs: None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Sample {
    pub t: i64,
    pub w: Option<f64>,
    pub v: Option<f64>,
    pub ac: bool,
}

pub enum Cmd {
    StartTest(Sender<Result<(), String>>),
    Cancel(Sender<bool>),
    SetAlarm(bool, Sender<Result<(), String>>),
    Refresh,
}

pub enum Out {
    Live(Box<Live>),
    EventsChanged,
    PolicyChanged,
    Toast { title: String, body: String },
    OpenWindow,
}

pub struct Shared {
    pub policy: Mutex<Policy>,
    pub energy: Mutex<Energy>,
    pub events: Mutex<EventLog>,
    pub live: Mutex<Live>,
    pub history: Mutex<VecDeque<Sample>>,
    pub store: Store,
    pub demo: Option<Arc<Mutex<DemoState>>>,
    cancel_action: AtomicBool,
    executing: AtomicBool,
    out: Mutex<Sender<Out>>,
}

impl Shared {
    pub fn new(store: Store, demo: Option<Arc<Mutex<DemoState>>>, out: Sender<Out>) -> Self {
        let (policy, energy, events) = store.load();
        Self {
            policy: Mutex::new(policy),
            energy: Mutex::new(energy),
            events: Mutex::new(events),
            live: Mutex::new(Live::starting()),
            history: Mutex::new(VecDeque::with_capacity(HISTORY)),
            store,
            demo,
            cancel_action: AtomicBool::new(false),
            executing: AtomicBool::new(false),
            out: Mutex::new(out),
        }
    }

    pub fn send(&self, msg: Out) {
        let _ = self.out.lock().send(msg);
    }

    pub fn toast(&self, title: &str, body: impl Into<String>) {
        self.send(Out::Toast { title: title.into(), body: body.into() });
    }

    pub fn log(&self, severity: &str, kind: &str, message: impl Into<String>) {
        {
            let mut events = self.events.lock();
            events.record(severity, kind, message.into());
            let _ = self.store.save_events(&events);
        }
        self.send(Out::EventsChanged);
    }

    pub fn save_all(&self) {
        let _ = self.store.save_energy(&self.energy.lock());
        let _ = self.store.save_events(&self.events.lock());
    }
}

struct TestRun {
    since: f64,
    saw_battery: bool,
    label: &'static str,
}

pub struct Engine {
    src: Box<dyn UpsSource>,
    shared: Arc<Shared>,
    guard: Guard,
    test: Option<TestRun>,
    last: Option<Reading>,
    fails: u32,
    lost: bool,
    last_tick: Option<f64>,
    last_sample: f64,
    last_save: f64,
    warned: (bool, bool),
}

pub fn action_name(a: Action) -> &'static str {
    match a {
        Action::Hibernate => "hibernate",
        Action::Shutdown => "shutdown",
    }
}

fn duration(secs: u64) -> String {
    match secs {
        0..=59 => format!("{secs} detik"),
        60..=3599 => format!("{} menit {} detik", secs / 60, secs % 60),
        _ => format!("{} jam {} menit", secs / 3600, secs % 3600 / 60),
    }
}

impl Engine {
    pub fn new(src: Box<dyn UpsSource>, shared: Arc<Shared>) -> Self {
        Self {
            src,
            shared,
            guard: Guard::default(),
            test: None,
            last: None,
            fails: 0,
            lost: false,
            last_tick: None,
            last_sample: f64::MIN,
            last_save: 0.0,
            warned: (false, false),
        }
    }

    pub fn run(&mut self, clock: Instant, rx: &Receiver<Cmd>) {
        loop {
            self.tick(clock.elapsed().as_secs_f64());
            match rx.recv_timeout(if self.test.is_some() { POLL_TESTING } else { POLL }) {
                Ok(cmd) => self.handle(clock.elapsed().as_secs_f64(), cmd),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn handle(&mut self, now: f64, cmd: Cmd) {
        match cmd {
            Cmd::StartTest(reply) => {
                let _ = reply.send(self.start_test(now, "Tes manual"));
            }
            Cmd::Cancel(reply) => {
                let action = action_name(self.shared.policy.lock().action);
                let mut done = self.guard.cancel().is_some();
                if self.shared.executing.load(Ordering::SeqCst) {
                    self.shared.cancel_action.store(true, Ordering::SeqCst);
                    done = true;
                }
                if done {
                    self.shared.log("INFO", "ABORT", format!("Rencana {action} dibatalkan pengguna."));
                }
                let _ = reply.send(done);
            }
            Cmd::SetAlarm(on, reply) => {
                let result = self.src.set_alarm(on).map_err(|e| format!("Bunyi alarm gagal diubah: {e}."));
                if result.is_ok() {
                    let state = if on { "dinyalakan" } else { "dimatikan" };
                    self.shared.log("INFO", "ALARM", format!("Bunyi alarm UPS {state}."));
                }
                let _ = reply.send(result);
            }
            Cmd::Refresh => {}
        }
    }

    fn start_test(&mut self, now: f64, label: &'static str) -> Result<(), String> {
        if self.test.is_some() {
            return Err("Tes masih berjalan.".into());
        }
        let r = self.last.as_ref().filter(|_| self.fails == 0).ok_or("UPS tidak terbaca.")?;
        if !r.ac_present || self.guard.outage_since.is_some() {
            return Err("Tes hanya bisa dijalankan saat listrik PLN menyala.".into());
        }
        if r.battery_pct.is_none_or(|b| b < 20.0) {
            return Err("Baterai harus terisi minimal 20% untuk dites.".into());
        }
        self.src.start_test().map_err(|e| format!("UPS menolak perintah tes: {e}"))?;
        self.test = Some(TestRun { since: now, saw_battery: false, label });
        let mut policy = self.shared.policy.lock();
        policy.last_selftest_timestamp = chrono::Utc::now().timestamp() as u64;
        let _ = self.shared.store.save_policy(&policy);
        drop(policy);
        self.shared.send(Out::PolicyChanged);
        Ok(())
    }

    /// Mengembalikan true selama tes masih berjalan (proteksi ditahan).
    fn step_test(&mut self, now: f64, reading: Option<&Reading>) -> bool {
        let Some(test) = self.test.as_mut() else { return false };
        let elapsed = now - test.since;
        let on_battery = reading.is_some_and(|r| !r.ac_present);
        test.saw_battery |= on_battery;
        let code = self.src.test_code();
        let finished = test.saw_battery && reading.is_some_and(|r| r.ac_present) && code != TestCode::InProgress;
        if !finished && elapsed < TEST_LIMIT_SECS {
            return true;
        }
        let (label, saw_battery) = (test.label, test.saw_battery);
        self.test = None;
        let secs = duration(elapsed.round() as u64);
        let (severity, kind, text) = if on_battery {
            ("WARNING", "TEST_UNKNOWN", format!("{label} terhenti karena listrik padam."))
        } else if !saw_battery {
            ("WARNING", "TEST_UNKNOWN", format!("{label} tidak dijalankan oleh UPS."))
        } else {
            match code {
                TestCode::Passed => ("INFO", "TEST_PASSED", format!("{label} selesai dalam {secs}.")),
                TestCode::Warning => ("WARNING", "TEST_WARNING", format!("{label} selesai dengan peringatan dari UPS.")),
                TestCode::Failed => ("CRITICAL", "TEST_FAILED", format!("{label}: baterai tidak kuat menahan beban.")),
                TestCode::Aborted => ("WARNING", "TEST_UNKNOWN", format!("{label} dibatalkan oleh UPS.")),
                _ => ("WARNING", "TEST_UNKNOWN", format!("{label} selesai, tapi UPS tidak memberi hasil.")),
            }
        };
        self.shared.log(severity, kind, text.clone());
        if severity != "INFO" {
            self.shared.toast("Tes baterai UPS", text);
        }
        false
    }

    fn scheduled_test(&mut self, now: f64, r: &Reading) {
        let unix = chrono::Utc::now().timestamp() as u64;
        let due = {
            let mut p = self.shared.policy.lock();
            if p.selftest_interval_days > 0 && p.last_selftest_timestamp == 0 {
                // Pemasangan baru: jadwal dihitung mulai hari ini.
                p.last_selftest_timestamp = unix;
                let _ = self.shared.store.save_policy(&p);
            }
            p.selftest_interval_days > 0
                && unix.saturating_sub(p.last_selftest_timestamp) >= u64::from(p.selftest_interval_days) * 86_400
        };
        let safe = r.ac_present
            && self.guard.outage_since.is_none()
            && r.battery_pct.is_some_and(|b| b >= 85.0)
            && r.load_pct.is_some_and(|l| l <= 75.0)
            && r.line_v.is_some_and(|v| v >= 200.0);
        if due && safe {
            if let Err(e) = self.start_test(now, "Tes otomatis") {
                self.shared.log("WARNING", "TEST_UNKNOWN", format!("Tes otomatis tidak bisa dimulai. {e}"));
            }
        }
    }

    fn track_link(&mut self, ok: bool) {
        if ok {
            self.fails = 0;
            if std::mem::take(&mut self.lost) {
                self.shared.log("INFO", "LINK_BACK", "UPS terbaca lagi lewat USB.");
            }
            return;
        }
        self.fails = self.fails.saturating_add(1);
        if self.fails == LOST_AFTER {
            self.lost = true;
            self.last = None;
            self.shared.log("WARNING", "LINK_LOST", "UPS tidak terbaca lewat USB. Proteksi menunggu UPS tersambung lagi.");
            self.shared.toast("UPS tidak terbaca", "Proteksi tidak bekerja sampai kabel USB tersambung lagi.");
        }
    }

    fn track_warnings(&mut self, r: &Reading) {
        if r.need_replace && !self.warned.0 {
            self.shared.log("CRITICAL", "REPLACE_BATTERY", "UPS meminta baterainya diganti.");
            self.shared.toast("Baterai UPS perlu diganti", "UPS melaporkan baterainya sudah lemah.");
        }
        if r.overload && !self.warned.1 {
            self.shared.log("CRITICAL", "OVERLOAD", "Beban melebihi kemampuan UPS.");
            self.shared.toast("Beban UPS berlebih", "Lepas sebagian perangkat dari UPS.");
        }
        self.warned = (r.need_replace, r.overload);
    }

    fn apply(&mut self, effect: Effect, policy: &Policy) {
        let action = action_name(policy.action);
        match effect {
            Effect::OutageStarted => {
                let left = self.last.as_ref().and_then(|r| r.runtime_min);
                let body = left.map_or("PC memakai baterai UPS.".to_string(), |m| {
                    format!("PC memakai baterai UPS, cukup sekitar {} menit.", m.round())
                });
                self.shared.log("WARNING", "BLACKOUT", body.clone());
                self.shared.toast("Listrik PLN padam", body);
            }
            Effect::Restored { secs } => {
                self.shared.cancel_action.store(true, Ordering::SeqCst);
                let body = format!("Listrik kembali setelah padam {}.", duration(secs));
                let cause = self.last.as_ref().and_then(|r| r.last_cause).and_then(cause_text);
                let note = cause.map(|c| format!(" Penyebab menurut UPS: {c}.")).unwrap_or_default();
                self.shared.log("INFO", "GRID_RESTORE", format!("{body}{note}"));
                self.shared.toast("Listrik PLN menyala lagi", body);
            }
            Effect::Stable => {
                if let Some(script) = policy.post_restore_script.as_deref().filter(|_| self.shared.demo.is_none()) {
                    if let Err(e) = actions::run_script(script) {
                        self.shared.log("WARNING", "SCRIPT", e);
                    }
                }
            }
            Effect::CountdownStarted(trigger) => {
                let reason = match trigger {
                    Trigger::Battery => format!("Baterai tinggal {}% atau kurang.", policy.min_battery_pct),
                    Trigger::Runtime => format!("Baterai cukup untuk {} menit atau kurang.", policy.min_runtime_mins),
                    Trigger::Outage => format!("Listrik sudah padam {}.", duration(policy.outage_timeout_secs)),
                };
                let body = format!("{reason} PC akan {action} dalam {} detik.", policy.shutdown_grace_secs);
                self.shared.log("CRITICAL", "COUNTDOWN", body.clone());
                self.shared.toast(&format!("PC akan {action}"), format!("{body} Simpan pekerjaan sekarang."));
                if policy.open_on_countdown {
                    self.shared.send(Out::OpenWindow);
                }
            }
            Effect::Execute(_) => self.execute(policy.clone()),
        }
    }

    fn execute(&self, policy: Policy) {
        let shared = self.shared.clone();
        shared.cancel_action.store(false, Ordering::SeqCst);
        shared.executing.store(true, Ordering::SeqCst);
        let action = action_name(policy.action);
        shared.log("CRITICAL", "PROTECTION", format!("Menjalankan {action}."));
        shared.save_all();
        std::thread::spawn(move || {
            let log = |m: String| shared.log("WARNING", "SCRIPT", m);
            let result = actions::protect(&policy, &shared.cancel_action, shared.demo.is_some(), &log);
            shared.executing.store(false, Ordering::SeqCst);
            match result {
                Ok(Outcome::Done) => {}
                Ok(Outcome::Cancelled) => shared.log("INFO", "ABORT", format!("Rencana {action} dibatalkan sebelum dijalankan.")),
                Ok(Outcome::Simulated) => shared.log("INFO", "PROTECTION", format!("Simulasi: di sini PC akan {action}.")),
                Err(e) => shared.log("CRITICAL", "PROTECTION", format!("Gagal {action}: {e}")),
            }
        });
    }

    pub fn tick(&mut self, now: f64) {
        let result = self.src.read().ok();
        self.track_link(result.is_some());
        let policy = self.shared.policy.lock().clone();

        if let Some(r) = &result {
            self.last = Some(r.clone());
            self.track_warnings(r);
            if let (Some(w), Some(prev)) = (r.load_w, self.last_tick) {
                self.shared.energy.lock().add(w, r.line_v, policy.kwh_rate_idr, now - prev);
            }
        }
        // Selisih waktu dihitung dari pembacaan terakhir yang berhasil.
        self.last_tick = result.as_ref().map(|_| now);

        if !self.step_test(now, result.as_ref()) {
            for effect in self.guard.step(now, result.as_ref(), &policy) {
                self.apply(effect, &policy);
            }
            if let Some(r) = &result {
                self.scheduled_test(now, r);
            }
        }

        if now - self.last_sample >= 1.9 {
            self.last_sample = now;
            let mut h = self.shared.history.lock();
            if h.len() == HISTORY {
                h.pop_front();
            }
            h.push_back(Sample {
                t: chrono::Utc::now().timestamp_millis(),
                w: result.as_ref().and_then(|r| r.load_w),
                v: result.as_ref().filter(|r| r.ac_present).and_then(|r| r.line_v),
                ac: result.as_ref().is_none_or(|r| r.ac_present),
            });
        }
        if now - self.last_save >= 60.0 {
            self.last_save = now;
            let _ = self.shared.store.save_energy(&self.shared.energy.lock());
        }

        let live = Live {
            at: chrono::Utc::now().timestamp_millis(),
            mode: match (&self.last, &self.test) {
                _ if self.lost => Mode::Lost,
                (None, _) => Mode::Starting,
                (_, Some(_)) => Mode::Testing,
                _ if self.guard.outage_since.is_some() => Mode::Battery,
                _ => Mode::Online,
            },
            reading: self.last.clone(),
            device: self.src.info(),
            outage_secs: self.guard.outage_since.map(|t| (now - t) as u64),
            countdown: self.guard.countdown.zip(self.guard.remaining(now, &policy)).map(|(c, remaining)| CountdownView {
                remaining,
                total: policy.shutdown_grace_secs,
                trigger: c.trigger,
                action: policy.action,
            }),
            muted: self.guard.muted.clone(),
            executing: self.shared.executing.load(Ordering::SeqCst),
            test_secs: self.test.as_ref().map(|t| now - t.since),
        };
        *self.shared.live.lock() = live.clone();
        self.shared.send(Out::Live(Box::new(live)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ups::DemoUps;
    use std::sync::mpsc;

    struct Rig {
        engine: Engine,
        demo: Arc<Mutex<DemoState>>,
        shared: Arc<Shared>,
        _rx: Receiver<Out>,
        dir: std::path::PathBuf,
        now: f64,
    }

    impl Rig {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("voltdesk-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let demo = Arc::new(Mutex::new(DemoState { drain: 0.0, ..DemoState::default() }));
            let (tx, rx) = mpsc::channel();
            let shared = Arc::new(Shared::new(Store::new(dir.clone()).unwrap(), Some(demo.clone()), tx));
            let engine = Engine::new(Box::new(DemoUps(demo.clone())), shared.clone());
            Self { engine, demo, shared, _rx: rx, dir, now: 0.0 }
        }
        fn ticks(&mut self, n: u32) {
            for _ in 0..n {
                self.now += 2.0;
                self.engine.tick(self.now);
            }
        }
        fn mode(&self) -> Mode {
            self.shared.live.lock().mode
        }
        fn kinds(&self) -> Vec<String> {
            self.shared.events.lock().events.iter().rev().map(|e| e.event_type.clone()).collect()
        }
    }

    impl Drop for Rig {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn unplugging_usb_reports_lost_and_nothing_else() {
        let mut r = Rig::new("usb");
        r.ticks(3);
        assert_eq!(r.mode(), Mode::Online);
        r.demo.lock().linked = false;
        r.ticks(500);
        assert_eq!(r.mode(), Mode::Lost);
        assert_eq!(r.kinds(), ["LINK_LOST"]);
        r.demo.lock().linked = true;
        r.ticks(1);
        assert_eq!((r.mode(), r.kinds().len()), (Mode::Online, 2));
    }

    #[test]
    fn full_outage_story() {
        let mut r = Rig::new("outage");
        r.ticks(2);
        r.demo.lock().ac = false;
        r.ticks(2);
        assert_eq!(r.mode(), Mode::Battery);
        r.demo.lock().battery = 14.0;
        r.ticks(3);
        assert!(r.shared.live.lock().countdown.is_some());

        let (tx, rx) = mpsc::channel();
        r.engine.handle(r.now, Cmd::Cancel(tx));
        assert!(rx.recv().unwrap());
        r.ticks(20);
        assert!(r.shared.live.lock().countdown.is_none(), "batal harus bertahan");

        r.demo.lock().ac = true;
        r.ticks(1);
        assert_eq!(r.mode(), Mode::Online);
        assert_eq!(r.kinds(), ["BLACKOUT", "COUNTDOWN", "ABORT", "GRID_RESTORE"]);
    }

    #[test]
    fn self_test_is_not_mistaken_for_an_outage() {
        let mut r = Rig::new("test");
        r.ticks(2);
        assert_eq!(r.engine.start_test(r.now, "Tes manual"), Ok(()));
        r.demo.lock().test_reads = 5;
        r.ticks(1);
        assert_eq!(r.mode(), Mode::Testing);
        r.ticks(8);
        assert_eq!(r.mode(), Mode::Online);
        assert_eq!(r.kinds(), ["TEST_PASSED"]);
    }

    #[test]
    fn aborted_test_is_not_reported_as_passed() {
        let mut r = Rig::new("abort");
        r.demo.lock().test_code = 4;
        r.ticks(2);
        r.engine.start_test(r.now, "Tes manual").unwrap();
        r.demo.lock().test_reads = 3;
        r.ticks(6);
        assert_eq!(r.kinds(), ["TEST_UNKNOWN"]);
    }

    #[test]
    fn real_outage_during_a_test_is_picked_up() {
        let mut r = Rig::new("testoutage");
        r.ticks(2);
        r.engine.start_test(r.now, "Tes manual").unwrap();
        r.demo.lock().ac = false;
        r.ticks(20);
        assert_eq!(r.mode(), Mode::Battery);
        assert_eq!(r.kinds(), ["TEST_UNKNOWN", "BLACKOUT"]);
    }

    #[test]
    fn alarm_can_be_switched_even_during_an_outage() {
        let mut r = Rig::new("alarm");
        r.demo.lock().ac = false;
        r.ticks(2);
        let (tx, rx) = mpsc::channel();
        r.engine.handle(r.now, Cmd::SetAlarm(false, tx));
        assert_eq!(rx.recv().unwrap(), Ok(()));
        r.ticks(1);
        assert_eq!(r.shared.live.lock().reading.as_ref().unwrap().alarm_on, Some(false));
        assert_eq!(r.mode(), Mode::Battery);
        r.demo.lock().ac = true;
        r.ticks(1);
        assert_eq!(r.kinds(), ["BLACKOUT", "ALARM", "GRID_RESTORE"]);
        assert!(r.shared.events.lock().events[0].message.contains("Penyebab menurut UPS: listrik padam"));
    }

    #[test]
    fn test_is_refused_during_an_outage() {
        let mut r = Rig::new("refuse");
        r.demo.lock().ac = false;
        r.ticks(2);
        assert!(r.engine.start_test(r.now, "Tes manual").is_err());
    }
}
