//! Everything that goes into or comes out of [`crate::Core`].

use crate::{Date, Network};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::net::IpAddr;

/// One gigabyte as the core's defaults count it. All amounts are in bytes.
pub const GB: u64 = 1_000_000_000;

/// What a PC helper reports: bytes one app moved since its last report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub unix_ms: i64,
    /// The program's path.
    pub app_id: String,
    pub app_name: String,
    pub remote: IpAddr,
    pub bytes_up: u64,
    pub bytes_down: u64,
}

/// One app's total for one day on the phone. Android gives no addresses, so
/// report Wi-Fi totals only; mobile data isn't part of the home plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppTotal {
    pub app_id: String,
    pub app_name: String,
    pub bytes_up: u64,
    pub bytes_down: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Device {
    Pc,
    Phone,
}

/// One device's counts for one day, as sent between PC and phone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayUsage {
    pub device: Device,
    pub date: Date,
    pub apps: Vec<AppDay>,
    /// From the PC only: what it moved to or from the paired phone at home.
    pub with_phone_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppDay {
    pub app_id: String,
    pub app_name: String,
    pub internet_up: u64,
    pub internet_down: u64,
    pub home_up: u64,
    pub home_down: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub size_bytes: u64,
    /// 1 to 31. In a shorter month the plan resets on its last day.
    pub reset_day: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    /// Warn once per period when this much or less is left.
    pub warn_at_bytes: BTreeSet<u64>,
    /// Warn once a day when the day passes its share.
    pub daily_share: bool,
    /// Pause a PC app and ask once it downloads `big_download_bytes` in an hour.
    pub big_download: bool,
    pub big_download_bytes: u64,
    /// Pause all but `allowed` once `auto_pause_bytes` or less is left.
    pub auto_pause: bool,
    pub auto_pause_bytes: u64,
    pub allowed: BTreeSet<AppKey>,
    /// The person agreed to give Lastgig the phone's VPN slot.
    pub phone_pausing: bool,
}

impl Default for Rules {
    fn default() -> Self {
        Rules {
            warn_at_bytes: [50 * GB, 25 * GB, 10 * GB].into(),
            daily_share: true,
            big_download: true,
            big_download_bytes: 5 * GB,
            auto_pause: false,
            auto_pause_bytes: 10 * GB,
            allowed: BTreeSet::new(),
            phone_pausing: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct AppKey {
    pub device: Device,
    pub app_id: String,
}

impl AppKey {
    pub fn pc(app_id: impl Into<String>) -> Self {
        AppKey {
            device: Device::Pc,
            app_id: app_id.into(),
        }
    }

    pub fn phone(app_id: impl Into<String>) -> Self {
        AppKey {
            device: Device::Phone,
            app_id: app_id.into(),
        }
    }
}

/// Why an app should be without internet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PauseReason {
    /// The person shut the door.
    Manual,
    /// The big download rule; waiting for an answer.
    BigDownload,
    /// Little data is left and the app isn't on the allowed list.
    NearTheEnd,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Paused {
    pub app: AppKey,
    pub reason: PauseReason,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Alert {
    LowData {
        threshold_bytes: u64,
        left_bytes: u64,
    },
    DailyShare {
        share_bytes: u64,
        today_bytes: u64,
    },
    BigDownload {
        app: AppKey,
        app_name: String,
        bytes: u64,
    },
}

/// The last number the person typed in from their provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderNumber {
    pub entered_ms: i64,
    pub left_bytes: u64,
}

/// The plan's numbers for the current period.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Meter {
    pub plan_bytes: u64,
    pub used_bytes: u64,
    pub left_bytes: u64,
    /// What may be used today: the data left this morning over the days left.
    pub share_today_bytes: u64,
    /// What would be left today if the plan were used evenly.
    pub pace_bytes: u64,
    /// How many days the rest lasts at this period's average. `None` if
    /// nothing has been used.
    pub lasts_days: Option<f64>,
    /// Days it runs out before the reset; 0 means it lasts.
    pub short_by_days: u32,
    /// Provider's number minus PC minus phone. `None` until a number is typed.
    pub other_bytes: Option<u64>,
    /// `None` means `used_bytes` holds only what Lastgig itself counted.
    pub provider: Option<ProviderNumber>,
    /// PC and phone counted more than the provider did.
    pub counted_more_than_provider: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppUse {
    pub app: AppKey,
    pub name: String,
    /// This period. For a phone app this is its whole Wi-Fi total, which can
    /// include transfers to the PC.
    pub bytes: u64,
    pub today_bytes: u64,
    /// This period, PC apps only.
    pub home_bytes: u64,
    /// Over the last few seconds, PC apps only.
    pub bytes_per_sec: u64,
    pub home_bytes_per_sec: u64,
    pub paused: Option<PauseReason>,
}

/// Everything the screens show.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Overview {
    pub period_start: Date,
    pub next_reset: Date,
    /// Counting today, so never below 1.
    pub days_left: u32,
    pub days_elapsed: u32,
    /// `None` until a plan is set.
    pub meter: Option<Meter>,
    /// Internet use this period.
    pub pc_bytes: u64,
    /// Internet use this period, transfers with the PC already taken off.
    pub phone_bytes: u64,
    pub today_bytes: u64,
    /// PC traffic that stayed at home this period, the phone's included.
    pub home_bytes: u64,
    pub with_phone_bytes: u64,
    /// Biggest first.
    pub apps: Vec<AppUse>,
}

/// One day of the period, for history.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DayTotal {
    pub date: Date,
    pub pc_bytes: u64,
    pub phone_bytes: u64,
    pub home_bytes: u64,
    /// Internet bytes by app.
    pub apps: Vec<(AppKey, u64)>,
}

/// Extra ranges and addresses that count as home.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Home {
    pub phone_addresses: Vec<IpAddr>,
    pub networks: Vec<Network>,
}
