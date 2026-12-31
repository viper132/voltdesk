//! Folder data, penulisan file yang aman, dan impor dari aplikasi lama.

use crate::{energy::Energy, events::EventLog, guard::Policy};
use serde::{de::DeserializeOwned, Serialize};
use std::path::{Path, PathBuf};

const POLICY: &str = "policy.json";
const ENERGY: &str = "energy.json";
const EVENTS: &str = "events.json";
const LEGACY_DIR: &str = "ApcPowerConsole";

#[derive(Debug, Clone)]
pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(dir: PathBuf) -> std::io::Result<Self> {
        std::fs::create_dir_all(&dir)?;
        Ok(Self { dir })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn read<T: DeserializeOwned>(path: &Path) -> Option<T> {
        serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
    }

    /// Tulis ke file sementara lalu ganti namanya, supaya data tidak rusak kalau PC mati mendadak.
    fn write<T: Serialize>(&self, name: &str, value: &T) -> Result<(), String> {
        let path = self.dir.join(name);
        let tmp = path.with_extension("tmp");
        let json = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
        std::fs::write(&tmp, json)
            .and_then(|()| std::fs::rename(&tmp, &path))
            .map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn load(&self) -> (Policy, Energy, EventLog) {
        let policy: Policy = Self::read(&self.dir.join(POLICY)).unwrap_or_default();
        (
            if policy.validate().is_ok() { policy } else { Policy::default() },
            Self::read(&self.dir.join(ENERGY)).unwrap_or_default(),
            Self::read::<EventLog>(&self.dir.join(EVENTS)).unwrap_or_default().upgrade(),
        )
    }

    pub fn save_policy(&self, v: &Policy) -> Result<(), String> {
        self.write(POLICY, v)
    }

    pub fn save_energy(&self, v: &Energy) -> Result<(), String> {
        self.write(ENERGY, v)
    }

    pub fn save_events(&self, v: &EventLog) -> Result<(), String> {
        self.write(EVENTS, v)
    }

    /// Sekali saja, saat folder data masih kosong. File lama hanya dibaca.
    pub fn import_legacy(&self, local_app_data: &Path) -> bool {
        let old = local_app_data.join(LEGACY_DIR);
        if self.dir.join(POLICY).exists() || !old.is_dir() {
            return false;
        }
        let mut policy: Policy = Self::read(&old.join("shutdown_policy.json")).unwrap_or_default();
        if let Some(energy) = Self::read::<Energy>(&old.join("energy_tracker.json")) {
            let _ = self.save_energy(&energy);
        }
        if let Some(events) = Self::read::<EventLog>(&old.join("event_history.json")) {
            let events = events.into_current();
            if let Some(t) = events.last_test_time() {
                policy.last_selftest_timestamp = policy.last_selftest_timestamp.max(t);
            }
            let _ = self.save_events(&events);
        }
        self.save_policy(&policy).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_old_data_once_without_touching_it() {
        let root = std::env::temp_dir().join(format!("voltdesk-import-{}", std::process::id()));
        let old = root.join(LEGACY_DIR);
        std::fs::create_dir_all(&old).unwrap();
        let policy = r#"{"enabled":true,"action":"hibernate","min_battery_pct":22,"last_selftest_timestamp":5}"#;
        std::fs::write(old.join("shutdown_policy.json"), policy).unwrap();
        std::fs::write(
            old.join("energy_tracker.json"),
            r#"{"lifetime_kwh":46.5,"current_day":"2026-12-27","daily_records":[{"date":"2026-12-27","kwh":0.6,"cost_idr":959.1,"peak_watts":528.0,"runtime_secs":16793}],"session_peak_w":528.0,"session_min_v":190.0,"session_max_v":229.0}"#,
        )
        .unwrap();
        std::fs::write(
            old.join("event_history.json"),
            r#"{"next_id":3,"events":[{"id":2,"timestamp":100.0,"time_str":"2026-12-27 09:57:09","severity":"INFO","event_type":"SELF_TEST_RESULT","message":"Diagnostic Self-Test PASSED: ok","details":"Duration: 15.1s"},{"id":1,"timestamp":99.0,"time_str":"2026-12-27 09:56:54","severity":"INFO","event_type":"SELF_TEST_START","message":"x","details":null}]}"#,
        )
        .unwrap();

        let store = Store::new(root.join("VoltDesk")).unwrap();
        assert!(store.import_legacy(&root));
        let (p, e, ev) = store.load();
        assert_eq!((p.min_battery_pct, p.last_selftest_timestamp), (22, 100));
        assert_eq!((e.lifetime_kwh, e.daily_records.len()), (46.5, 1));
        assert_eq!(ev.events.len(), 1);
        assert_eq!(ev.localized(crate::lang::Lang::En)[0].message, "The manual test finished in 15.1 seconds.");
        assert_eq!(e.daily_records[0].cost, 959.1);
        assert!(!store.import_legacy(&root), "impor kedua tidak boleh menimpa data");
        assert_eq!(std::fs::read_to_string(old.join("shutdown_policy.json")).unwrap(), policy);
        std::fs::remove_dir_all(root).unwrap();
    }
}
