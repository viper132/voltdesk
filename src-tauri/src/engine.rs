//! Mesin latar belakang: satu thread yang memegang UPS dan menjalankan proteksi.
//! Tampilan tidak pernah menunggu thread ini, dan sebaliknya.

use crate::actions::{self, Outcome};
use crate::energy::Energy;
use crate::events::EventLog;
use crate::guard::{Action, Effect, Guard, Policy, Trigger};
use crate::lang::Lang;
use crate::msg::{Msg, Refusal, TestResult};
use crate::store::Store;
use crate::tr;
use crate::ups::{DemoState, DeviceInfo, Reading, TestCode, UpsSource};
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

    pub fn lang(&self) -> Lang {
        self.policy.lock().language
    }

    /// Mencatat ke riwayat dan memunculkan notifikasi kalau perlu. Jangan dipanggil
    /// sambil memegang kunci `policy`, karena bahasanya dibaca dari sana.
    pub fn log(&self, msg: Msg) {
        let toast = msg.toast(self.lang());
        {
            let mut events = self.events.lock();
            events.record(msg);
            let _ = self.store.save_events(&events);
        }
        self.send(Out::EventsChanged);
        if let Some((title, body)) = toast {
            self.send(Out::Toast { title, body });
        }
    }

    pub fn save_all(&self) {
        let _ = self.store.save_energy(&self.energy.lock());
        let _ = self.store.save_events(&self.events.lock());
    }
}

struct TestRun {
    since: f64,
    saw_battery: bool,
    auto: bool,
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
                let result = self.start_test(now, false).map_err(|e| e.text(self.shared.lang()));
                let _ = reply.send(result);
            }
            Cmd::Cancel(reply) => {
                let action = self.shared.policy.lock().action;
                let mut done = self.guard.cancel().is_some();
                if self.shared.executing.load(Ordering::SeqCst) {
                    self.shared.cancel_action.store(true, Ordering::SeqCst);
                    done = true;
                }
                if done {
                    self.shared.log(Msg::Cancelled { action, by_user: true });
                }
                let _ = reply.send(done);
            }
            Cmd::SetAlarm(on, reply) => {
                let lang = self.shared.lang();
                let result = self.src.set_alarm(on).map_err(|_| {
                    tr!(lang, "The UPS did not accept the alarm setting.", "UPS tidak menerima setelan bunyi alarm.")
                });
                if result.is_ok() {
                    self.shared.log(Msg::Alarm { on });
                }
                let _ = reply.send(result);
            }
            Cmd::Refresh => {}
        }
    }

    fn start_test(&mut self, now: f64, auto: bool) -> Result<(), Refusal> {
        if self.test.is_some() {
            return Err(Refusal::Running);
        }
        let r = self.last.as_ref().filter(|_| self.fails == 0).ok_or(Refusal::NoUps)?;
        if !r.ac_present || self.guard.outage_since.is_some() {
            return Err(Refusal::NoGrid);
        }
        if r.battery_pct.is_none_or(|b| b < 20.0) {
            return Err(Refusal::LowBattery);
        }
        self.src.start_test().map_err(|_| Refusal::Rejected)?;
        self.test = Some(TestRun { since: now, saw_battery: false, auto });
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
        let (auto, saw_battery) = (test.auto, test.saw_battery);
        self.test = None;
        let result = if on_battery {
            TestResult::Interrupted
        } else if !saw_battery {
            TestResult::NotRun
        } else {
            match code {
                TestCode::Passed => TestResult::Passed,
                TestCode::Warning => TestResult::Warning,
                TestCode::Failed => TestResult::Failed,
                TestCode::Aborted => TestResult::Aborted,
                _ => TestResult::NoResult,
            }
        };
        self.shared.log(Msg::Test { auto, result, secs: elapsed.round() });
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
            if let Err(reason) = self.start_test(now, true) {
                self.shared.log(Msg::TestNotStarted { reason });
            }
        }
    }

    fn track_link(&mut self, ok: bool) {
        if ok {
            self.fails = 0;
            if std::mem::take(&mut self.lost) {
                self.shared.log(Msg::LinkBack);
            }
            return;
        }
        self.fails = self.fails.saturating_add(1);
        if self.fails == LOST_AFTER {
            self.lost = true;
            self.last = None;
            self.shared.log(Msg::LinkLost);
        }
    }

    fn track_warnings(&mut self, r: &Reading) {
        if r.need_replace && !self.warned.0 {
            self.shared.log(Msg::ReplaceBattery);
        }
        if r.overload && !self.warned.1 {
            self.shared.log(Msg::Overload);
        }
        self.warned = (r.need_replace, r.overload);
    }

    fn apply(&mut self, effect: Effect, policy: &Policy) {
        match effect {
            Effect::OutageStarted => {
                let minutes = self.last.as_ref().and_then(|r| r.runtime_min).map(f64::round);
                self.shared.log(Msg::Blackout { minutes });
            }
            Effect::Restored { secs } => {
                self.shared.cancel_action.store(true, Ordering::SeqCst);
                let cause = self.last.as_ref().and_then(|r| r.last_cause);
                self.shared.log(Msg::Restored { secs: Some(secs as f64), cause });
            }
            Effect::Stable => {
                if let Some(script) = policy.post_restore_script.as_deref().filter(|_| self.shared.demo.is_none()) {
                    if let Err(msg) = actions::run_script(script) {
                        self.shared.log(msg);
                    }
                }
            }
            Effect::CountdownStarted(trigger) => {
                let limit = match trigger {
                    Trigger::Battery => u64::from(policy.min_battery_pct),
                    Trigger::Runtime => u64::from(policy.min_runtime_mins),
                    Trigger::Outage => policy.outage_timeout_secs,
                };
                self.shared.log(Msg::Countdown { trigger, limit, action: policy.action, grace: policy.shutdown_grace_secs });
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
        let action = policy.action;
        shared.log(Msg::Executing { action });
        shared.save_all();
        std::thread::spawn(move || {
            let log = |m: Msg| shared.log(m);
            let result = actions::protect(&policy, &shared.cancel_action, shared.demo.is_some(), &log);
            shared.executing.store(false, Ordering::SeqCst);
            match result {
                Ok(Outcome::Done) => {}
                Ok(Outcome::Cancelled) => shared.log(Msg::Cancelled { action, by_user: false }),
                Ok(Outcome::Simulated) => shared.log(Msg::Simulated { action }),
                Err(error) => shared.log(Msg::ActionFailed { action, error }),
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
                self.shared.energy.lock().add(w, r.line_v, policy.tariff(), now - prev);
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
        assert_eq!(r.engine.start_test(r.now, false), Ok(()));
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
        r.engine.start_test(r.now, false).unwrap();
        r.demo.lock().test_reads = 3;
        r.ticks(6);
        assert_eq!(r.kinds(), ["TEST_UNKNOWN"]);
    }

    #[test]
    fn real_outage_during_a_test_is_picked_up() {
        let mut r = Rig::new("testoutage");
        r.ticks(2);
        r.engine.start_test(r.now, false).unwrap();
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
        let last = |lang| r.shared.events.lock().localized(lang)[0].message.clone();
        assert!(last(Lang::En).contains("Cause reported by the UPS: outage"));
        assert!(last(Lang::Id).contains("Penyebab menurut UPS: listrik padam"));
    }

    #[test]
    fn test_is_refused_during_an_outage() {
        let mut r = Rig::new("refuse");
        r.demo.lock().ac = false;
        r.ticks(2);
        assert!(r.engine.start_test(r.now, false).is_err());
    }
}
