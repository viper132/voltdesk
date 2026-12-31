use crate::lang::Lang;
use crate::msg::Msg;
use chrono::Local;
use serde::{Deserialize, Serialize};

const KEEP: usize = 1000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PowerEvent {
    pub id: u64,
    pub timestamp: f64,
    pub time_str: String,
    /// INFO, WARNING, atau CRITICAL
    pub severity: String,
    pub event_type: String,
    pub message: String,
    pub details: Option<String>,
    /// Kosong hanya untuk catatan lama yang tidak dikenali; `message` dipakai apa adanya.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub msg: Option<Msg>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventLog {
    /// Terbaru di depan.
    pub events: Vec<PowerEvent>,
    pub next_id: u64,
}

impl Default for EventLog {
    fn default() -> Self {
        Self { events: Vec::new(), next_id: 1 }
    }
}

impl EventLog {
    pub fn record(&mut self, msg: Msg) {
        let now = Local::now();
        self.events.insert(
            0,
            PowerEvent {
                id: self.next_id,
                timestamp: now.timestamp() as f64,
                time_str: now.format("%Y-%m-%d %H:%M:%S").to_string(),
                severity: msg.severity().into(),
                event_type: msg.kind().into(),
                message: msg.text(Lang::En),
                details: None,
                msg: Some(msg),
            },
        );
        self.next_id += 1;
        self.events.truncate(KEEP);
    }

    /// Merapikan catatan aplikasi lama: teks campuran diganti, baris "mulai tes" yang dobel dibuang.
    pub fn into_current(mut self) -> Self {
        self.events.retain_mut(|e| {
            let old = std::mem::take(&mut e.message);
            let (kind, text) = match e.event_type.as_str() {
                "SELF_TEST_START" | "CRON_SELFTEST" => return false,
                "GRID_RESTORE" if old.contains("protection cancelled") => return false,
                "BLACKOUT" => ("BLACKOUT", "PC memakai baterai UPS.".to_string()),
                "GRID_RESTORE" => ("GRID_RESTORE", "Kembali memakai listrik PLN.".to_string()),
                "SELF_TEST_RESULT" | "CRON_SELFTEST_RESULT" => {
                    let secs = e
                        .details
                        .as_deref()
                        .and_then(|d| d.strip_prefix("Duration: "))
                        .map(|s| format!(" dalam {}", s.replace('.', ",").replace('s', " detik")))
                        .unwrap_or_default();
                    let auto = if e.event_type.starts_with("CRON") { "Tes otomatis" } else { "Tes manual" };
                    if e.severity == "INFO" {
                        ("TEST_PASSED", format!("{auto} selesai{secs}."))
                    } else {
                        ("TEST_FAILED", format!("{auto} gagal{secs}."))
                    }
                }
                "ABORT" => ("ABORT", "Dibatalkan pengguna.".to_string()),
                _ => (e.event_type.as_str(), old),
            };
            e.event_type = kind.to_string();
            e.message = text;
            e.details = None;
            true
        });
        self
    }

    pub fn upgrade(mut self) -> Self {
        for e in self.events.iter_mut().filter(|e| e.msg.is_none()) {
            e.msg = Msg::from_v1_1(&e.event_type, &e.message);
        }
        self
    }

    pub fn localized(&self, lang: Lang) -> Vec<PowerEvent> {
        let mut events = self.events.clone();
        for e in &mut events {
            if let Some(m) = &e.msg {
                e.message = m.text(lang);
            }
        }
        events
    }

    pub fn last_test_time(&self) -> Option<u64> {
        self.events.iter().find(|e| e.event_type.starts_with("TEST_")).map(|e| e.timestamp as u64)
    }

    pub fn csv(&self, lang: Lang) -> String {
        let cell = |s: &str| {
            // Excel menjalankan sel yang diawali tanda ini sebagai rumus.
            let guard = if s.starts_with(['=', '+', '-', '@']) { "'" } else { "" };
            format!("\"{guard}{}\"", s.replace('"', "\"\""))
        };
        let head = match lang {
            Lang::En => ["Time", "Level", "Type", "Description"],
            Lang::Id => ["Waktu", "Tingkat", "Jenis", "Keterangan"],
        };
        let mut out = format!("\u{feff}{}\r\n", head.map(cell).join(","));
        for e in &self.localized(lang) {
            let row = [&e.time_str, &e.severity, &e.event_type, &e.message].map(|s| cell(s)).join(",");
            out.push_str(&row);
            out.push_str("\r\n");
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_first_and_capped() {
        let mut log = EventLog::default();
        for i in 0..KEEP + 5 {
            log.record(Msg::ScriptTimeout { secs: i as u64 });
        }
        assert_eq!(log.events.len(), KEEP);
        assert_eq!(log.events[0].msg, Some(Msg::ScriptTimeout { secs: KEEP as u64 + 4 }));
    }

    #[test]
    fn csv_is_escaped() {
        let mut log = EventLog::default();
        log.record(Msg::LinkBack);
        log.events[0].msg = None;
        log.events[0].message = "=1+1 \"a\"".into();
        assert!(log.csv(Lang::En).contains("\"'=1+1 \"\"a\"\"\""));
    }
}
