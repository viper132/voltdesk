//! Aturan proteksi sebagai mesin status murni: tidak menyentuh Windows, disk,
//! atau jam. Semua akibat dikembalikan sebagai `Effect` supaya bisa diuji aman.

use crate::ups::Reading;
use serde::{Deserialize, Serialize};

/// Setelah tindakan dijalankan tapi PC ternyata masih hidup, proteksi siap lagi.
const REARM_SECS: f64 = 180.0;
/// Pembacaan rendah berturut-turut sebelum dipercaya, supaya satu data ngawur diabaikan.
const LOW_STREAK: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Hibernate,
    Shutdown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Policy {
    pub enabled: bool,
    pub action: Action,
    pub min_battery_pct: u8,
    pub min_runtime_mins: u32,
    /// 0 berarti lama padam tidak dipakai sebagai pemicu.
    pub outage_timeout_secs: u64,
    pub shutdown_grace_secs: u64,
    pub kwh_rate_idr: f64,
    pub close_to_tray: bool,
    pub open_on_countdown: bool,
    pub pre_shutdown_script: Option<String>,
    pub pre_shutdown_timeout_secs: u64,
    pub post_restore_script: Option<String>,
    pub post_restore_delay_secs: u64,
    pub battery_install_date: Option<String>,
    /// 0 berarti tes otomatis mati.
    pub selftest_interval_days: u32,
    pub last_selftest_timestamp: u64,
    pub tray_hint_shown: bool,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            enabled: true,
            action: Action::Hibernate,
            min_battery_pct: 15,
            min_runtime_mins: 5,
            outage_timeout_secs: 600,
            shutdown_grace_secs: 60,
            kwh_rate_idr: 1444.7,
            close_to_tray: true,
            open_on_countdown: true,
            pre_shutdown_script: None,
            pre_shutdown_timeout_secs: 30,
            post_restore_script: None,
            post_restore_delay_secs: 10,
            battery_install_date: None,
            selftest_interval_days: 30,
            last_selftest_timestamp: 0,
            tray_hint_shown: false,
        }
    }
}

impl Policy {
    pub fn validate(&self) -> Result<(), String> {
        let check = |ok: bool, msg: &str| if ok { Ok(()) } else { Err(msg.to_string()) };
        check((5..=90).contains(&self.min_battery_pct), "Batas baterai harus 5 sampai 90%.")?;
        check((1..=60).contains(&self.min_runtime_mins), "Batas sisa waktu harus 1 sampai 60 menit.")?;
        check(
            self.outage_timeout_secs == 0 || (30..=10_800).contains(&self.outage_timeout_secs),
            "Batas lama padam harus 0, atau 30 detik sampai 180 menit.",
        )?;
        check((5..=300).contains(&self.shutdown_grace_secs), "Hitung mundur harus 5 sampai 300 detik.")?;
        check(
            self.kwh_rate_idr.is_finite() && (0.0..=100_000.0).contains(&self.kwh_rate_idr),
            "Tarif listrik harus 0 sampai 100.000 rupiah.",
        )?;
        check((5..=120).contains(&self.pre_shutdown_timeout_secs), "Batas waktu skrip harus 5 sampai 120 detik.")?;
        check((5..=60).contains(&self.post_restore_delay_secs), "Jeda setelah listrik kembali harus 5 sampai 60 detik.")?;
        check(self.selftest_interval_days <= 365, "Jarak tes otomatis maksimal 365 hari.")?;
        if let Some(d) = &self.battery_install_date {
            check(
                chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok(),
                "Tanggal pasang baterai tidak valid.",
            )?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Trigger {
    Battery,
    Runtime,
    Outage,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Effect {
    OutageStarted,
    Restored { secs: u64 },
    /// Listrik sudah stabil selama jeda yang diatur: skrip pemulihan boleh jalan.
    Stable,
    CountdownStarted(Trigger),
    Execute(Trigger),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Countdown {
    pub since: f64,
    pub trigger: Trigger,
}

#[derive(Debug, Default)]
pub struct Guard {
    pub outage_since: Option<f64>,
    pub countdown: Option<Countdown>,
    /// Pemicu yang dibatalkan pengguna, berlaku sampai listrik kembali.
    pub muted: Vec<Trigger>,
    executed_at: Option<f64>,
    restored_at: Option<f64>,
    low_battery: u8,
    low_runtime: u8,
}

impl Guard {
    /// `reading` kosong berarti UPS tidak terbaca. Itu BUKAN tanda listrik padam:
    /// kalau sebelumnya normal, tidak terjadi apa-apa. Kalau sedang padam, waktu
    /// padam dan hitung mundur tetap berjalan.
    pub fn step(&mut self, now: f64, reading: Option<&Reading>, policy: &Policy) -> Vec<Effect> {
        let mut out = Vec::new();

        match reading {
            Some(r) if r.ac_present => {
                if let Some(since) = self.outage_since.take() {
                    *self = Self { restored_at: Some(now), ..Self::default() };
                    out.push(Effect::Restored { secs: (now - since).max(0.0) as u64 });
                } else if self.restored_at.is_some_and(|t| now - t >= policy.post_restore_delay_secs as f64) {
                    self.restored_at = None;
                    out.push(Effect::Stable);
                }
                return out;
            }
            Some(r) => {
                if self.outage_since.is_none() {
                    self.outage_since = Some(now);
                    self.restored_at = None;
                    out.push(Effect::OutageStarted);
                }
                let streak = |n: u8, low: bool| if low { n.saturating_add(1) } else { 0 };
                self.low_battery =
                    streak(self.low_battery, r.battery_pct.is_some_and(|v| v <= f64::from(policy.min_battery_pct)));
                self.low_runtime =
                    streak(self.low_runtime, r.runtime_min.is_some_and(|v| v <= f64::from(policy.min_runtime_mins)));
            }
            None => {}
        }

        let Some(since) = self.outage_since else { return out };
        if !policy.enabled {
            self.countdown = None;
            return out;
        }
        if let Some(t) = self.executed_at {
            if now - t < REARM_SECS {
                return out;
            }
            self.executed_at = None;
            self.muted.clear();
        }
        if let Some(c) = self.countdown {
            if now - c.since >= policy.shutdown_grace_secs as f64 {
                self.countdown = None;
                self.executed_at = Some(now);
                out.push(Effect::Execute(c.trigger));
            }
            return out;
        }

        let due = [
            (Trigger::Battery, self.low_battery >= LOW_STREAK),
            (Trigger::Runtime, self.low_runtime >= LOW_STREAK),
            (
                Trigger::Outage,
                policy.outage_timeout_secs > 0 && now - since >= policy.outage_timeout_secs as f64,
            ),
        ];
        if let Some((trigger, _)) = due.into_iter().find(|(t, hit)| *hit && !self.muted.contains(t)) {
            self.countdown = Some(Countdown { since: now, trigger });
            out.push(Effect::CountdownStarted(trigger));
        }
        out
    }

    /// Membatalkan hitung mundur, berlaku sampai listrik kembali. Batal karena lama
    /// padam tetap dijaga batas baterai. Batal saat baterai rendah menghentikan semua
    /// pemicu, supaya hitung mundur kedua tidak langsung muncul dengan alasan lain.
    pub fn cancel(&mut self) -> Option<Trigger> {
        let c = self.countdown.take()?;
        self.muted = match c.trigger {
            Trigger::Outage => vec![Trigger::Outage],
            Trigger::Battery | Trigger::Runtime => vec![Trigger::Battery, Trigger::Runtime, Trigger::Outage],
        };
        Some(c.trigger)
    }

    pub fn remaining(&self, now: f64, policy: &Policy) -> Option<u64> {
        self.countdown
            .map(|c| (policy.shutdown_grace_secs as f64 - (now - c.since)).max(0.0).ceil() as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(ac: bool, battery: f64, runtime: f64) -> Reading {
        Reading {
            ac_present: ac,
            line_v: Some(if ac { 220.0 } else { 0.0 }),
            load_pct: Some(10.0),
            load_w: Some(132.0),
            battery_pct: Some(battery),
            battery_v: Some(27.0),
            runtime_min: Some(runtime),
            need_replace: false,
            overload: false,
            alarm_on: Some(true),
            last_cause: Some(0),
        }
    }

    fn feed(g: &mut Guard, from: f64, n: u32, r: Option<&Reading>, p: &Policy) -> Vec<Effect> {
        (0..n).flat_map(|i| g.step(from + f64::from(i), r, p)).collect()
    }

    #[test]
    fn unplugged_usb_never_triggers_protection() {
        let (mut g, p) = (Guard::default(), Policy::default());
        g.step(0.0, Some(&reading(true, 100.0, 45.0)), &p);
        assert!(feed(&mut g, 1.0, 5000, None, &p).is_empty());
        assert!(g.outage_since.is_none() && g.countdown.is_none());
    }

    #[test]
    fn usb_lost_during_outage_keeps_the_timer_running() {
        let (mut g, p) = (Guard::default(), Policy::default());
        g.step(0.0, Some(&reading(false, 90.0, 40.0)), &p);
        assert_eq!(g.step(601.0, None, &p), [Effect::CountdownStarted(Trigger::Outage)]);
        assert_eq!(g.step(662.0, None, &p), [Effect::Execute(Trigger::Outage)]);
    }

    #[test]
    fn single_bad_low_value_is_ignored() {
        let (mut g, p) = (Guard::default(), Policy::default());
        g.step(0.0, Some(&reading(false, 0.0, 0.0)), &p);
        g.step(1.0, Some(&reading(false, 90.0, 40.0)), &p);
        assert!(g.countdown.is_none());
    }

    #[test]
    fn low_battery_counts_down_then_executes_once() {
        let (mut g, p) = (Guard::default(), Policy::default());
        let low = reading(false, 15.0, 30.0);
        assert_eq!(
            feed(&mut g, 0.0, 3, Some(&low), &p),
            [Effect::OutageStarted, Effect::CountdownStarted(Trigger::Battery)]
        );
        assert_eq!(g.remaining(12.0, &p), Some(50));
        assert_eq!(feed(&mut g, 3.0, 100, Some(&low), &p), [Effect::Execute(Trigger::Battery)]);
    }

    #[test]
    fn rearms_when_the_pc_is_still_running() {
        let (mut g, p) = (Guard::default(), Policy::default());
        let low = reading(false, 10.0, 30.0);
        let fx = feed(&mut g, 0.0, 400, Some(&low), &p);
        assert_eq!(fx.iter().filter(|e| matches!(e, Effect::Execute(_))).count(), 2);
    }

    #[test]
    fn cancel_sticks_but_other_triggers_still_protect() {
        let (mut g, p) = (Guard::default(), Policy::default());
        let ok = reading(false, 80.0, 40.0);
        g.step(0.0, Some(&ok), &p);
        g.step(600.0, Some(&ok), &p);
        assert_eq!(g.cancel(), Some(Trigger::Outage));
        assert!(feed(&mut g, 601.0, 1000, Some(&ok), &p).is_empty());
        let fx = feed(&mut g, 1700.0, 3, Some(&reading(false, 12.0, 30.0)), &p);
        assert_eq!(fx, [Effect::CountdownStarted(Trigger::Battery)]);
    }

    #[test]
    fn cancel_on_low_battery_silences_every_trigger_until_power_returns() {
        let (mut g, p) = (Guard::default(), Policy::default());
        let low = reading(false, 12.0, 3.0);
        feed(&mut g, 0.0, 3, Some(&low), &p);
        assert_eq!(g.cancel(), Some(Trigger::Battery));
        assert!(feed(&mut g, 3.0, 2000, Some(&low), &p).is_empty());
        g.step(2100.0, Some(&reading(true, 12.0, 3.0)), &p);
        let fx = feed(&mut g, 2101.0, 3, Some(&low), &p);
        assert_eq!(fx, [Effect::OutageStarted, Effect::CountdownStarted(Trigger::Battery)]);
    }

    #[test]
    fn power_back_cancels_everything_and_waits_for_stability() {
        let (mut g, p) = (Guard::default(), Policy::default());
        feed(&mut g, 0.0, 5, Some(&reading(false, 10.0, 30.0)), &p);
        assert!(g.countdown.is_some());
        let on = reading(true, 10.0, 30.0);
        assert_eq!(g.step(20.0, Some(&on), &p), [Effect::Restored { secs: 20 }]);
        assert!(g.countdown.is_none() && g.muted.is_empty());
        assert_eq!(feed(&mut g, 21.0, 30, Some(&on), &p), [Effect::Stable]);
    }

    #[test]
    fn disabled_policy_only_records() {
        let mut g = Guard::default();
        let p = Policy { enabled: false, ..Policy::default() };
        assert_eq!(feed(&mut g, 0.0, 2000, Some(&reading(false, 1.0, 0.0)), &p), [Effect::OutageStarted]);
    }

    #[test]
    fn zero_outage_limit_is_allowed_and_means_off() {
        let p = Policy { outage_timeout_secs: 0, ..Policy::default() };
        assert!(p.validate().is_ok());
        let mut g = Guard::default();
        assert_eq!(feed(&mut g, 0.0, 9000, Some(&reading(false, 80.0, 40.0)), &p), [Effect::OutageStarted]);
    }

    #[test]
    fn missing_values_do_not_count_as_low() {
        let (mut g, p) = (Guard::default(), Policy::default());
        let r = Reading { battery_pct: None, runtime_min: None, ..reading(false, 0.0, 0.0) };
        assert_eq!(feed(&mut g, 0.0, 100, Some(&r), &p), [Effect::OutageStarted]);
    }

    #[test]
    fn old_policy_file_still_loads() {
        let p: Policy = serde_json::from_str(
            r#"{"enabled":true,"dry_run":false,"action":"shutdown","min_battery_pct":20,"last_trigger_reason":null}"#,
        )
        .unwrap();
        assert_eq!((p.action, p.min_battery_pct, p.min_runtime_mins), (Action::Shutdown, 20, 5));
    }
}
