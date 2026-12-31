//! Satu-satunya tempat yang benar-benar mematikan PC atau menjalankan skrip.

use crate::guard::{Action, Policy};
use std::path::Path;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

fn hidden(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

fn system32(exe: &str) -> String {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    format!(r"{root}\System32\{exe}")
}

pub fn run_script(path: &str) -> Result<Child, String> {
    let is_ps1 = Path::new(path).extension().is_some_and(|e| e.eq_ignore_ascii_case("ps1"));
    let mut cmd = if is_ps1 {
        let mut c = Command::new(system32(r"WindowsPowerShell\v1.0\powershell.exe"));
        c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", path]);
        c
    } else {
        Command::new(path)
    };
    hidden(&mut cmd).spawn().map_err(|e| format!("Skrip {path} gagal dijalankan: {e}"))
}

fn power(args: &[&str]) -> Result<(), String> {
    let status = hidden(Command::new(system32("shutdown.exe")).args(args)).status().map_err(|e| e.to_string())?;
    if status.success() { Ok(()) } else { Err(format!("shutdown.exe {} keluar dengan {status}", args.join(" "))) }
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Done,
    Cancelled,
    Simulated,
}

/// Menjalankan skrip penutup (dibatasi waktu), lalu hibernate atau shutdown.
/// `cancel` dicek terus supaya listrik yang kembali di tengah jalan membatalkan semuanya.
pub fn protect(policy: &Policy, cancel: &AtomicBool, simulate: bool, log: &dyn Fn(String)) -> Result<Outcome, String> {
    if let Some(script) = policy.pre_shutdown_script.as_deref().filter(|_| !simulate) {
        match run_script(script) {
            Ok(mut child) => {
                let limit = Instant::now() + Duration::from_secs(policy.pre_shutdown_timeout_secs);
                while matches!(child.try_wait(), Ok(None)) {
                    if cancel.load(Ordering::SeqCst) {
                        break;
                    }
                    if Instant::now() >= limit {
                        log(format!("Skrip belum selesai setelah {} detik, dilanjutkan.", policy.pre_shutdown_timeout_secs));
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
            }
            Err(e) => log(e),
        }
    }
    if cancel.load(Ordering::SeqCst) {
        return Ok(Outcome::Cancelled);
    }
    if simulate {
        return Ok(Outcome::Simulated);
    }
    match policy.action {
        Action::Hibernate => power(&["/h"]).or_else(|e| {
            // Baterai sebentar lagi habis: mematikan PC dengan rapi lebih baik daripada mati mendadak.
            log(format!("Hibernate gagal ({e}). PC dimatikan biasa."));
            power(&["/s", "/t", "5"])
        }),
        Action::Shutdown => power(&["/s", "/t", "5"]),
    }
    .map(|()| Outcome::Done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelled_or_simulated_never_reaches_windows() {
        let p = Policy::default();
        let quiet = |_: String| {};
        assert_eq!(protect(&p, &AtomicBool::new(true), true, &quiet), Ok(Outcome::Cancelled));
        assert_eq!(protect(&p, &AtomicBool::new(false), true, &quiet), Ok(Outcome::Simulated));
    }
}
