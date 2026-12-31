//! Isi riwayat dan notifikasi disimpan sebagai data, lalu ditulis dalam bahasa
//! yang sedang dipilih. Dengan begitu catatan lama ikut berganti bahasa.

use crate::guard::{Action, Trigger};
use crate::lang::Lang;
use crate::tr;
use crate::ups::cause_text;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    Running,
    NoUps,
    NoGrid,
    LowBattery,
    Rejected,
}

impl Refusal {
    pub fn text(self, lang: Lang) -> String {
        let (en, id) = match self {
            Self::Running => ("A test is already running.", "Tes masih berjalan."),
            Self::NoUps => ("The UPS cannot be read.", "UPS tidak terbaca."),
            Self::NoGrid => ("The test needs grid power.", "Tes hanya bisa dijalankan saat listrik PLN menyala."),
            Self::LowBattery => ("Charge the battery to at least 20% first.", "Baterai harus terisi minimal 20% untuk dites."),
            Self::Rejected => ("The UPS refused the test command.", "UPS menolak perintah tes."),
        };
        match lang { Lang::En => en, Lang::Id => id }.to_string()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TestResult {
    Passed,
    Warning,
    Failed,
    Interrupted,
    NotRun,
    Aborted,
    NoResult,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Msg {
    Blackout { minutes: Option<f64> },
    Restored { secs: Option<f64>, cause: Option<u8> },
    Countdown { trigger: Trigger, limit: u64, action: Action, grace: u64 },
    Cancelled { action: Action, by_user: bool },
    Executing { action: Action },
    Simulated { action: Action },
    ActionFailed { action: Action, error: String },
    HibernateFailed { error: String },
    Test { auto: bool, result: TestResult, secs: f64 },
    TestNotStarted { reason: Refusal },
    LinkLost,
    LinkBack,
    ReplaceBattery,
    Overload,
    Alarm { on: bool },
    ScriptFailed { path: String, error: String },
    ScriptTimeout { secs: u64 },
    EngineRestarted,
}

/// (kata kerja Inggris, kata benda Inggris, istilah Indonesia)
fn action_words(a: Action) -> (&'static str, &'static str, &'static str) {
    match a {
        Action::Hibernate => ("hibernate", "Hibernation", "hibernate"),
        Action::Shutdown => ("shut down", "Shutdown", "shutdown"),
    }
}

pub fn countdown_title(a: Action, lang: Lang) -> String {
    let (verb, _, id) = action_words(a);
    tr!(lang, "The PC will {verb}", "PC akan {id}")
}

impl Msg {
    pub fn severity(&self) -> &'static str {
        match self {
            Self::Countdown { .. }
            | Self::Executing { .. }
            | Self::ActionFailed { .. }
            | Self::ReplaceBattery
            | Self::Overload
            | Self::EngineRestarted
            | Self::Test { result: TestResult::Failed, .. } => "CRITICAL",
            Self::Restored { .. }
            | Self::Cancelled { .. }
            | Self::Simulated { .. }
            | Self::LinkBack
            | Self::Alarm { .. }
            | Self::Test { result: TestResult::Passed, .. } => "INFO",
            _ => "WARNING",
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Self::Blackout { .. } => "BLACKOUT",
            Self::Restored { .. } => "GRID_RESTORE",
            Self::Countdown { .. } => "COUNTDOWN",
            Self::Cancelled { .. } => "ABORT",
            Self::Executing { .. } | Self::Simulated { .. } | Self::ActionFailed { .. } | Self::HibernateFailed { .. } => "PROTECTION",
            Self::Test { result, .. } => match result {
                TestResult::Passed => "TEST_PASSED",
                TestResult::Warning => "TEST_WARNING",
                TestResult::Failed => "TEST_FAILED",
                _ => "TEST_UNKNOWN",
            },
            Self::TestNotStarted { .. } => "TEST_UNKNOWN",
            Self::LinkLost => "LINK_LOST",
            Self::LinkBack => "LINK_BACK",
            Self::ReplaceBattery => "REPLACE_BATTERY",
            Self::Overload => "OVERLOAD",
            Self::Alarm { .. } => "ALARM",
            Self::ScriptFailed { .. } | Self::ScriptTimeout { .. } => "SCRIPT",
            Self::EngineRestarted => "ENGINE",
        }
    }

    pub fn text(&self, lang: Lang) -> String {
        match self {
            Self::Blackout { minutes: None } => tr!(lang, "The PC is running on the UPS battery.", "PC memakai baterai UPS."),
            Self::Blackout { minutes: Some(m) } => {
                let left = lang.minutes(*m);
                tr!(lang, "The PC is running on the UPS battery, good for about {left}.", "PC memakai baterai UPS, cukup sekitar {left}.")
            }
            Self::Restored { secs, cause } => {
                let mut text = match secs {
                    Some(s) => {
                        let d = lang.duration(*s);
                        tr!(lang, "Power is back after {d}.", "Listrik kembali setelah padam {d}.")
                    }
                    None => tr!(lang, "Back on grid power.", "Kembali memakai listrik PLN."),
                };
                if let Some(c) = cause.and_then(|c| cause_text(c, lang)) {
                    text += &tr!(lang, " Cause reported by the UPS: {c}.", " Penyebab menurut UPS: {c}.");
                }
                text
            }
            Self::Countdown { trigger, limit, action, grace } => {
                let (verb, _, id) = action_words(*action);
                let reason = match trigger {
                    Trigger::Battery => tr!(lang, "The battery is at {limit}% or less.", "Baterai tinggal {limit}% atau kurang."),
                    Trigger::Runtime => {
                        let m = lang.minutes(*limit as f64);
                        tr!(lang, "The battery will last {m} or less.", "Baterai cukup untuk {m} atau kurang.")
                    }
                    Trigger::Outage => {
                        let d = lang.duration(*limit as f64);
                        tr!(lang, "The power has been out for {d}.", "Listrik sudah padam {d}.")
                    }
                };
                let g = lang.duration(*grace as f64);
                tr!(lang, "{reason} The PC will {verb} in {g}.", "{reason} PC akan {id} dalam {g}.")
            }
            Self::Cancelled { action, by_user } => {
                let (_, noun, id) = action_words(*action);
                if *by_user {
                    tr!(lang, "{noun} was cancelled by the user.", "Rencana {id} dibatalkan pengguna.")
                } else {
                    tr!(lang, "{noun} was cancelled before it started.", "Rencana {id} dibatalkan sebelum dijalankan.")
                }
            }
            Self::Executing { action } => {
                let (_, noun, id) = action_words(*action);
                tr!(lang, "{noun} started.", "Menjalankan {id}.")
            }
            Self::Simulated { action } => {
                let (verb, _, id) = action_words(*action);
                tr!(lang, "Simulation: the PC would {verb} here.", "Simulasi: di sini PC akan {id}.")
            }
            Self::ActionFailed { action, error } => {
                let (_, noun, id) = action_words(*action);
                tr!(lang, "{noun} failed: {error}", "Gagal {id}: {error}")
            }
            Self::HibernateFailed { error } => {
                tr!(lang, "Hibernation failed ({error}). The PC is shut down instead.", "Hibernate gagal ({error}). PC dimatikan biasa.")
            }
            Self::Test { auto, result, secs } => {
                let who = match (lang, auto) {
                    (Lang::En, true) => "The automatic test",
                    (Lang::En, false) => "The manual test",
                    (Lang::Id, true) => "Tes otomatis",
                    (Lang::Id, false) => "Tes manual",
                };
                let d = lang.duration(*secs);
                match result {
                    TestResult::Passed => tr!(lang, "{who} finished in {d}.", "{who} selesai dalam {d}."),
                    TestResult::Warning => tr!(lang, "{who} finished with a warning from the UPS.", "{who} selesai dengan peringatan dari UPS."),
                    TestResult::Failed => tr!(lang, "{who} failed: the battery could not carry the load.", "{who}: baterai tidak kuat menahan beban."),
                    TestResult::Interrupted => tr!(lang, "{who} was interrupted by a power outage.", "{who} terhenti karena listrik padam."),
                    TestResult::NotRun => tr!(lang, "{who} was not run by the UPS.", "{who} tidak dijalankan oleh UPS."),
                    TestResult::Aborted => tr!(lang, "{who} was aborted by the UPS.", "{who} dibatalkan oleh UPS."),
                    TestResult::NoResult => tr!(lang, "{who} finished, but the UPS gave no result.", "{who} selesai, tapi UPS tidak memberi hasil."),
                }
            }
            Self::TestNotStarted { reason } => {
                let why = reason.text(lang);
                tr!(lang, "The automatic test could not start. {why}", "Tes otomatis tidak bisa dimulai. {why}")
            }
            Self::LinkLost => tr!(
                lang,
                "The UPS cannot be read over USB. Protection resumes once it is connected again.",
                "UPS tidak terbaca lewat USB. Proteksi menunggu UPS tersambung lagi."
            ),
            Self::LinkBack => tr!(lang, "The UPS can be read over USB again.", "UPS terbaca lagi lewat USB."),
            Self::ReplaceBattery => tr!(lang, "The UPS reports that its battery is weak.", "UPS melaporkan baterainya sudah lemah."),
            Self::Overload => tr!(lang, "The load exceeds what the UPS can carry.", "Beban melebihi kemampuan UPS."),
            Self::Alarm { on: true } => tr!(lang, "The UPS alarm sound was turned on.", "Bunyi alarm UPS dinyalakan."),
            Self::Alarm { on: false } => tr!(lang, "The UPS alarm sound was turned off.", "Bunyi alarm UPS dimatikan."),
            Self::ScriptFailed { path, error } => {
                tr!(lang, "The script {path} could not run: {error}", "Skrip {path} gagal dijalankan: {error}")
            }
            Self::ScriptTimeout { secs } => {
                let d = lang.duration(*secs as f64);
                tr!(lang, "The script had not finished after {d}, so it was skipped.", "Skrip belum selesai setelah {d}, dilanjutkan.")
            }
            Self::EngineRestarted => {
                tr!(lang, "The monitoring engine stopped and was restarted.", "Mesin pemantau sempat berhenti dan dijalankan ulang.")
            }
        }
    }

    /// Judul dan isi notifikasi Windows, hanya untuk kejadian yang perlu segera diketahui.
    pub fn toast(&self, lang: Lang) -> Option<(String, String)> {
        let title = match self {
            Self::Blackout { .. } => tr!(lang, "Grid power is out", "Listrik PLN padam"),
            Self::Restored { secs, .. } => {
                let short = Self::Restored { secs: *secs, cause: None };
                return Some((tr!(lang, "Grid power is back", "Listrik PLN menyala lagi"), short.text(lang)));
            }
            Self::Countdown { action, .. } => {
                let body = self.text(lang);
                return Some((countdown_title(*action, lang), tr!(lang, "{body} Save your work now.", "{body} Simpan pekerjaan sekarang.")));
            }
            Self::Test { result, .. } if *result != TestResult::Passed => tr!(lang, "UPS battery test", "Tes baterai UPS"),
            Self::LinkLost => tr!(lang, "UPS not detected", "UPS tidak terbaca"),
            Self::ReplaceBattery => tr!(lang, "Replace the UPS battery", "Baterai UPS perlu diganti"),
            Self::Overload => tr!(lang, "UPS overloaded", "Beban UPS berlebih"),
            _ => return None,
        };
        Some((title, self.text(lang)))
    }

    /// Mengenali catatan versi 1.1.0, yang masih berupa kalimat Indonesia.
    pub fn from_v1_1(kind: &str, text: &str) -> Option<Self> {
        let text = text.trim_end_matches('.');
        Some(match kind {
            "BLACKOUT" => Self::Blackout {
                minutes: text.strip_prefix("PC memakai baterai UPS, cukup sekitar ").and_then(|s| s.split(' ').next()?.parse().ok()),
            },
            "GRID_RESTORE" => {
                let (first, cause) = text.split_once(". Penyebab menurut UPS: ").map_or((text, None), |(a, b)| (a, Some(b)));
                Self::Restored {
                    secs: first.strip_prefix("Listrik kembali setelah padam ").and_then(parse_duration),
                    cause: cause.and_then(|c| (1..=13).find(|n| cause_text(*n, Lang::Id) == Some(c))),
                }
            }
            "TEST_PASSED" => {
                let (who, d) = text.split_once(" selesai dalam ")?;
                Self::Test { auto: who == "Tes otomatis", result: TestResult::Passed, secs: parse_duration(d)? }
            }
            "ALARM" => Self::Alarm { on: text.ends_with("dinyalakan") },
            "LINK_LOST" => Self::LinkLost,
            "LINK_BACK" => Self::LinkBack,
            "REPLACE_BATTERY" => Self::ReplaceBattery,
            "OVERLOAD" => Self::Overload,
            _ => return None,
        })
    }
}

fn parse_duration(s: &str) -> Option<f64> {
    let words: Vec<&str> = s.split(' ').collect();
    words.chunks(2).try_fold(0.0, |sum, pair| {
        let n: f64 = pair.first()?.replace(',', ".").parse().ok()?;
        let unit = match *pair.get(1)? {
            "detik" => 1.0,
            "menit" => 60.0,
            "jam" => 3600.0,
            _ => return None,
        };
        Some(sum + n * unit)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_from_1_1_0_switch_language() {
        let en = |kind, text| Msg::from_v1_1(kind, text).map(|m| (m.text(Lang::En), m.text(Lang::Id) == text));
        let same = |s: &str| Some((s.to_string(), true));
        assert_eq!(en("TEST_PASSED", "Tes manual selesai dalam 15,1 detik."), same("The manual test finished in 15.1 seconds."));
        assert_eq!(en("TEST_PASSED", "Tes otomatis selesai dalam 13,5 detik."), same("The automatic test finished in 13.5 seconds."));
        assert_eq!(en("BLACKOUT", "PC memakai baterai UPS."), same("The PC is running on the UPS battery."));
        assert_eq!(
            en("BLACKOUT", "PC memakai baterai UPS, cukup sekitar 37 menit."),
            same("The PC is running on the UPS battery, good for about 37 minutes.")
        );
        assert_eq!(en("GRID_RESTORE", "Kembali memakai listrik PLN."), same("Back on grid power."));
        assert_eq!(
            en("GRID_RESTORE", "Listrik kembali setelah padam 1 menit 5 detik. Penyebab menurut UPS: tegangan terlalu rendah."),
            same("Power is back after 1 minute 5 seconds. Cause reported by the UPS: low voltage.")
        );
        assert_eq!(Msg::from_v1_1("COUNTDOWN", "teks lain"), None);
    }

    #[test]
    fn stored_form_is_stable() {
        let m = Msg::Test { auto: true, result: TestResult::Passed, secs: 15.0 };
        let json = serde_json::to_string(&m).unwrap();
        assert_eq!(json, r#"{"type":"test","auto":true,"result":"passed","secs":15.0}"#);
        assert_eq!(serde_json::from_str::<Msg>(&json).unwrap(), m);
    }
}
