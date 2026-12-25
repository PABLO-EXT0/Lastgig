use lastgig_core::*;
use std::net::IpAddr;

const INTERNET: &str = "93.184.216.34";
const PHONE: &str = "192.168.1.50";

fn date(y: i64, m: u32, d: u32) -> Date {
    Date::new(y, m, d)
}

/// Noon UTC on a day.
fn noon(y: i64, m: u32, d: u32) -> Now {
    let days = date(y, m, d).since(date(1970, 1, 1));
    Now {
        unix_ms: days * 86_400_000 + 43_200_000,
        utc_offset_min: 0,
    }
}

fn rec(now: Now, app: &str, remote: &str, down: u64) -> Record {
    Record {
        unix_ms: now.unix_ms,
        app_id: app.into(),
        app_name: app.to_uppercase(),
        remote: remote.parse().unwrap(),
        bytes_up: 0,
        bytes_down: down,
    }
}

fn core(reset_day: u8) -> Core {
    let mut core = Core::open_in_memory().unwrap();
    core.set_plan(
        Plan {
            size_bytes: 200 * GB,
            reset_day,
        },
        1,
    )
    .unwrap();
    core
}

fn count(core: &mut Core, now: Now, gb: u64) {
    core.record(0, &[rec(now, "a", INTERNET, gb * GB)]).unwrap();
}

fn meter(core: &Core, now: Now) -> Meter {
    core.overview(now).unwrap().meter.unwrap()
}

fn phone_total(app: &str, bytes: u64) -> AppTotal {
    AppTotal {
        app_id: app.into(),
        app_name: app.into(),
        bytes_up: 0,
        bytes_down: bytes,
    }
}

#[test]
fn periods_at_month_ends() {
    let cases = [
        // today, reset day, start, next reset
        ((2027, 1, 31), 31, (2027, 1, 31), (2027, 2, 28)),
        ((2027, 2, 27), 31, (2027, 1, 31), (2027, 2, 28)),
        ((2027, 2, 28), 31, (2027, 2, 28), (2027, 3, 31)),
        ((2028, 2, 28), 30, (2028, 1, 30), (2028, 2, 29)),
        ((2028, 2, 29), 30, (2028, 2, 29), (2028, 3, 30)),
        ((2027, 4, 30), 31, (2027, 4, 30), (2027, 5, 31)),
        ((2026, 12, 31), 1, (2026, 12, 1), (2027, 1, 1)),
        ((2027, 1, 4), 5, (2026, 12, 5), (2027, 1, 5)),
    ];
    for (t, reset, s, e) in cases {
        let got = date(t.0, t.1, t.2).period(reset);
        assert_eq!(got, (date(s.0, s.1, s.2), date(e.0, e.1, e.2)), "{t:?}");
    }
}

#[test]
fn dates_round_trip() {
    let mut day = date(1999, 12, 31);
    for _ in 0..1500 {
        let json = serde_json::to_string(&day).unwrap();
        let back: Date = serde_json::from_str(&json).unwrap();
        assert_eq!(back, day);
        let (y, m, d) = day.ymd();
        assert_eq!(date(y, m, d), day);
        day = Date::at((day.since(date(1970, 1, 1)) + 1) * 86_400_000, 0);
    }
    assert!(serde_json::from_str::<Date>("\"2027-02-30\"").is_err());
}

#[test]
fn a_new_month_starts_from_zero() {
    let mut core = core(31);
    count(&mut core, noon(2027, 2, 27), 30);
    let m = meter(&core, noon(2027, 2, 27));
    assert_eq!(m.left_bytes, 170 * GB);
    assert_eq!(core.overview(noon(2027, 2, 27)).unwrap().days_left, 1);
    let next = core.overview(noon(2027, 2, 28)).unwrap();
    assert_eq!((next.days_left, next.days_elapsed), (31, 1));
    assert_eq!(next.meter.unwrap().left_bytes, 200 * GB);
}

#[test]
fn home_and_internet() {
    let home = [
        "10.1.2.3",
        "172.31.0.1",
        "192.168.0.9",
        "169.254.1.1",
        "127.0.0.1",
        "224.0.0.251",
        "255.255.255.255",
        "100.101.1.1",
        "::1",
        "fe80::1",
        "fd12:3456::1",
        "ff02::fb",
        "::ffff:192.168.1.1",
        "64:ff9b::a00:1",
    ];
    let net = [
        "8.8.8.8",
        "172.32.0.1",
        "100.128.0.1",
        "2606:4700::1111",
        "::ffff:8.8.8.8",
        "64:ff9b::808:808",
    ];
    for ip in home {
        assert_eq!(classify(ip.parse().unwrap()), Place::Home, "{ip}");
    }
    for ip in net {
        assert_eq!(classify(ip.parse().unwrap()), Place::Internet, "{ip}");
    }
    let lan = Network {
        addr: "2001:db8:1::".parse().unwrap(),
        prefix_len: 48,
    };
    assert!(lan.contains("2001:db8:1::7".parse().unwrap()));
    assert!(!lan.contains("2001:db8:2::7".parse().unwrap()));
    let all = Network {
        prefix_len: 0,
        ..lan
    };
    assert!(!all.contains("2606:4700::1".parse().unwrap()));
}

#[test]
fn phone_loses_what_stayed_between_it_and_the_pc() {
    let mut core = core(1);
    let now = noon(2027, 3, 10);
    core.set_home(Home {
        phone_addresses: vec![PHONE.parse::<IpAddr>().unwrap()],
        networks: vec![],
    })
    .unwrap();
    core.record(0, &[rec(now, "send", PHONE, 4 * GB)]).unwrap();
    core.set_phone_day(now.date(), &[phone_total("photos", 6 * GB)])
        .unwrap();
    let o = core.overview(now).unwrap();
    assert_eq!(
        (o.phone_bytes, o.with_phone_bytes, o.pc_bytes),
        (2 * GB, 4 * GB, 0)
    );
    assert_eq!(o.home_bytes, 4 * GB);
    assert_eq!(o.meter.unwrap().used_bytes, 2 * GB);
    // A later total for the same day replaces the earlier one.
    core.set_phone_day(now.date(), &[phone_total("photos", 7 * GB)])
        .unwrap();
    assert_eq!(core.overview(now).unwrap().phone_bytes, 3 * GB);

    // The phone ends up with the same numbers from the PC's day.
    let mut phone = self::core(1);
    phone
        .set_day(&core.day_usage(Device::Pc, now.date()).unwrap())
        .unwrap();
    phone
        .set_phone_day(now.date(), &[phone_total("photos", 7 * GB)])
        .unwrap();
    assert_eq!(meter(&phone, now).used_bytes, 3 * GB);
}

#[test]
fn a_corrected_provider_number() {
    let mut core = core(1);
    let now = noon(2027, 3, 10);
    count(&mut core, now, 20);
    core.set_provider_left(now, 120 * GB).unwrap();
    let m = meter(&core, now);
    assert_eq!((m.left_bytes, m.other_bytes), (120 * GB, Some(60 * GB)));
    count(&mut core, now, 5);
    let m = meter(&core, now);
    assert_eq!((m.left_bytes, m.other_bytes), (115 * GB, Some(60 * GB)));
    // Typed again: the new number wins.
    core.set_provider_left(now, 100 * GB).unwrap();
    let m = meter(&core, now);
    assert_eq!((m.left_bytes, m.other_bytes), (100 * GB, Some(75 * GB)));
    // The provider counted less than the devices did.
    core.set_provider_left(now, 190 * GB).unwrap();
    let m = meter(&core, now);
    assert_eq!((m.left_bytes, m.other_bytes), (190 * GB, Some(0)));
    assert!(m.counted_more_than_provider);
    assert!(core.set_provider_left(now, 201 * GB).is_err());
    // It does not survive the reset.
    let next = meter(&core, noon(2027, 4, 1));
    assert_eq!(
        (next.left_bytes, next.other_bytes, next.provider),
        (200 * GB, None, None)
    );
}

#[test]
fn late_phone_days_are_already_in_the_providers_number() {
    let mut core = core(1);
    let now = noon(2027, 3, 10);
    core.set_provider_left(now, 120 * GB).unwrap();
    core.set_phone_day(date(2027, 3, 9), &[phone_total("yt", 3 * GB)])
        .unwrap();
    let m = meter(&core, now);
    assert_eq!((m.left_bytes, m.other_bytes), (120 * GB, Some(77 * GB)));
    core.set_phone_day(now.date(), &[phone_total("yt", GB)])
        .unwrap();
    assert_eq!(meter(&core, now).left_bytes, 119 * GB);
}

#[test]
fn clock_changes() {
    let mut core = core(1);
    let right = noon(2027, 3, 10);
    let ahead = noon(2027, 3, 20);
    count(&mut core, right, 1);
    core.set_provider_left(ahead, 100 * GB).unwrap();
    // The clock is set back: new traffic still comes off the typed number.
    count(&mut core, right, 2);
    assert_eq!(meter(&core, right).left_bytes, 98 * GB);
    // Days dated in the future stay part of the period.
    count(&mut core, ahead, 3);
    assert_eq!(core.overview(right).unwrap().pc_bytes, 6 * GB);
    // A jump into another month and back loses nothing.
    assert_eq!(meter(&core, noon(2027, 5, 1)).left_bytes, 200 * GB);
    assert_eq!(meter(&core, right).left_bytes, 95 * GB);
    // A time zone decides the day.
    let late = date(2027, 3, 31).since(date(1970, 1, 1)) * 86_400_000 + 23 * 3_600_000;
    assert_eq!(Date::at(late, 0), date(2027, 3, 31));
    assert_eq!(Date::at(late, 120), date(2027, 4, 1));
    assert_eq!(Date::at(-1, 0), date(1969, 12, 31));
}

#[test]
fn forecast() {
    let mut core = core(1);
    let now = noon(2027, 4, 10);
    assert_eq!(meter(&core, now).lasts_days, None);
    count(&mut core, now, 100);
    let m = meter(&core, now);
    // 10 GB a day, 100 left, 21 days to go.
    assert_eq!(m.lasts_days, Some(10.0));
    assert_eq!(m.short_by_days, 11);
    assert_eq!(m.share_today_bytes, 200 * GB / 21);
    assert_eq!(m.pace_bytes, 140 * GB);
}

#[test]
fn warnings_come_once() {
    let mut core = core(1);
    let now = noon(2027, 4, 10);
    core.set_rules(Rules {
        big_download: false,
        ..Rules::default()
    })
    .unwrap();
    count(&mut core, now, 180);
    let alerts = core.check(now).unwrap();
    assert!(matches!(
        alerts[0],
        Alert::LowData { threshold_bytes, .. } if threshold_bytes == 25 * GB
    ));
    assert!(matches!(alerts[1], Alert::DailyShare { .. }));
    assert_eq!(core.check(now).unwrap(), []);
    count(&mut core, now, 15);
    assert_eq!(core.check(now).unwrap().len(), 1);
    // A correction puts data back, so the warning can come again.
    core.set_provider_left(now, 60 * GB).unwrap();
    assert_eq!(core.check(now).unwrap(), []);
    count(&mut core, now, 11);
    assert_eq!(core.check(now).unwrap().len(), 1);
}

#[test]
fn big_download_is_held_until_answered() {
    let mut core = core(1);
    let start = noon(2027, 4, 10);
    let later = |ms| Now {
        unix_ms: start.unix_ms + ms,
        ..start
    };
    core.record(0, &[rec(start, "steam", INTERNET, 3 * GB)])
        .unwrap();
    core.record(0, &[rec(start, "steam", "10.0.0.2", 9 * GB)])
        .unwrap();
    assert_eq!(core.check(start).unwrap(), []);
    core.record(0, &[rec(later(1000), "steam", INTERNET, 2 * GB)])
        .unwrap();
    let alerts = core.check(later(1000)).unwrap();
    assert!(matches!(alerts[..], [Alert::BigDownload { .. }]));
    assert_eq!(
        core.paused(later(1000)).unwrap()[0].reason,
        PauseReason::BigDownload
    );
    core.resume(later(2000), &AppKey::pc("steam")).unwrap();
    assert_eq!(core.check(later(3000)).unwrap(), []);
    assert_eq!(core.paused(later(3000)).unwrap(), []);
    // Two hours apart is not "in an hour".
    for hour in [3, 5] {
        let t = later(hour * 3_600_000);
        core.record(0, &[rec(t, "steam", INTERNET, 4 * GB)])
            .unwrap();
        let alerts = core.check(t).unwrap();
        assert!(!alerts
            .iter()
            .any(|a| matches!(a, Alert::BigDownload { .. })));
    }
}

#[test]
fn pause_all_but_chosen() {
    let mut core = core(1);
    let now = noon(2027, 4, 10);
    core.record(
        0,
        &[rec(now, "a", INTERNET, GB), rec(now, "b", INTERNET, GB)],
    )
    .unwrap();
    core.set_phone_day(now.date(), &[phone_total("yt", GB)])
        .unwrap();
    let mut rules = Rules {
        auto_pause: true,
        allowed: [AppKey::pc("b")].into(),
        ..Rules::default()
    };
    core.set_rules(rules.clone()).unwrap();
    assert_eq!(core.paused(now).unwrap(), []);
    core.set_provider_left(now, 8 * GB).unwrap();
    let ids = |core: &Core| -> Vec<String> {
        let paused = core.paused(now).unwrap();
        paused.into_iter().map(|p| p.app.app_id).collect()
    };
    assert_eq!(ids(&core), ["a"]);
    assert!(core.pause(AppKey::phone("yt")).is_err());
    rules.phone_pausing = true;
    core.set_rules(rules.clone()).unwrap();
    assert_eq!(ids(&core), ["a", "yt"]);
    // An opened door stays open.
    core.resume(now, &AppKey::pc("a")).unwrap();
    assert_eq!(ids(&core), ["yt"]);
    core.pause_all().unwrap();
    assert_eq!(ids(&core), ["a", "yt"]);
    core.resume_all(now).unwrap();
    assert_eq!(ids(&core), [""; 0]);
}

#[test]
fn saved_across_restarts() {
    let path = std::env::temp_dir().join(format!("lastgig-core-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let now = noon(2027, 4, 10);
    {
        let mut core = Core::open(&path).unwrap();
        core.set_plan(
            Plan {
                size_bytes: 100 * GB,
                reset_day: 5,
            },
            1,
        )
        .unwrap();
        count(&mut core, now, 4);
        core.set_provider_left(now, 50 * GB).unwrap();
        core.pause(AppKey::pc("a")).unwrap();
    }
    let core = Core::open(&path).unwrap();
    assert_eq!(meter(&core, now).left_bytes, 50 * GB);
    let o = core.overview(now).unwrap();
    assert_eq!(o.apps[0].name, "A");
    assert_eq!(o.apps[0].paused, Some(PauseReason::Manual));
    assert_eq!(core.history(now).unwrap().len(), 6);
    // Windows can't delete a file that is still open.
    drop(core);
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn the_vpn_helper_is_never_shut() {
    let mut core = core(1);
    let now = noon(2027, 3, 10);
    let vpn = "/usr/local/lib/underpass/underpass-helper";
    core.set_rules(Rules {
        big_download: true,
        big_download_bytes: GB,
        auto_pause: true,
        auto_pause_bytes: 200 * GB,
        ..Rules::default()
    })
    .unwrap();
    core.record(0, &[rec(now, vpn, INTERNET, 2 * GB)]).unwrap();
    assert!(core
        .check(now)
        .unwrap()
        .iter()
        .all(|a| !matches!(a, Alert::BigDownload { .. })));
    core.pause_all().unwrap();
    assert!(core.pause(AppKey::pc(vpn)).is_err());
    assert!(core.paused(now).unwrap().is_empty());
    // Its bytes still count.
    assert_eq!(meter(&core, now).used_bytes, 2 * GB);
}

#[test]
fn any_plan_size_moves_the_numbers() {
    let now = noon(2027, 4, 10);
    let mut core = core(1);
    count(&mut core, now, 4);
    core.set_plan(
        Plan {
            size_bytes: 150 * GB,
            reset_day: 1,
        },
        2,
    )
    .unwrap();
    let m = meter(&core, now);
    assert_eq!((m.plan_bytes, m.left_bytes), (150 * GB, 146 * GB));
}

#[test]
fn the_later_plan_wins() {
    let plan = |gb| Plan {
        size_bytes: gb * GB,
        reset_day: 1,
    };
    let mut core = Core::open_in_memory().unwrap();
    core.adopt_plan(plan(140), 0).unwrap();
    assert_eq!(core.plan(), Some(plan(140)));

    core.set_plan(plan(150), 1_000).unwrap();
    core.adopt_plan(plan(200), 999).unwrap();
    assert_eq!(core.plan(), Some(plan(150)));
    // Saving the same plan again is not a new choice.
    core.set_plan(plan(150), 5_000).unwrap();
    assert_eq!(core.plan_changed_ms(), 1_000);

    core.adopt_plan(plan(160), 2_000).unwrap();
    assert_eq!(core.plan(), Some(plan(160)));
    // A clock that runs behind must not lose to the choice it replaces.
    core.set_plan(plan(155), 500).unwrap();
    assert_eq!(
        (core.plan(), core.plan_changed_ms()),
        (Some(plan(155)), 2_001)
    );
    assert!(core.adopt_plan(plan(0), 9_000).is_err());
}

#[test]
fn a_corrected_plan_keeps_what_the_provider_said() {
    let now = noon(2027, 4, 10);
    let mut core = core(1);
    core.set_provider_left(now, 60 * GB).unwrap();
    count(&mut core, now, 2);
    core.set_plan(
        Plan {
            size_bytes: 150 * GB,
            reset_day: 1,
        },
        2,
    )
    .unwrap();
    let m = meter(&core, now);
    assert_eq!((m.left_bytes, m.used_bytes), (58 * GB, 92 * GB));
}
