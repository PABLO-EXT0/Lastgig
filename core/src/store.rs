//! SQLite storage and counting.

use crate::rules::State;
use crate::*;
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::{BTreeMap, VecDeque};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS usage (
    day INTEGER NOT NULL, device INTEGER NOT NULL, app_id TEXT NOT NULL,
    up INTEGER NOT NULL, down INTEGER NOT NULL,
    home_up INTEGER NOT NULL, home_down INTEGER NOT NULL,
    PRIMARY KEY (day, device, app_id));
CREATE TABLE IF NOT EXISTS apps (
    device INTEGER NOT NULL, app_id TEXT NOT NULL, name TEXT NOT NULL,
    PRIMARY KEY (device, app_id));
CREATE TABLE IF NOT EXISTS with_phone (day INTEGER PRIMARY KEY, bytes INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS state (id INTEGER PRIMARY KEY CHECK (id = 0), json TEXT NOT NULL);
";

/// One day's totals over all apps.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Sums {
    pub pc: u64,
    phone_raw: u64,
    pub home: u64,
    pub with_phone: u64,
}

impl Sums {
    /// Phone internet use: its Wi-Fi total less what stayed between it and the PC.
    pub fn phone(&self) -> u64 {
        self.phone_raw.saturating_sub(self.with_phone)
    }

    pub fn internet(&self) -> u64 {
        self.pc.saturating_add(self.phone())
    }
}

fn code(device: Device) -> i64 {
    match device {
        Device::Pc => 0,
        Device::Phone => 1,
    }
}

fn device_of(code: i64) -> Device {
    if code == 0 {
        Device::Pc
    } else {
        Device::Phone
    }
}

fn int(bytes: u64) -> i64 {
    i64::try_from(bytes).unwrap_or(i64::MAX)
}

fn uint(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}

/// Sums per day for days in `from..until`.
pub(crate) fn day_sums(db: &Connection, from: Date, until: Date) -> Result<BTreeMap<Date, Sums>> {
    let mut days: BTreeMap<Date, Sums> = BTreeMap::new();
    let mut q = db.prepare_cached(
        "SELECT day, device, TOTAL(up) + TOTAL(down), TOTAL(home_up) + TOTAL(home_down)
         FROM usage WHERE day >= ?1 AND day < ?2 GROUP BY day, device",
    )?;
    let mut rows = q.query(params![from.0, until.0])?;
    while let Some(row) = rows.next()? {
        let sums = days.entry(Date(row.get(0)?)).or_default();
        let internet = row.get::<_, f64>(2)? as u64;
        match device_of(row.get(1)?) {
            Device::Pc => sums.pc = internet,
            Device::Phone => sums.phone_raw = internet,
        }
        sums.home = sums.home.saturating_add(row.get::<_, f64>(3)? as u64);
    }
    let mut q =
        db.prepare_cached("SELECT day, bytes FROM with_phone WHERE day >= ?1 AND day < ?2")?;
    let mut rows = q.query(params![from.0, until.0])?;
    while let Some(row) = rows.next()? {
        days.entry(Date(row.get(0)?)).or_default().with_phone = uint(row.get(1)?);
    }
    Ok(days)
}

fn day_internet(db: &Connection, day: Date) -> Result<u64> {
    let sums = day_sums(db, day, Date(day.0 + 1))?;
    Ok(sums.get(&day).map_or(0, Sums::internet))
}

fn name_app(db: &Connection, device: Device, app_id: &str, name: &str) -> Result<()> {
    let name = if name.is_empty() { app_id } else { name };
    db.prepare_cached(
        "INSERT INTO apps VALUES (?1, ?2, ?3)
         ON CONFLICT (device, app_id) DO UPDATE SET name = excluded.name",
    )?
    .execute(params![code(device), app_id, name])?;
    Ok(())
}

impl Core {
    /// Opens or creates the database file.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Self::with(Connection::open(path)?)
    }

    /// A database that is gone when the value is dropped.
    pub fn open_in_memory() -> Result<Self> {
        Self::with(Connection::open_in_memory()?)
    }

    fn with(db: Connection) -> Result<Self> {
        db.execute_batch(SCHEMA)?;
        let json: Option<String> = db
            .query_row("SELECT json FROM state", [], |row| row.get(0))
            .optional()?;
        let state = match json {
            Some(json) => serde_json::from_str(&json)?,
            None => State::default(),
        };
        Ok(Core {
            db,
            state,
            recent: VecDeque::new(),
        })
    }

    /// Runs `change` and saves the state with it, or neither.
    pub(crate) fn write<T>(
        &mut self,
        change: impl FnOnce(&Connection, &mut State) -> Result<T>,
    ) -> Result<T> {
        let tx = self.db.unchecked_transaction()?;
        let mut state = self.state.clone();
        let out = change(&tx, &mut state)?;
        tx.execute(
            "INSERT OR REPLACE INTO state VALUES (0, ?1)",
            [serde_json::to_string(&state)?],
        )?;
        tx.commit()?;
        self.state = state;
        Ok(out)
    }

    pub(crate) fn db(&self) -> &Connection {
        &self.db
    }

    /// Counts what the PC helper measured. `utc_offset_min` decides which local
    /// day each record falls on.
    pub fn record(&mut self, utc_offset_min: i32, records: &[Record]) -> Result<()> {
        let mut fresh = Vec::with_capacity(records.len());
        self.write(|db, state| {
            for r in records {
                let day = Date::at(r.unix_ms, utc_offset_min);
                let ip = r.remote.to_canonical();
                let phone = state.home.phone_addresses.iter().any(|a| a.to_canonical() == ip);
                let place = if phone || state.home.networks.iter().any(|n| n.contains(ip)) {
                    Place::Home
                } else {
                    classify(ip)
                };
                let (up, down) = (int(r.bytes_up), int(r.bytes_down));
                let row = match place {
                    Place::Internet => [up, down, 0, 0],
                    Place::Home => [0, 0, up, down],
                };
                let before = day_internet(db, day)?;
                name_app(db, Device::Pc, &r.app_id, &r.app_name)?;
                db.prepare_cached(
                    "INSERT INTO usage VALUES (?1, 0, ?2, ?3, ?4, ?5, ?6)
                     ON CONFLICT (day, device, app_id) DO UPDATE SET
                     up = up + excluded.up, down = down + excluded.down,
                     home_up = home_up + excluded.home_up, home_down = home_down + excluded.home_down",
                )?
                .execute(params![day.0, r.app_id, row[0], row[1], row[2], row[3]])?;
                if phone {
                    db.prepare_cached(
                        "INSERT INTO with_phone VALUES (?1, ?2)
                         ON CONFLICT (day) DO UPDATE SET bytes = bytes + excluded.bytes",
                    )?
                    .execute(params![day.0, up.saturating_add(down)])?;
                }
                state.count_since_provider(day, before, day_internet(db, day)?, true);
                fresh.push(Recent {
                    unix_ms: r.unix_ms,
                    app_id: r.app_id.clone(),
                    place,
                    up: r.bytes_up,
                    down: r.bytes_down,
                });
            }
            Ok(())
        })?;
        self.recent.extend(fresh);
        if let Some(latest) = records.iter().map(|r| r.unix_ms).max() {
            self.forget_old(latest);
        }
        Ok(())
    }

    /// Keeps the last hour. Entries from "the future" mean the clock was set back.
    pub(crate) fn forget_old(&mut self, now_ms: i64) {
        self.recent.retain(|r| {
            r.unix_ms > now_ms.saturating_sub(3_600_000)
                && r.unix_ms <= now_ms.saturating_add(60_000)
        });
    }

    /// Replaces the phone's totals for one day.
    pub fn set_phone_day(&mut self, date: Date, apps: &[AppTotal]) -> Result<()> {
        self.set_day(&DayUsage {
            device: Device::Phone,
            date,
            apps: apps
                .iter()
                .map(|a| AppDay {
                    app_id: a.app_id.clone(),
                    app_name: a.app_name.clone(),
                    internet_up: a.bytes_up,
                    internet_down: a.bytes_down,
                    home_up: 0,
                    home_down: 0,
                })
                .collect(),
            with_phone_bytes: 0,
        })
    }

    /// Replaces one day of one device with what that device counted. Never feed
    /// a device its own days back.
    pub fn set_day(&mut self, usage: &DayUsage) -> Result<()> {
        let day = usage.date;
        self.write(|db, state| {
            let before = day_internet(db, day)?;
            let device = code(usage.device);
            db.execute(
                "DELETE FROM usage WHERE day = ?1 AND device = ?2",
                params![day.0, device],
            )?;
            for a in &usage.apps {
                name_app(db, usage.device, &a.app_id, &a.app_name)?;
                db.prepare_cached(
                    "INSERT INTO usage VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                     ON CONFLICT (day, device, app_id) DO UPDATE SET
                     up = up + excluded.up, down = down + excluded.down,
                     home_up = home_up + excluded.home_up, home_down = home_down + excluded.home_down",
                )?
                .execute(params![
                    day.0,
                    device,
                    a.app_id,
                    int(a.internet_up),
                    int(a.internet_down),
                    int(a.home_up),
                    int(a.home_down)
                ])?;
            }
            if usage.device == Device::Pc {
                db.execute(
                    "INSERT OR REPLACE INTO with_phone VALUES (?1, ?2)",
                    params![day.0, int(usage.with_phone_bytes)],
                )?;
            }
            state.count_since_provider(day, before, day_internet(db, day)?, false);
            Ok(())
        })
    }

    /// One day of one device, to send to the other one.
    pub fn day_usage(&self, device: Device, date: Date) -> Result<DayUsage> {
        let mut q = self.db.prepare_cached(
            "SELECT u.app_id, a.name, up, down, home_up, home_down
             FROM usage u JOIN apps a ON a.device = u.device AND a.app_id = u.app_id
             WHERE day = ?1 AND u.device = ?2 ORDER BY u.app_id",
        )?;
        let apps = q
            .query_map(params![date.0, code(device)], |row| {
                Ok(AppDay {
                    app_id: row.get(0)?,
                    app_name: row.get(1)?,
                    internet_up: uint(row.get(2)?),
                    internet_down: uint(row.get(3)?),
                    home_up: uint(row.get(4)?),
                    home_down: uint(row.get(5)?),
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        let with_phone_bytes = match device {
            Device::Pc => day_sums(&self.db, date, Date(date.0 + 1))?
                .get(&date)
                .map_or(0, |s| s.with_phone),
            Device::Phone => 0,
        };
        Ok(DayUsage {
            device,
            date,
            apps,
            with_phone_bytes,
        })
    }

    /// Every app ever seen, with its name.
    pub(crate) fn known_apps(&self) -> Result<BTreeMap<AppKey, String>> {
        let mut q = self
            .db
            .prepare_cached("SELECT device, app_id, name FROM apps")?;
        let apps = q
            .query_map([], |row| {
                let key = AppKey {
                    device: device_of(row.get(0)?),
                    app_id: row.get(1)?,
                };
                Ok((key, row.get(2)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(apps)
    }

    /// `(app, day, internet bytes, home bytes)` for days in `from..until`.
    pub(crate) fn app_days(
        &self,
        from: Date,
        until: Date,
    ) -> Result<Vec<(AppKey, Date, u64, u64)>> {
        let mut q = self.db.prepare_cached(
            "SELECT device, app_id, day, up + down, home_up + home_down
             FROM usage WHERE day >= ?1 AND day < ?2 ORDER BY day, device, app_id",
        )?;
        let rows = q
            .query_map(params![from.0, until.0], |row| {
                let key = AppKey {
                    device: device_of(row.get(0)?),
                    app_id: row.get(1)?,
                };
                Ok((key, Date(row.get(2)?), uint(row.get(3)?), uint(row.get(4)?)))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }
}
