//! Plan, provider's number, forecast and rules.

use crate::store::{day_sums, Sums};
use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Live rates are averaged over this long.
const RATE_MS: i64 = 5_000;

/// The Underpass VPN's helper on Linux. It carries every other app's traffic, so
/// shutting its door would cut off all of them.
const CARRIER: &str = "/usr/local/lib/underpass/underpass-helper";

fn carrier(app: &AppKey) -> bool {
    app.device == Device::Pc && app.app_id == CARRIER
}

/// Everything saved besides the counts.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct State {
    plan: Option<Plan>,
    /// When the plan was last chosen, on this device or the paired one, in
    /// Unix milliseconds. The later choice wins. 0 for a plan from before this.
    plan_changed_ms: i64,
    rules: Rules,
    pub home: Home,
    provider: Option<Entry>,
    manual: BTreeSet<AppKey>,
    /// Held by the big download rule until answered.
    held: BTreeSet<AppKey>,
    /// Let through near the end, for the period starting on `let_through_period`.
    let_through: BTreeSet<AppKey>,
    let_through_period: Option<i64>,
    /// Answered big downloads: only records after this time count again.
    answered_ms: BTreeMap<String, i64>,
    warned: BTreeSet<u64>,
    warned_period: Option<i64>,
    share_warned_day: Option<i64>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Entry {
    number: ProviderNumber,
    /// Plan size minus what the provider said was left.
    used: u64,
    day: i64,
    /// Internet bytes counted since the number was typed. Kept as a running
    /// total so that setting the clock can't lose or repeat any.
    since: i64,
}

impl State {
    /// A day's internet total went from `before` to `after`. `live` traffic is
    /// new whatever its date says; a resent day before the entry is already
    /// inside the provider's number.
    pub fn count_since_provider(&mut self, day: Date, before: u64, after: u64, live: bool) {
        if let Some(entry) = &mut self.provider {
            if live || day.0 >= entry.day {
                let change = i128::from(after) - i128::from(before);
                let since = i128::from(entry.since) + change;
                entry.since = since.clamp(i64::MIN.into(), i64::MAX.into()) as i64;
            }
        }
    }
}

fn check_plan(plan: Plan) -> Result<()> {
    if plan.size_bytes == 0 || !(1..=31).contains(&plan.reset_day) {
        return Err(Error::Invalid(
            "a plan needs a size and a reset day from 1 to 31",
        ));
    }
    Ok(())
}

/// What the provider said was left stays true when the plan's size is put right.
fn change_plan(state: &mut State, plan: Plan) {
    state.plan = Some(plan);
    if let Some(entry) = &mut state.provider {
        entry.used = plan.size_bytes.saturating_sub(entry.number.left_bytes);
    }
}

struct Period {
    start: Date,
    end: Date,
    today: Date,
    days: BTreeMap<Date, Sums>,
}

impl Core {
    pub fn plan(&self) -> Option<Plan> {
        self.state.plan
    }

    /// When the plan was last chosen, to send to the paired device.
    pub fn plan_changed_ms(&self) -> i64 {
        self.state.plan_changed_ms
    }

    /// The person chose this plan here.
    pub fn set_plan(&mut self, plan: Plan, now_ms: i64) -> Result<()> {
        check_plan(plan)?;
        if self.state.plan == Some(plan) {
            return Ok(());
        }
        self.write(|_, state| {
            change_plan(state, plan);
            // Past the last choice seen, even if this device's clock is behind.
            state.plan_changed_ms = now_ms.max(state.plan_changed_ms.saturating_add(1));
            Ok(())
        })
    }

    /// The paired device's plan. Taken if it was chosen later than this one's,
    /// or if there is none here.
    pub fn adopt_plan(&mut self, plan: Plan, changed_ms: i64) -> Result<()> {
        check_plan(plan)?;
        if self.state.plan.is_some() && changed_ms <= self.state.plan_changed_ms {
            return Ok(());
        }
        self.write(|_, state| {
            change_plan(state, plan);
            state.plan_changed_ms = changed_ms;
            Ok(())
        })
    }

    pub fn rules(&self) -> &Rules {
        &self.state.rules
    }

    pub fn set_rules(&mut self, rules: Rules) -> Result<()> {
        self.write(|_, state| {
            state.rules = rules;
            Ok(())
        })
    }

    pub fn home(&self) -> &Home {
        &self.state.home
    }

    /// The paired phone's addresses and any extra home ranges. Applies to
    /// records from now on.
    pub fn set_home(&mut self, home: Home) -> Result<()> {
        self.write(|_, state| {
            state.home = home;
            Ok(())
        })
    }

    /// The person typed in what their provider says is left. It overrides the
    /// count until the next reset.
    pub fn set_provider_left(&mut self, now: Now, left_bytes: u64) -> Result<()> {
        let plan = self
            .state
            .plan
            .ok_or(Error::Invalid("set the plan first"))?;
        if left_bytes > plan.size_bytes {
            return Err(Error::Invalid("more is left than the plan holds"));
        }
        self.write(|_, state| {
            state.provider = Some(Entry {
                number: ProviderNumber {
                    entered_ms: now.unix_ms,
                    left_bytes,
                },
                used: plan.size_bytes - left_bytes,
                day: now.date().0,
                since: 0,
            });
            Ok(())
        })
    }

    fn period(&self, now: Now) -> Result<Period> {
        let today = now.date();
        let reset = self.state.plan.map_or(1, |p| p.reset_day);
        let (start, end) = today.period(reset);
        Ok(Period {
            start,
            end,
            today,
            days: day_sums(self.db(), start, end)?,
        })
    }

    fn meter(&self, p: &Period) -> Option<Meter> {
        let plan = self.state.plan?;
        let reset = plan.reset_day;
        let measured = p
            .days
            .values()
            .fold(0u64, |sum, d| sum.saturating_add(d.internet()));
        let today = p.days.get(&p.today).map_or(0, Sums::internet);
        let entry = self
            .state
            .provider
            .filter(|e| Date(e.day).period(reset).0 == p.start);
        let (used, other, more) = match entry {
            Some(e) => {
                let since = u64::try_from(e.since).unwrap_or(0);
                let covered = measured.saturating_sub(since);
                (
                    e.used.saturating_add(since),
                    Some(e.used.saturating_sub(covered)),
                    covered > e.used,
                )
            }
            None => (measured, None, false),
        };
        let left = plan.size_bytes.saturating_sub(used);
        let days_left = p.end.since(p.today).max(1) as u64;
        let elapsed = (p.today.since(p.start) + 1).max(1) as u64;
        let length = p.end.since(p.start).max(1) as u64;
        let lasts_days = (used > 0).then_some(left as f64 / (used as f64 / elapsed as f64));
        let short_by_days =
            lasts_days.map_or(0, |l| (days_left as f64 - l).round().max(0.0) as u32);
        Some(Meter {
            plan_bytes: plan.size_bytes,
            used_bytes: used,
            left_bytes: left,
            share_today_bytes: left.saturating_add(today).min(plan.size_bytes) / days_left,
            pace_bytes: (u128::from(plan.size_bytes) * u128::from(days_left) / u128::from(length))
                as u64,
            lasts_days,
            short_by_days,
            other_bytes: other,
            provider: entry.map(|e| e.number),
            counted_more_than_provider: more,
        })
    }

    /// Everything the screens show.
    pub fn overview(&self, now: Now) -> Result<Overview> {
        let p = self.period(now)?;
        let meter = self.meter(&p);
        let paused: BTreeMap<AppKey, PauseReason> = self
            .paused(now)?
            .into_iter()
            .map(|x| (x.app, x.reason))
            .collect();

        let mut apps: BTreeMap<AppKey, AppUse> = self
            .known_apps()?
            .into_iter()
            .map(|(app, name)| {
                let used = AppUse {
                    app: app.clone(),
                    name,
                    bytes: 0,
                    today_bytes: 0,
                    home_bytes: 0,
                    bytes_per_sec: 0,
                    home_bytes_per_sec: 0,
                    paused: paused.get(&app).copied(),
                };
                (app, used)
            })
            .collect();
        for (key, day, internet, home) in self.app_days(p.start, p.end)? {
            if let Some(app) = apps.get_mut(&key) {
                app.bytes = app.bytes.saturating_add(internet);
                app.home_bytes = app.home_bytes.saturating_add(home);
                if day == p.today {
                    app.today_bytes = internet;
                }
            }
        }
        let window = now.unix_ms.saturating_sub(RATE_MS)..=now.unix_ms;
        for r in self.recent.iter().filter(|r| window.contains(&r.unix_ms)) {
            if let Some(app) = apps.get_mut(&AppKey::pc(&r.app_id)) {
                let rate = r.up.saturating_add(r.down) / (RATE_MS as u64 / 1000);
                match r.place {
                    Place::Internet => app.bytes_per_sec += rate,
                    Place::Home => app.home_bytes_per_sec += rate,
                }
            }
        }
        // Keep apps with something to show: use this period, or a shut door.
        let mut apps: Vec<AppUse> = apps
            .into_values()
            .filter(|a| a.bytes > 0 || a.home_bytes > 0 || a.paused.is_some())
            .collect();
        apps.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.app.cmp(&b.app)));

        let total = |f: fn(&Sums) -> u64| p.days.values().map(f).fold(0u64, u64::saturating_add);
        Ok(Overview {
            period_start: p.start,
            next_reset: p.end,
            days_left: p.end.since(p.today).max(1) as u32,
            days_elapsed: (p.today.since(p.start) + 1).max(1) as u32,
            meter,
            pc_bytes: total(|d| d.pc),
            phone_bytes: total(Sums::phone),
            today_bytes: p.days.get(&p.today).map_or(0, Sums::internet),
            home_bytes: total(|d| d.home),
            with_phone_bytes: total(|d| d.with_phone),
            apps,
        })
    }

    /// Each day of the current period up to today.
    pub fn history(&self, now: Now) -> Result<Vec<DayTotal>> {
        let p = self.period(now)?;
        let mut by_day: BTreeMap<Date, Vec<(AppKey, u64)>> = BTreeMap::new();
        for (key, day, internet, _) in self.app_days(p.start, p.end)? {
            if internet > 0 {
                by_day.entry(day).or_default().push((key, internet));
            }
        }
        Ok((p.start.0..=p.today.0)
            .map(|n| {
                let date = Date(n);
                let sums = p.days.get(&date).copied().unwrap_or_default();
                DayTotal {
                    date,
                    pc_bytes: sums.pc,
                    phone_bytes: sums.phone(),
                    home_bytes: sums.home,
                    apps: by_day.remove(&date).unwrap_or_default(),
                }
            })
            .collect())
    }

    fn near_the_end(&self, p: &Period) -> bool {
        let rules = &self.state.rules;
        rules.auto_pause
            && self
                .meter(p)
                .is_some_and(|m| m.left_bytes <= rules.auto_pause_bytes)
    }

    /// The apps that should be without internet right now. Phone apps appear
    /// only while [`Rules::phone_pausing`] is on.
    pub fn paused(&self, now: Now) -> Result<Vec<Paused>> {
        let state = &self.state;
        let p = self.period(now)?;
        let mut paused: BTreeMap<AppKey, PauseReason> = BTreeMap::new();
        if self.near_the_end(&p) {
            let current = state.let_through_period == Some(p.start.0);
            for app in self.known_apps()?.into_keys() {
                if !state.rules.allowed.contains(&app)
                    && !(current && state.let_through.contains(&app))
                {
                    paused.insert(app, PauseReason::NearTheEnd);
                }
            }
        }
        for app in &state.held {
            paused.insert(app.clone(), PauseReason::BigDownload);
        }
        for app in &state.manual {
            paused.insert(app.clone(), PauseReason::Manual);
        }
        Ok(paused
            .into_iter()
            .filter(|(app, _)| app.device == Device::Pc || state.rules.phone_pausing)
            .filter(|(app, _)| !carrier(app))
            .map(|(app, reason)| Paused { app, reason })
            .collect())
    }

    /// Shuts an app's door. A phone app needs [`Rules::phone_pausing`] first.
    pub fn pause(&mut self, app: AppKey) -> Result<()> {
        if app.device == Device::Phone && !self.state.rules.phone_pausing {
            return Err(Error::Invalid("phone pausing is off"));
        }
        if carrier(&app) {
            return Err(Error::Invalid(
                "Underpass carries your other apps, so it can't be paused",
            ));
        }
        self.write(|_, state| {
            state.let_through.remove(&app);
            state.manual.insert(app);
            Ok(())
        })
    }

    /// Opens an app's door, whatever shut it.
    pub fn resume(&mut self, now: Now, app: &AppKey) -> Result<()> {
        let start = self.period(now)?.start.0;
        self.write(|_, state| {
            open(state, start, now, app.clone());
            Ok(())
        })
    }

    /// Shuts every known app that isn't on the allowed list. Phone apps are
    /// included only while phone pausing is on.
    pub fn pause_all(&mut self) -> Result<()> {
        let apps = self.known_apps()?;
        self.write(|_, state| {
            for app in apps.into_keys() {
                let can = app.device == Device::Pc || state.rules.phone_pausing;
                if can && !carrier(&app) && !state.rules.allowed.contains(&app) {
                    state.let_through.remove(&app);
                    state.manual.insert(app);
                }
            }
            Ok(())
        })
    }

    pub fn resume_all(&mut self, now: Now) -> Result<()> {
        let start = self.period(now)?.start.0;
        let paused = self.paused(now)?;
        self.write(|_, state| {
            for p in paused {
                open(state, start, now, p.app);
            }
            state.manual.clear();
            state.held.clear();
            Ok(())
        })
    }

    /// Returns what is newly worth telling the person; each thing comes once.
    /// Also applies the big download rule, so read [`Core::paused`] afterwards.
    pub fn check(&mut self, now: Now) -> Result<Vec<Alert>> {
        self.forget_old(now.unix_ms);
        let p = self.period(now)?;
        let meter = self.meter(&p);
        let today = p.days.get(&p.today).map_or(0, Sums::internet);
        let names = self.known_apps()?;

        let mut downloads: BTreeMap<&str, u64> = BTreeMap::new();
        for r in self.recent.iter().filter(|r| r.place == Place::Internet) {
            let answered = self.state.answered_ms.get(&r.app_id);
            // A time in the future means the clock was set back since.
            if answered.is_none_or(|&at| r.unix_ms > at || at > now.unix_ms) {
                let sum = downloads.entry(&r.app_id).or_default();
                *sum = sum.saturating_add(r.down);
            }
        }
        let big: Vec<(AppKey, u64)> = downloads
            .into_iter()
            .map(|(id, bytes)| (AppKey::pc(id), bytes))
            .filter(|(app, bytes)| {
                let rules = &self.state.rules;
                rules.big_download
                    && !carrier(app)
                    && *bytes >= rules.big_download_bytes
                    && !self.state.held.contains(app)
            })
            .collect();

        self.write(|_, state| {
            let mut alerts = Vec::new();
            if let Some(m) = meter {
                if state.warned_period != Some(p.start.0) {
                    state.warned.clear();
                    state.warned_period = Some(p.start.0);
                }
                // A corrected number can put more back; warn again next time.
                state.warned.retain(|&t| m.left_bytes <= t);
                let crossed: Vec<u64> = state
                    .rules
                    .warn_at_bytes
                    .iter()
                    .copied()
                    .filter(|&t| m.left_bytes <= t && !state.warned.contains(&t))
                    .collect();
                // Several at once make one warning, for the lowest.
                if let Some(&lowest) = crossed.first() {
                    alerts.push(Alert::LowData {
                        threshold_bytes: lowest,
                        left_bytes: m.left_bytes,
                    });
                    state.warned.extend(crossed);
                }
                if state.rules.daily_share
                    && today > m.share_today_bytes
                    && state.share_warned_day != Some(p.today.0)
                {
                    state.share_warned_day = Some(p.today.0);
                    alerts.push(Alert::DailyShare {
                        share_bytes: m.share_today_bytes,
                        today_bytes: today,
                    });
                }
            }
            for (app, bytes) in big {
                state.held.insert(app.clone());
                let app_name = names.get(&app).unwrap_or(&app.app_id).clone();
                alerts.push(Alert::BigDownload {
                    app,
                    app_name,
                    bytes,
                });
            }
            Ok(alerts)
        })
    }
}

fn open(state: &mut State, period_start: i64, now: Now, app: AppKey) {
    state.manual.remove(&app);
    state.held.remove(&app);
    if app.device == Device::Pc {
        state.answered_ms.insert(app.app_id.clone(), now.unix_ms);
    }
    if state.let_through_period != Some(period_start) {
        state.let_through.clear();
        state.let_through_period = Some(period_start);
    }
    state.let_through.insert(app);
}
