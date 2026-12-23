//! Calendar days, without reading the system clock.

use serde::{de::Error as _, Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// The moment a call is about. The caller reads the clock and the time zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Now {
    pub unix_ms: i64,
    /// Local time minus UTC in minutes, e.g. `120` for UTC+2.
    pub utc_offset_min: i32,
}

impl Now {
    pub fn date(self) -> Date {
        Date::at(self.unix_ms, self.utc_offset_min)
    }
}

/// A local calendar day. Serialized as `"YYYY-MM-DD"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date(pub(crate) i64);

impl Date {
    /// The local day that contains `unix_ms`.
    pub fn at(unix_ms: i64, utc_offset_min: i32) -> Self {
        let local = unix_ms.saturating_add(i64::from(utc_offset_min) * 60_000);
        Date(local.div_euclid(86_400_000))
    }

    /// Days since 1970-01-01, for sending days between devices.
    pub fn days_since_epoch(self) -> i64 {
        self.0
    }

    pub fn from_days_since_epoch(days: i64) -> Self {
        Date(days)
    }

    /// `month` is 1 to 12; `day` past the end of the month means its last day.
    pub fn new(year: i64, month: u32, day: u32) -> Self {
        let day = day.clamp(1, month_len(year, month));
        // Howard Hinnant's days_from_civil.
        let y = year - i64::from(month <= 2);
        let era = y.div_euclid(400);
        let yoe = y.rem_euclid(400);
        let mp = i64::from((month + 9) % 12);
        let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        Date(era * 146_097 + doe - 719_468)
    }

    /// `(year, month, day)`.
    pub fn ymd(self) -> (i64, u32, u32) {
        let z = self.0 + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        (yoe + era * 400 + i64::from(month <= 2), month, day)
    }

    /// The billing period containing this day, as `(first day, next reset)`.
    /// A reset day that a month doesn't have falls on that month's last day.
    pub fn period(self, reset_day: u8) -> (Date, Date) {
        let (y, m, _) = self.ymd();
        let reset = u32::from(reset_day);
        let this = Date::new(y, m, reset);
        if self >= this {
            let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
            (this, Date::new(ny, nm, reset))
        } else {
            let (py, pm) = if m == 1 { (y - 1, 12) } else { (y, m - 1) };
            (Date::new(py, pm, reset), this)
        }
    }

    /// Days from `earlier` to this day.
    pub fn since(self, earlier: Date) -> i64 {
        self.0 - earlier.0
    }
}

fn month_len(year: i64, month: u32) -> u32 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => 31,
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (y, m, d) = self.ymd();
        write!(f, "{y:04}-{m:02}-{d:02}")
    }
}

impl Serialize for Date {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Date {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        let mut parts = text.splitn(3, '-').map(str::parse::<u32>);
        match (parts.next(), parts.next(), parts.next()) {
            (Some(Ok(y)), Some(Ok(m @ 1..=12)), Some(Ok(day)))
                if y <= 9999 && day >= 1 && day <= month_len(y.into(), m) =>
            {
                Ok(Date::new(y.into(), m, day))
            }
            _ => Err(D::Error::custom("expected a date as YYYY-MM-DD")),
        }
    }
}
