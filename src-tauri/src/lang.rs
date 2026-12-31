//! Bahasa tampilan. Setiap teks ditulis berpasangan supaya tidak ada yang tertinggal.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    #[default]
    En,
    Id,
}

/// `tr!(lang, "English {x}", "Indonesia {x}")`
#[macro_export]
macro_rules! tr {
    ($lang:expr, $en:literal, $id:literal) => {
        match $lang {
            $crate::lang::Lang::En => format!($en),
            $crate::lang::Lang::Id => format!($id),
        }
    };
}

impl Lang {
    fn unit(self, n: f64, en: &str, id: &str) -> String {
        let whole = n.fract() == 0.0;
        match self {
            Self::En if n == 1.0 => format!("1 {en}"),
            Self::En if whole => format!("{n:.0} {en}s"),
            Self::En => format!("{n:.1} {en}s"),
            Self::Id if whole => format!("{n:.0} {id}"),
            Self::Id => format!("{n:.1} {id}").replace('.', ","),
        }
    }

    pub fn minutes(self, n: f64) -> String {
        self.unit(n.round(), "minute", "menit")
    }

    pub fn duration(self, secs: f64) -> String {
        let s = |n| self.unit(n, "second", "detik");
        let h = |n| self.unit(n, "hour", "jam");
        if secs < 60.0 {
            return s((secs * 10.0).round() / 10.0);
        }
        let total = secs.round();
        let (big, small, rest) = if total < 3600.0 {
            (self.minutes((total / 60.0).floor()), s(total % 60.0), total % 60.0)
        } else {
            let m = (total % 3600.0 / 60.0).floor();
            (h((total / 3600.0).floor()), self.minutes(m), m)
        };
        if rest == 0.0 { big } else { format!("{big} {small}") }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_read_naturally_in_both_languages() {
        let d = |s| (Lang::En.duration(s), Lang::Id.duration(s));
        assert_eq!(d(1.0), ("1 second".into(), "1 detik".into()));
        assert_eq!(d(15.1), ("15.1 seconds".into(), "15,1 detik".into()));
        assert_eq!(d(600.0), ("10 minutes".into(), "10 menit".into()));
        assert_eq!(d(61.0), ("1 minute 1 second".into(), "1 menit 1 detik".into()));
        assert_eq!(d(3900.0), ("1 hour 5 minutes".into(), "1 jam 5 menit".into()));
    }
}
