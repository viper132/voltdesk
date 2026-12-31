//! Menyala bersama Windows lewat registry pengguna, tanpa memanggil reg.exe.

#[cfg(windows)]
mod imp {
    use winreg::{enums::*, RegKey};
    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const NAME: &str = "VoltDesk";

    fn command() -> std::io::Result<String> {
        Ok(format!("\"{}\" --minimized", std::env::current_exe()?.display()))
    }

    pub fn get() -> bool {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(RUN)
            .and_then(|k| k.get_value::<String, _>(NAME))
            .is_ok_and(|v| command().is_ok_and(|c| v.eq_ignore_ascii_case(&c)))
    }

    pub fn set(on: bool) -> std::io::Result<()> {
        let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN)?;
        if on {
            return key.set_value(NAME, &command()?);
        }
        match key.delete_value(NAME) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn get() -> bool {
        false
    }
    pub fn set(_: bool) -> std::io::Result<()> {
        Ok(())
    }
}

pub use imp::{get, set};
