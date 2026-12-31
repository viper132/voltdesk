use chrono::Local;
use serde::{Deserialize, Serialize};

const KEEP_DAYS: usize = 400;
/// Jeda lebih lama dari ini (PC tidur, USB putus) tidak dihitung sebagai pemakaian.
const MAX_GAP_SECS: f64 = 10.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DailyEnergy {
    pub date: String,
    pub kwh: f64,
    #[serde(alias = "cost_idr")]
    pub cost: f64,
    /// Catatan sebelum 1.2.0 selalu dalam rupiah.
    #[serde(default = "rupiah")]
    pub currency: String,
    pub peak_watts: f64,
    pub runtime_secs: u64,
}

fn rupiah() -> String {
    "IDR".into()
}

/// Tarif per kWh dalam satu mata uang.
#[derive(Clone, Copy)]
pub struct Tariff<'a> {
    pub currency: &'a str,
    pub rate: f64,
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
    pub fn add(&mut self, watts: f64, line_v: Option<f64>, tariff: Tariff, secs: f64) {
        self.add_on(&Local::now().format("%Y-%m-%d").to_string(), watts, line_v, tariff, secs);
    }

    fn add_on(&mut self, today: &str, watts: f64, line_v: Option<f64>, tariff: Tariff, secs: f64) {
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
                DailyEnergy {
                    date: today.into(),
                    kwh: 0.0,
                    cost: 0.0,
                    currency: tariff.currency.into(),
                    peak_watts: 0.0,
                    runtime_secs: 0,
                },
            );
            self.daily_records.truncate(KEEP_DAYS);
        }
        let day = &mut self.daily_records[0];
        if day.currency != tariff.currency {
            // Mata uang diganti di tengah hari: hari ini dihitung ulang seluruhnya.
            day.currency = tariff.currency.into();
            day.cost = day.kwh * tariff.rate;
        }
        day.kwh += kwh;
        day.cost += kwh * tariff.rate;
        day.peak_watts = day.peak_watts.max(watts);
        day.runtime_secs += whole as u64;
    }

    pub fn reset_range(&mut self) {
        self.min_v = 0.0;
        self.max_v = 0.0;
    }

    /// Hari yang biayanya tercatat dalam mata uang lain dihitung dengan tarif sekarang.
    /// Catatan aslinya tidak diubah, jadi muncul lagi saat mata uangnya dikembalikan.
    pub fn report(&self, tariff: Tariff) -> EnergyReport {
        let mut days = self.daily_records.clone();
        for d in days.iter_mut().filter(|d| d.currency != tariff.currency) {
            d.cost = d.kwh * tariff.rate;
            d.currency = tariff.currency.into();
        }
        EnergyReport {
            lifetime_kwh: self.lifetime_kwh,
            min_v: Some(self.min_v).filter(|v| *v > 0.0),
            max_v: Some(self.max_v).filter(|v| *v > 0.0),
            days,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn idr(rate: f64) -> Tariff<'static> {
        Tariff { currency: "IDR", rate }
    }

    #[test]
    fn one_hour_at_100_watts_is_a_tenth_of_a_kwh() {
        let mut e = Energy::default();
        for _ in 0..1500 {
            e.add_on("2026-12-31", 100.0, Some(214.0), idr(1444.7), 2.4);
        }
        let d = &e.daily_records[0];
        assert!((d.kwh - 0.1).abs() < 1e-9);
        assert!((d.cost - 144.47).abs() < 1e-6);
        assert!((3599..=3600).contains(&d.runtime_secs), "{}", d.runtime_secs);
    }

    #[test]
    fn sleep_gaps_are_not_billed_and_days_split() {
        let mut e = Energy::default();
        e.add_on("2026-12-30", 100.0, None, idr(1.0), 2.0);
        e.add_on("2026-12-31", 100.0, None, idr(1.0), 30_000.0);
        assert_eq!(e.daily_records.len(), 1);
        e.add_on("2026-12-31", 100.0, None, idr(1.0), 2.0);
        assert_eq!(e.daily_records[0].date, "2026-12-31");
        assert_eq!(e.daily_records.len(), 2);
    }

    #[test]
    fn switching_currency_keeps_the_original_costs() {
        let old = r#"{"lifetime_kwh":3.0,"daily_records":[{"date":"2026-12-30","kwh":2.0,"cost_idr":2600.0,"peak_watts":1.0,"runtime_secs":1}]}"#;
        let mut e: Energy = serde_json::from_str(old).unwrap();
        let usd = Tariff { currency: "USD", rate: 0.1 };
        assert_eq!(e.report(usd).days[0].cost, 0.2);
        assert_eq!(e.report(idr(1444.7)).days[0].cost, 2600.0, "tarif lama tetap dipakai");

        e.add_on("2026-12-31", 1000.0, None, idr(1000.0), 3.6);
        e.add_on("2026-12-31", 1000.0, None, usd, 3.6);
        let today = &e.daily_records[0];
        assert_eq!(today.currency, "USD");
        assert!((today.cost - 0.0002).abs() < 1e-12, "{}", today.cost);
    }

    #[test]
    fn voltage_range_ignores_outages() {
        let mut e = Energy::default();
        for v in [214.0, 0.0, 190.0, 229.0] {
            e.add_on("2026-12-31", 1.0, Some(v), idr(1.0), 1.0);
        }
        assert_eq!((e.min_v, e.max_v), (190.0, 229.0));
    }
}
