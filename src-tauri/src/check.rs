//! The file check: what moved between PC and phone at home while it ran, and
//! what else used the internet meanwhile.
//!
//! It compares totals before and after. It never knows which file was sent, and
//! Android does not say which of a phone app's bytes went to the PC.

use std::collections::BTreeMap;

use lastgig_core::{AppKey, Core, Date, Device};
use serde::{Deserialize, Serialize};

/// The other device must have synced this recently when the check starts.
pub const START_FRESH_S: u64 = 120;
/// Less than this between PC and phone is no transfer.
const NO_TRANSFER: u64 = 10_000_000;
/// Other use below this is background noise and not named.
const NOISE: u64 = 100_000_000;

/// Totals from the day the check started up to today.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Totals {
    /// Internet bytes by app. For phone apps, its whole Wi-Fi total.
    apps: Vec<(AppKey, String, u64)>,
    with_phone: u64,
}

pub fn totals(core: &Core, from: Date, to: Date) -> lastgig_core::Result<Totals> {
    let mut apps: BTreeMap<AppKey, (String, u64)> = BTreeMap::new();
    let mut with_phone = 0u64;
    for day in from.days_since_epoch()..=to.days_since_epoch() {
        for device in [Device::Pc, Device::Phone] {
            let usage = core.day_usage(device, Date::from_days_since_epoch(day))?;
            with_phone = with_phone.saturating_add(usage.with_phone_bytes);
            for a in usage.apps {
                let key = AppKey {
                    device,
                    app_id: a.app_id,
                };
                let sum = apps.entry(key).or_insert((a.app_name, 0));
                sum.1 = sum
                    .1
                    .saturating_add(a.internet_up.saturating_add(a.internet_down));
            }
        }
    }
    Ok(Totals {
        apps: apps.into_iter().map(|(k, (n, b))| (k, n, b)).collect(),
        with_phone,
    })
}

/// A check under way or finished, as it is saved.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Check {
    pub from: Date,
    pub before: Totals,
    /// Unix seconds when the person said the transfer was over.
    pub stopped_at: Option<u64>,
    /// Set once the numbers are in; it no longer changes.
    pub result: Option<Outcome>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Leak {
    pub app: AppKey,
    pub name: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    /// Moved between PC and phone at home.
    pub local_bytes: u64,
    /// Other internet use seen meanwhile.
    pub leak_bytes: u64,
    /// Which apps, biggest first. A phone app here is a likely one.
    pub leaks: Vec<Leak>,
    /// The phone's totals hold at least what the PC saw go to or from it.
    pub complete: bool,
}

/// What happened between `before` and `now`.
pub fn compare(before: &Totals, now: &Totals) -> Outcome {
    let old: BTreeMap<&AppKey, u64> = before.apps.iter().map(|(k, _, b)| (k, *b)).collect();
    let local = now.with_phone.saturating_sub(before.with_phone);
    let grown: Vec<Leak> = now
        .apps
        .iter()
        .map(|(app, name, bytes)| Leak {
            app: app.clone(),
            name: name.clone(),
            bytes: bytes.saturating_sub(old.get(app).copied().unwrap_or(0)),
        })
        .filter(|l| l.bytes > 0)
        .collect();
    let (mut phone, mut leaks): (Vec<Leak>, Vec<Leak>) = grown
        .into_iter()
        .partition(|l| l.app.device == Device::Phone);
    let phone_total: u64 = phone.iter().map(|l| l.bytes).sum();
    let phone_off = phone_total.saturating_sub(local);
    // The transfer is in one phone app's total: take it off the closest one
    // first, then the next, so it is not named as a leak.
    let mut rest = local;
    while rest > 0 {
        let closest = phone
            .iter_mut()
            .filter(|l| l.bytes > 0)
            .min_by_key(|l| l.bytes.abs_diff(rest));
        let Some(app) = closest else { break };
        let taken = app.bytes.min(rest);
        app.bytes -= taken;
        rest -= taken;
    }
    leaks.retain(|l| l.bytes >= NOISE);
    let pc_off: u64 = leaks.iter().map(|l| l.bytes).sum();
    let phone_off = if phone_off >= NOISE { phone_off } else { 0 };
    if phone_off > 0 {
        leaks.extend(phone.into_iter().filter(|l| l.bytes >= NOISE));
    }
    leaks.sort_by_key(|l| std::cmp::Reverse(l.bytes));
    Outcome {
        local_bytes: local,
        leak_bytes: pc_off.saturating_add(phone_off),
        leaks,
        complete: local < NO_TRANSFER || phone_total >= local / 10 * 9,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1_000_000_000;

    fn totals(apps: &[(AppKey, u64)], with_phone: u64) -> Totals {
        Totals {
            apps: apps
                .iter()
                .map(|(k, b)| (k.clone(), k.app_id.clone(), *b))
                .collect(),
            with_phone,
        }
    }

    #[test]
    fn the_transfer_alone_is_no_leak() {
        let got = compare(
            &totals(&[(AppKey::phone("files"), GB)], GB),
            &totals(&[(AppKey::phone("files"), 5 * GB + 20_000_000)], 5 * GB),
        );
        assert_eq!(got.local_bytes, 4 * GB);
        assert_eq!(got.leak_bytes, 0);
        assert!(got.leaks.is_empty());
        assert!(got.complete);
    }

    #[test]
    fn another_app_is_named() {
        let got = compare(
            &totals(&[], 0),
            &totals(
                &[
                    (AppKey::phone("files"), 4 * GB),
                    (AppKey::phone("photos"), 3 * GB),
                    (AppKey::pc("/usr/bin/sync"), GB),
                ],
                4 * GB,
            ),
        );
        assert_eq!(got.leak_bytes, 4 * GB);
        assert_eq!(got.leaks[0].app, AppKey::phone("photos"));
        assert_eq!(got.leaks[1].app, AppKey::pc("/usr/bin/sync"));
    }

    #[test]
    fn late_phone_numbers_are_not_called_complete() {
        let got = compare(
            &totals(&[], 0),
            &totals(&[(AppKey::phone("files"), GB)], 4 * GB),
        );
        assert!(!got.complete);
    }
}
