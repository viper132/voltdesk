use chrono::Local;
use serde::{Deserialize, Serialize};

const KEEP_DAYS: usize = 400;
/// Jeda lebih lama dari ini (PC tidur, USB putus) tidak dihitung sebagai pemakaian.
const MAX_GAP_SECS: f64 = 10.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DailyEnergy {
    pub date: String,
    pub kwh: f64,
    pub cost_idr: f64,
    pub peak_watts: f64,
    pub runtime_secs: u64,
}

/// Susunan file sama dengan aplikasi lama supaya riwayatnya bisa langsung dipakai.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Energy {
    pub lifetime_kwh: f64,
    /// Terbaru di depan.
    pub daily_records: Vec<DailyEnergy>,
    #[serde(rename = "session_min_v")]
    pub min_v: f64,
    #[serde(rename = "session_max_v")]
    pub max_v: f64,
    #[serde(skip)]
    carry_secs: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct EnergyReport {
    pub lifetime_kwh: f64,
    pub min_v: Option<f64>,
    pub max_v: Option<f64>,
    pub days: Vec<DailyEnergy>,
}

impl Energy {
    pub fn add(&mut self, watts: f64, line_v: Option<f64>, rate: f64, secs: f64) {
        self.add_on(&Local::now().format("%Y-%m-%d").to_string(), watts, line_v, rate, secs);
    }

    fn add_on(&mut self, today: &str, watts: f64, line_v: Option<f64>, rate: f64, secs: f64) {
        if let Some(v) = line_v.filter(|v| *v > 50.0) {
            self.min_v = if self.min_v > 0.0 { self.min_v.min(v) } else { v };
            self.max_v = self.max_v.max(v);
        }
        if !watts.is_finite() || watts < 0.0 || !(secs > 0.0 && secs <= MAX_GAP_SECS) {
            return;
        }
        let kwh = watts * secs / 3_600_000.0;
        self.lifetime_kwh += kwh;
        self.carry_secs += secs;
        let whole = self.carry_secs.floor();
        self.carry_secs -= whole;

        if self.daily_records.first().is_none_or(|d| d.date != today) {
            self.daily_records.insert(
                0,
                DailyEnergy { date: today.into(), kwh: 0.0, cost_idr: 0.0, peak_watts: 0.0, runtime_secs: 0 },
            );
            self.daily_records.truncate(KEEP_DAYS);
        }
        let day = &mut self.daily_records[0];
        day.kwh += kwh;
        day.cost_idr += kwh * rate;
        day.peak_watts = day.peak_watts.max(watts);
        day.runtime_secs += whole as u64;
    }

    pub fn reset_range(&mut self) {
        self.min_v = 0.0;
        self.max_v = 0.0;
    }

    pub fn report(&self) -> EnergyReport {
        EnergyReport {
            lifetime_kwh: self.lifetime_kwh,
            min_v: Some(self.min_v).filter(|v| *v > 0.0),
            max_v: Some(self.max_v).filter(|v| *v > 0.0),
            days: self.daily_records.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_hour_at_100_watts_is_a_tenth_of_a_kwh() {
        let mut e = Energy::default();
        for _ in 0..1500 {
            e.add_on("2026-12-31", 100.0, Some(214.0), 1444.7, 2.4);
        }
        let d = &e.daily_records[0];
        assert!((d.kwh - 0.1).abs() < 1e-9);
        assert!((d.cost_idr - 144.47).abs() < 1e-6);
        assert!((3599..=3600).contains(&d.runtime_secs), "{}", d.runtime_secs);
    }

    #[test]
    fn sleep_gaps_are_not_billed_and_days_split() {
        let mut e = Energy::default();
        e.add_on("2026-12-30", 100.0, None, 1.0, 2.0);
        e.add_on("2026-12-31", 100.0, None, 1.0, 30_000.0);
        assert_eq!(e.daily_records.len(), 1);
        e.add_on("2026-12-31", 100.0, None, 1.0, 2.0);
        assert_eq!(e.daily_records[0].date, "2026-12-31");
        assert_eq!(e.daily_records.len(), 2);
    }

    #[test]
    fn voltage_range_ignores_outages() {
        let mut e = Energy::default();
        for v in [214.0, 0.0, 190.0, 229.0] {
            e.add_on("2026-12-31", 1.0, Some(v), 1.0, 1.0);
        }
        assert_eq!((e.min_v, e.max_v), (190.0, 229.0));
    }
}
