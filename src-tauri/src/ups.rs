//! Akses ke UPS lewat USB HID.
//!
//! Nomor report di bawah dicocokkan dengan HID report descriptor Back-UPS
//! BGM2200-MSX. Nilai yang gagal dibaca menjadi `None`, tidak pernah ditebak.

use crate::lang::Lang;
use hidapi::{HidApi, HidDevice};
use parking_lot::Mutex;
use serde::Serialize;
use std::sync::Arc;

const APC_VENDOR_ID: u16 = 0x051d;

const R_BATTERY_PCT: u8 = 12;
const R_RUNTIME_SECS: u8 = 15;
const R_AC_PRESENT: u8 = 19;
const R_STATUS_BITS: u8 = 22;
const R_ALARM: u8 = 24;
const R_TEST: u8 = 33;
const R_BATTERY_NOMINAL_V: u8 = 37;
const R_BATTERY_V: u8 = 38;
const R_LINE_V: u8 = 49;
const R_TRANSFER_LOW: u8 = 50;
const R_TRANSFER_HIGH: u8 = 51;
const R_SENSITIVITY: u8 = 53;
const R_LAST_CAUSE: u8 = 54;
const R_LOAD_PCT: u8 = 80;
const R_MAX_WATTS: u8 = 82;
const R_MADE_ON: u8 = 123;

/// Panjang feature report yang diminta driver Windows untuk UPS ini.
const REPORT_LEN: usize = 47;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Reading {
    pub ac_present: bool,
    pub line_v: Option<f64>,
    pub load_pct: Option<f64>,
    pub load_w: Option<f64>,
    pub battery_pct: Option<f64>,
    pub battery_v: Option<f64>,
    pub runtime_min: Option<f64>,
    pub need_replace: bool,
    pub overload: bool,
    /// Bunyi alarm di UPS-nya sendiri.
    pub alarm_on: Option<bool>,
    /// Kode APC untuk perpindahan terakhir ke baterai. 0 berarti belum pernah.
    pub last_cause: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DeviceInfo {
    pub model: String,
    pub serial: String,
    pub firmware: String,
    pub made_on: Option<String>,
    pub max_w: Option<f64>,
    pub battery_nominal_v: Option<f64>,
    pub transfer_low: Option<f64>,
    pub transfer_high: Option<f64>,
    /// low, medium, atau high
    pub sensitivity: Option<&'static str>,
}

/// Hasil tes menurut USB HID Power Device Class, usage "Test" (0x84:0x58).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestCode {
    Passed,
    Warning,
    Failed,
    Aborted,
    InProgress,
    Unknown,
}

impl TestCode {
    pub fn from_raw(code: u8) -> Self {
        match code {
            1 => Self::Passed,
            2 => Self::Warning,
            3 => Self::Failed,
            4 => Self::Aborted,
            5 => Self::InProgress,
            _ => Self::Unknown,
        }
    }
}

pub trait UpsSource {
    fn read(&mut self) -> Result<Reading, String>;
    fn info(&self) -> Option<DeviceInfo>;
    fn start_test(&mut self) -> Result<(), String>;
    fn test_code(&mut self) -> TestCode;
    fn set_alarm(&mut self, on: bool) -> Result<(), String>;
}

/// Alarm menurut USB HID Power Device Class: 1 mati, 2 menyala, 3 dibisukan.
fn alarm_from_raw(code: u8) -> Option<bool> {
    match code {
        1 | 3 => Some(false),
        2 => Some(true),
        _ => None,
    }
}

pub fn cause_text(code: u8, lang: Lang) -> Option<&'static str> {
    let (en, id) = match code {
        1 => ("low voltage", "tegangan terlalu rendah"),
        2 => ("high voltage", "tegangan terlalu tinggi"),
        3 => ("distorted power", "gelombang listrik terganggu"),
        4 | 8 | 9 => ("outage or brief disturbance", "listrik padam atau gangguan sesaat"),
        5 | 11..=13 => ("battery test", "tes baterai"),
        6 | 10 => ("UPS shutdown command", "perintah mematikan UPS"),
        7 => ("frequency out of range", "frekuensi listrik di luar batas"),
        _ => return None,
    };
    Some(if lang == Lang::En { en } else { id })
}

fn u16_le(b: &[u8; 64]) -> u16 {
    u16::from_le_bytes([b[1], b[2]])
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// Tanggal 16-bit: 7 bit tahun sejak 1980, 4 bit bulan, 5 bit hari.
pub fn decode_date(raw: u16) -> Option<String> {
    let (y, m, d) = ((raw >> 9) + 1980, (raw >> 5) & 0x0f, raw & 0x1f);
    if y < 2000 || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some(format!("{y:04}-{m:02}-{d:02}"))
}

#[derive(Default)]
pub struct HidUps {
    api: Option<HidApi>,
    device: Option<HidDevice>,
    info: Option<DeviceInfo>,
}

impl HidUps {
    fn feature(device: &HidDevice, id: u8) -> Option<[u8; 64]> {
        let mut buf = [0u8; 64];
        buf[0] = id;
        match device.get_feature_report(&mut buf) {
            Ok(n) if n >= 2 => Some(buf),
            _ => None,
        }
    }

    /// Koneksi disimpan dan dipakai terus; daftar USB hanya dipindai ulang saat putus.
    fn open(&mut self) -> Result<(), String> {
        if self.device.is_some() {
            return Ok(());
        }
        match self.api.as_mut() {
            Some(api) => api.refresh_devices().map_err(|e| e.to_string())?,
            None => self.api = Some(HidApi::new().map_err(|e| e.to_string())?),
        }
        let api = self.api.as_ref().ok_or("HID is not available")?;
        let device = api
            .device_list()
            .filter(|d| d.vendor_id() == APC_VENDOR_ID)
            .find_map(|d| d.open_device(api).ok())
            .ok_or("no APC UPS on USB")?;
        self.info = Some(Self::describe(&device));
        self.device = Some(device);
        Ok(())
    }

    fn describe(device: &HidDevice) -> DeviceInfo {
        let clean = |s: Option<String>| s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let product = clean(device.get_product_string().ok().flatten()).unwrap_or_default();
        let (name, fw) = product.split_once(" FW:").unwrap_or((&product, ""));
        let num = |id: u8| Self::feature(device, id).map(|b| u16_le(&b) as f64).filter(|v| *v > 0.0);
        DeviceInfo {
            model: if name.is_empty() { "APC UPS".into() } else { name.trim().into() },
            serial: clean(device.get_serial_number_string().ok().flatten()).unwrap_or_default(),
            firmware: fw.trim().into(),
            made_on: Self::feature(device, R_MADE_ON).and_then(|b| decode_date(u16_le(&b))),
            max_w: num(R_MAX_WATTS),
            battery_nominal_v: num(R_BATTERY_NOMINAL_V).map(|v| v / 100.0),
            transfer_low: num(R_TRANSFER_LOW),
            transfer_high: num(R_TRANSFER_HIGH),
            sensitivity: Self::feature(device, R_SENSITIVITY).and_then(|b| {
                Some(match b[1] {
                    0 => "low",
                    1 => "medium",
                    2 => "high",
                    _ => return None,
                })
            }),
        }
    }

    fn read_once(&mut self) -> Result<Reading, String> {
        self.open()?;
        let device = self.device.as_ref().ok_or("UPS is not open")?;
        let status = Self::feature(device, R_STATUS_BITS);
        // Tanpa status listrik yang pasti, lebih baik dianggap tidak terbaca.
        let ac_present = Self::feature(device, R_AC_PRESENT)
            .map(|b| b[1] == 1)
            .or(status.map(|b| b[1] & 0x04 != 0))
            .ok_or("power status is not readable")?;

        let load_pct = Self::feature(device, R_LOAD_PCT).map(|b| f64::from(b[1]).min(100.0));
        let max_w = self.info.as_ref().and_then(|i| i.max_w);
        Ok(Reading {
            ac_present,
            line_v: if ac_present {
                Self::feature(device, R_LINE_V).map(|b| f64::from(u16_le(&b))).filter(|v| *v > 0.0)
            } else {
                Some(0.0)
            },
            load_pct,
            load_w: load_pct.zip(max_w).map(|(p, m)| round1(p / 100.0 * m)),
            battery_pct: Self::feature(device, R_BATTERY_PCT).map(|b| f64::from(b[1]).min(100.0)),
            battery_v: Self::feature(device, R_BATTERY_V).map(|b| round1(f64::from(u16_le(&b)) / 100.0)),
            runtime_min: Self::feature(device, R_RUNTIME_SECS).map(|b| round1(f64::from(u16_le(&b)) / 60.0)),
            need_replace: status.is_some_and(|b| b[1] & 0x40 != 0),
            overload: status.is_some_and(|b| b[1] & 0x80 != 0),
            alarm_on: Self::feature(device, R_ALARM).and_then(|b| alarm_from_raw(b[1])),
            last_cause: Self::feature(device, R_LAST_CAUSE).map(|b| b[1]),
        })
    }
}

impl UpsSource for HidUps {
    fn read(&mut self) -> Result<Reading, String> {
        let first = self.read_once();
        if first.is_ok() {
            return first;
        }
        // Handle lama mati setelah kabel dicabut atau PC bangun dari sleep: buka ulang sekali.
        self.device = None;
        let second = self.read_once();
        if second.is_err() {
            self.device = None;
        }
        second
    }

    fn info(&self) -> Option<DeviceInfo> {
        self.info.clone()
    }

    fn start_test(&mut self) -> Result<(), String> {
        self.open()?;
        let device = self.device.as_ref().ok_or("UPS is not open")?;
        let mut buf = [0u8; REPORT_LEN];
        buf[0] = R_TEST;
        let _ = device.send_feature_report(&buf);
        std::thread::sleep(std::time::Duration::from_millis(150));
        buf[1] = 1;
        device.send_feature_report(&buf).map_err(|e| e.to_string())
    }

    fn test_code(&mut self) -> TestCode {
        self.device
            .as_ref()
            .and_then(|d| Self::feature(d, R_TEST))
            .map_or(TestCode::Unknown, |b| TestCode::from_raw(b[1]))
    }

    fn set_alarm(&mut self, on: bool) -> Result<(), String> {
        self.open()?;
        let device = self.device.as_ref().ok_or("UPS is not open")?;
        let mut buf = [0u8; REPORT_LEN];
        buf[0] = R_ALARM;
        buf[1] = if on { 2 } else { 1 };
        device.send_feature_report(&buf).map_err(|e| e.to_string())?;
        // Setelan baru terbaca 0,7 sampai 1,5 detik setelah dikirim (diukur di BGM2200-MSX).
        for _ in 0..50 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            if Self::feature(device, R_ALARM).and_then(|b| alarm_from_raw(b[1])) == Some(on) {
                return Ok(());
            }
        }
        Err("alarm setting did not change".into())
    }
}

/// UPS tiruan untuk `--demo` dan pengujian. Tidak menyentuh perangkat apa pun.
#[derive(Debug, Clone)]
pub struct DemoState {
    pub linked: bool,
    pub ac: bool,
    pub battery: f64,
    pub load_pct: f64,
    /// Berapa pembacaan lagi UPS tiruan berada di baterai karena tes.
    pub test_reads: u32,
    pub test_code: u8,
    /// Persen baterai yang turun per pembacaan saat padam.
    pub drain: f64,
    pub alarm_on: bool,
    pub last_cause: u8,
}

impl Default for DemoState {
    fn default() -> Self {
        Self { linked: true, ac: true, battery: 100.0, load_pct: 14.0, test_reads: 0, test_code: 1, drain: 0.4, alarm_on: true, last_cause: 0 }
    }
}

pub struct DemoUps(pub Arc<Mutex<DemoState>>);

impl UpsSource for DemoUps {
    fn read(&mut self) -> Result<Reading, String> {
        let mut s = self.0.lock();
        if !s.linked {
            return Err("demo UPS is unplugged".into());
        }
        let testing = s.test_reads > 0;
        if testing {
            s.test_reads -= 1;
        } else if s.ac {
            s.battery = (s.battery + s.drain / 2.0).min(100.0);
        } else {
            s.battery = (s.battery - s.drain).max(0.0);
        }
        let ac = s.ac && !testing;
        if !ac {
            s.last_cause = if testing { 11 } else { 4 };
        }
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |d| d.as_secs_f64());
        let load = (s.load_pct + (t / 9.0).sin() * 2.0).round().max(1.0);
        Ok(Reading {
            ac_present: ac,
            line_v: Some(if ac { (218.0 + (t / 17.0).sin() * 4.0).round() } else { 0.0 }),
            load_pct: Some(load),
            load_w: Some(round1(load * 13.2)),
            battery_pct: Some(s.battery.round()),
            battery_v: Some(if ac { 27.6 } else { 25.1 }),
            runtime_min: Some(round1(s.battery * 6.0 / load)),
            need_replace: false,
            overload: false,
            alarm_on: Some(s.alarm_on),
            last_cause: Some(s.last_cause),
        })
    }

    fn info(&self) -> Option<DeviceInfo> {
        Some(DeviceInfo {
            model: "Demo UPS 2200".into(),
            serial: "DEMO".into(),
            firmware: "demo".into(),
            made_on: Some("2024-01-03".into()),
            max_w: Some(1320.0),
            battery_nominal_v: Some(24.0),
            transfer_low: Some(176.0),
            transfer_high: Some(298.0),
            sensitivity: Some("medium"),
        })
    }

    fn start_test(&mut self) -> Result<(), String> {
        self.0.lock().test_reads = 12;
        Ok(())
    }

    fn test_code(&mut self) -> TestCode {
        let s = self.0.lock();
        if s.test_reads > 0 { TestCode::InProgress } else { TestCode::from_raw(s.test_code) }
    }

    fn set_alarm(&mut self, on: bool) -> Result<(), String> {
        self.0.lock().alarm_on = on;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_codes_follow_the_hid_standard() {
        assert_eq!(TestCode::from_raw(1), TestCode::Passed);
        assert_eq!(TestCode::from_raw(4), TestCode::Aborted);
        assert_eq!(TestCode::from_raw(5), TestCode::InProgress);
        assert_eq!(TestCode::from_raw(6), TestCode::Unknown);
    }

    #[test]
    fn dates_decode_and_reject_unset_values() {
        assert_eq!(decode_date(0x5823).as_deref(), Some("2024-01-03"));
        assert_eq!(decode_date(0x0021), None);
        assert_eq!(decode_date(0), None);
    }

    /// Hanya membaca. Jalankan manual: cargo test live_ups -- --ignored --nocapture
    #[test]
    #[ignore = "butuh UPS terpasang"]
    fn live_ups_reads() {
        let mut ups = HidUps::default();
        let r = ups.read().expect("UPS terbaca");
        println!("{:?}\n{r:?}\ntes terakhir: {:?}", ups.info(), ups.test_code());
        assert!(r.battery_pct.is_some() && r.load_w.is_some());
    }

    /// Mematikan alarm UPS sebentar lalu mengembalikannya. Tidak memindahkan UPS ke baterai.
    #[test]
    #[ignore = "mengubah setelan UPS sebentar"]
    fn live_alarm_roundtrip() {
        let mut ups = HidUps::default();
        let before = ups.read().expect("UPS terbaca").alarm_on.expect("alarm terbaca");
        let changed = ups.set_alarm(!before);
        let seen = ups.read().map(|r| r.alarm_on);
        let restored = ups.set_alarm(before);
        println!("awal {before}, ubah {changed:?}, terbaca {seen:?}, kembali {restored:?}");
        assert_eq!((changed, seen, restored), (Ok(()), Ok(Some(!before)), Ok(())));
    }
}
