//! The core, the link and what the screens are told, without any window code.

use std::collections::BTreeMap;
use std::net::{IpAddr, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use lastgig_core::{
    Alert, AppDay, AppKey, AppTotal, Core, Date, DayUsage, Device, Home, Now, Overview,
    PauseReason, Plan, Rules,
};
use lastgig_link::{Event, Host, Identity, PairingCode, Pc, Snapshot, Usage};
use serde::{Deserialize, Serialize};

use crate::check::{self, Check, Outcome};
use crate::source::{HelperState, PcSource};
use crate::storage::{self, Saved};

/// This device's numbers count as live for this long after a measurement.
const PC_FRESH_S: u64 = 10;
const PHONE_FRESH_S: u64 = 180;
/// The other device's numbers count as current for this long.
const OTHER_FRESH_S: u64 = 10 * 60;
/// Days of another device's totals that are accepted, back from today.
const OLDEST_DAY: i64 = 62;
const PAIRING_FOR: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Pc,
    Phone,
}

impl Role {
    fn device(self) -> Device {
        match self {
            Role::Pc => Device::Pc,
            Role::Phone => Device::Phone,
        }
    }

    fn other(self) -> Device {
        match self {
            Role::Pc => Device::Phone,
            Role::Phone => Device::Pc,
        }
    }
}

/// One day as the phone read it from Android.
#[derive(Debug, Deserialize)]
pub struct PhoneDay {
    pub date: Date,
    pub apps: Vec<AppTotal>,
}

#[derive(Debug, Serialize)]
pub struct Paired {
    /// Hex of its public key.
    pub key: String,
    pub name: String,
}

/// A warning from the core, kept until dismissed or no longer true.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Notice {
    pub id: u64,
    /// Days since 1970-01-01, local.
    day: i64,
    pub alert: Alert,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "phase", rename_all = "lowercase")]
pub enum CheckView {
    Idle,
    /// Running, or `waiting` for the other device's numbers after it was
    /// stopped.
    Run {
        waiting: bool,
        #[serde(flatten)]
        so_far: Outcome,
    },
    Done(Outcome),
}

/// Everything the interface is told.
#[derive(Debug, Serialize)]
pub struct View {
    pub role: &'static str,
    pub system: &'static str,
    pub overview: Overview,
    pub plan: Option<Plan>,
    pub rules: Rules,
    /// This device's measuring is running right now.
    pub measuring: bool,
    /// The other device measured and synced recently.
    pub other_current: bool,
    pub devices: Vec<Paired>,
    pub synced_at: u64,
    /// PC only.
    pub helper: Option<HelperState>,
    pub notices: Vec<Notice>,
    pub check: CheckView,
    /// This app's program file, for the helper's install command.
    pub app_path: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Pairing {
    pub qr_svg: String,
    /// Holds a secret: shown for pasting, never logged.
    pub text: String,
    pub seconds: u64,
}

pub struct Engine {
    pub role: Role,
    dir: PathBuf,
    core: Mutex<Core>,
    identity: Identity,
    /// PC only.
    host: Option<Host>,
    saved: Mutex<Saved>,
    utc_offset_min: AtomicI32,
    /// Unix seconds of this device's last measurement, 0 for never.
    measured_until: AtomicU64,
    /// The interface has said which time zone it is in.
    offset_known: AtomicBool,
    helper: Mutex<Option<HelperState>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // Core and Saved change in complete steps.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn unix() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn same_kind(a: &Alert, b: &Alert) -> bool {
    match (a, b) {
        (Alert::BigDownload { app: a, .. }, Alert::BigDownload { app: b, .. }) => a == b,
        _ => std::mem::discriminant(a) == std::mem::discriminant(b),
    }
}

fn clip(text: &str) -> String {
    let mut end = text.len().min(256);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

impl Engine {
    pub fn open(dir: PathBuf, role: Role) -> Result<Self, String> {
        storage::prepare_dir(&dir).map_err(|e| e.to_string())?;
        let core = Core::open(dir.join("lastgig.db")).map_err(|e| e.to_string())?;
        let identity = storage::identity(&dir)?;
        let saved = storage::load(&dir)?;
        let host = (role == Role::Pc).then(|| Host::new(identity.clone(), saved.peers.clone()));
        Ok(Self {
            role,
            dir,
            core: Mutex::new(core),
            identity,
            host,
            saved: Mutex::new(saved),
            utc_offset_min: AtomicI32::new(0),
            measured_until: AtomicU64::new(0),
            offset_known: AtomicBool::new(false),
            helper: Mutex::new(None),
        })
    }

    pub fn set_offset(&self, minutes: i32) {
        self.utc_offset_min.store(minutes, Ordering::Relaxed);
        self.offset_known.store(true, Ordering::Relaxed);
    }

    fn now(&self) -> Now {
        Now {
            unix_ms: i64::try_from(unix().as_millis()).unwrap_or(i64::MAX),
            utc_offset_min: self.utc_offset_min.load(Ordering::Relaxed),
        }
    }

    /// This device's measuring is running right now.
    fn measuring(&self) -> bool {
        let fresh = match self.role {
            Role::Pc => PC_FRESH_S,
            Role::Phone => PHONE_FRESH_S,
        };
        let measured = self.measured_until.load(Ordering::Relaxed);
        measured != 0 && unix().as_secs().saturating_sub(measured) <= fresh
    }

    pub fn view(&self) -> Result<View, String> {
        let now = self.now();
        let secs = unix().as_secs();
        let (overview, plan, rules) = {
            let core = lock(&self.core);
            let overview = core.overview(now).map_err(|e| e.to_string())?;
            (overview, core.plan(), core.rules().clone())
        };
        let notices = self.notices(&overview, &rules)?;
        let check = self.check_view()?;
        let saved = lock(&self.saved);
        let devices = match &self.host {
            Some(host) => host
                .peers()
                .into_iter()
                .map(|p| Paired {
                    key: hex(&p.key),
                    name: p.name,
                })
                .collect(),
            None => saved
                .pc
                .iter()
                .map(|pc| Paired {
                    key: hex(&pc.key),
                    name: "Your PC".into(),
                })
                .collect::<Vec<_>>(),
        };
        let other_current =
            !devices.is_empty() && secs.saturating_sub(saved.other_measured_until) <= OTHER_FRESH_S;
        Ok(View {
            role: match self.role {
                Role::Pc => "pc",
                Role::Phone => "phone",
            },
            system: std::env::consts::OS,
            overview,
            plan,
            rules,
            measuring: self.measuring(),
            other_current,
            devices,
            synced_at: saved.synced_at,
            helper: lock(&self.helper).clone(),
            notices,
            check,
            app_path: std::env::current_exe()
                .ok()
                .map(|p| p.to_string_lossy().into_owned()),
        })
    }

    /// The warnings that still hold.
    fn notices(&self, overview: &Overview, rules: &Rules) -> Result<Vec<Notice>, String> {
        let today = self.now().date().days_since_epoch();
        let left = overview.meter.as_ref().map(|m| m.left_bytes);
        let holds = |n: &Notice| match &n.alert {
            Alert::LowData {
                threshold_bytes, ..
            } => {
                rules.warn_at_bytes.contains(threshold_bytes)
                    && left.is_some_and(|l| l <= *threshold_bytes)
            }
            Alert::DailyShare { .. } => rules.daily_share && n.day == today,
            Alert::BigDownload { app, .. } => overview
                .apps
                .iter()
                .any(|a| a.app == *app && a.paused == Some(PauseReason::BigDownload)),
        };
        Ok(lock(&self.saved)
            .notices
            .iter()
            .filter(|n| holds(n))
            .cloned()
            .collect())
    }

    /// Asks the core what is newly worth telling, and applies the big download
    /// rule. Returns whether there is a new warning. Nothing acts while this
    /// device is not measuring.
    pub fn check_rules(&self) -> Result<bool, String> {
        if !self.offset_known.load(Ordering::Relaxed) || !self.measuring() {
            return Ok(false);
        }
        let now = self.now();
        let alerts = lock(&self.core).check(now).map_err(|e| e.to_string())?;
        if alerts.is_empty() {
            return Ok(false);
        }
        let mut saved = lock(&self.saved);
        for alert in alerts {
            // A newer warning of the same kind replaces the old one.
            saved.notices.retain(|n| !same_kind(&n.alert, &alert));
            saved.next_notice += 1;
            let notice = Notice {
                id: saved.next_notice,
                day: now.date().days_since_epoch(),
                alert,
            };
            saved.notices.push(notice);
        }
        storage::save(&self.dir, &saved)?;
        Ok(true)
    }

    pub fn dismiss_notice(&self, id: u64) -> Result<(), String> {
        let mut saved = lock(&self.saved);
        saved.notices.retain(|n| n.id != id);
        storage::save(&self.dir, &saved)
    }

    /// The PC apps that should be without internet.
    fn wanted(&self) -> Result<Vec<String>, String> {
        let now = self.now();
        let paused = lock(&self.core).paused(now).map_err(|e| e.to_string())?;
        Ok(paused
            .into_iter()
            .filter(|p| p.app.device == Device::Pc)
            .map(|p| p.app.app_id)
            .collect())
    }

    fn pc_only(&self) -> Result<(), String> {
        match self.role {
            Role::Pc => Ok(()),
            Role::Phone => Err("only the PC does this".into()),
        }
    }

    pub fn pause_app(&self, app_id: &str) -> Result<(), String> {
        self.pc_only()?;
        lock(&self.core)
            .pause(AppKey::pc(app_id))
            .map_err(|e| e.to_string())
    }

    pub fn resume_app(&self, app_id: &str) -> Result<(), String> {
        self.pc_only()?;
        let now = self.now();
        lock(&self.core)
            .resume(now, &AppKey::pc(app_id))
            .map_err(|e| e.to_string())
    }

    pub fn resume_all(&self) -> Result<(), String> {
        self.pc_only()?;
        let now = self.now();
        lock(&self.core).resume_all(now).map_err(|e| e.to_string())
    }

    fn totals(&self, from: Date) -> Result<check::Totals, String> {
        let today = self.now().date();
        check::totals(&lock(&self.core), from, today).map_err(|e| e.to_string())
    }

    pub fn check_start(&self) -> Result<(), String> {
        {
            let saved = lock(&self.saved);
            let paired = match &self.host {
                Some(host) => !host.peers().is_empty(),
                None => saved.pc.is_some(),
            };
            if !paired {
                return Err("Pair your PC and phone first, in Setup.".into());
            }
            if unix().as_secs().saturating_sub(saved.synced_at) > check::START_FRESH_S {
                return Err("Open Lastgig on both devices and wait for them to sync.".into());
            }
        }
        if !self.measuring() {
            return Err("Measuring is not running here.".into());
        }
        let from = self.now().date();
        let before = self.totals(from)?;
        let mut saved = lock(&self.saved);
        saved.check = Some(Check {
            from,
            before,
            stopped_at: None,
            result: None,
        });
        storage::save(&self.dir, &saved)
    }

    /// The transfer is over. The result comes once the other device has synced
    /// numbers from after this moment, or at once with `force`.
    pub fn check_stop(&self, force: bool) -> Result<(), String> {
        let Some(mut running) = lock(&self.saved).check.clone() else {
            return Ok(());
        };
        if running.result.is_some() {
            return Ok(());
        }
        running.stopped_at.get_or_insert(unix().as_secs());
        if force {
            running.result = Some(check::compare(&running.before, &self.totals(running.from)?));
        }
        let mut saved = lock(&self.saved);
        saved.check = Some(running);
        storage::save(&self.dir, &saved)
    }

    pub fn check_reset(&self) -> Result<(), String> {
        let mut saved = lock(&self.saved);
        saved.check = None;
        storage::save(&self.dir, &saved)
    }

    fn check_view(&self) -> Result<CheckView, String> {
        let (running, synced, other) = {
            let saved = lock(&self.saved);
            (
                saved.check.clone(),
                saved.synced_at,
                saved.other_measured_until,
            )
        };
        let Some(mut running) = running else {
            return Ok(CheckView::Idle);
        };
        if let Some(result) = running.result {
            return Ok(CheckView::Done(result));
        }
        let so_far = check::compare(&running.before, &self.totals(running.from)?);
        let Some(stopped) = running.stopped_at else {
            return Ok(CheckView::Run {
                waiting: false,
                so_far,
            });
        };
        // A sync from after the stop, with the other device still measuring.
        // Two clocks are involved, so its own time is only checked roughly.
        if synced <= stopped || other + OTHER_FRESH_S < stopped || !so_far.complete {
            return Ok(CheckView::Run {
                waiting: true,
                so_far,
            });
        }
        running.result = Some(so_far.clone());
        let mut saved = lock(&self.saved);
        saved.check = Some(running);
        storage::save(&self.dir, &saved)?;
        Ok(CheckView::Done(so_far))
    }

    pub fn set_plan(&self, plan: Plan) -> Result<(), String> {
        lock(&self.core).set_plan(plan).map_err(|e| e.to_string())
    }

    pub fn set_rules(&self, rules: Rules) -> Result<(), String> {
        lock(&self.core).set_rules(rules).map_err(|e| e.to_string())
    }

    pub fn set_provider_left(&self, left_bytes: u64) -> Result<(), String> {
        let now = self.now();
        lock(&self.core)
            .set_provider_left(now, left_bytes)
            .map_err(|e| e.to_string())
    }

    /// Takes what the PC's measuring source has, and tells it what to pause.
    pub fn measure(&self, source: &mut dyn PcSource) -> Result<(), String> {
        let taken = source.take();
        let counted = match &taken {
            Some(records) if !records.is_empty() => {
                let offset = self.now().utc_offset_min;
                lock(&self.core)
                    .record(offset, records)
                    .map_err(|e| e.to_string())
            }
            _ => Ok(()),
        };
        let measured = if taken.is_some() && counted.is_ok() {
            unix().as_secs()
        } else {
            0
        };
        self.measured_until.store(measured, Ordering::Relaxed);
        source.set_paused(&self.wanted()?);
        *lock(&self.helper) = Some(source.state());
        counted
    }

    /// The phone's totals, a whole day at a time.
    pub fn set_phone_days(&self, days: &[PhoneDay]) -> Result<(), String> {
        if self.role != Role::Phone {
            return Err("only the phone reports these".into());
        }
        let mut core = lock(&self.core);
        for day in days {
            core.set_phone_day(day.date, &day.apps)
                .map_err(|e| e.to_string())?;
        }
        self.measured_until
            .store(unix().as_secs(), Ordering::Relaxed);
        drop(core);
        self.check_rules()?;
        Ok(())
    }

    /// This device's own days of the current period, to send to the other one.
    pub fn outgoing(&self) -> Result<Snapshot, String> {
        let now = self.now();
        let core = lock(&self.core);
        let start = core.overview(now).map_err(|e| e.to_string())?.period_start;
        let mut snapshot = Snapshot {
            measured_until: self.measured_until.load(Ordering::Relaxed),
            ..Snapshot::default()
        };
        for day in start.days_since_epoch()..=now.date().days_since_epoch() {
            let usage = core
                .day_usage(self.role.device(), Date::from_days_since_epoch(day))
                .map_err(|e| e.to_string())?;
            let Ok(day) = u32::try_from(day) else {
                continue;
            };
            if usage.with_phone_bytes > 0 {
                snapshot.with_phone.push((day, usage.with_phone_bytes));
            }
            snapshot.entries.extend(usage.apps.iter().map(|a| Usage {
                day,
                app: clip(&a.app_id),
                name: clip(&a.app_name),
                home: a.home_up.saturating_add(a.home_down),
                internet: a.internet_up.saturating_add(a.internet_down),
            }));
        }
        Ok(snapshot)
    }

    /// Stores what the paired device sent, a whole day replacing the earlier one.
    fn incoming(&self, theirs: &Snapshot) -> Result<(), String> {
        let today = self.now().date().days_since_epoch();
        let with_phone: BTreeMap<u32, u64> = theirs.with_phone.iter().copied().collect();
        let mut days: BTreeMap<u32, Vec<AppDay>> =
            with_phone.keys().map(|&d| (d, Vec::new())).collect();
        for e in &theirs.entries {
            days.entry(e.day).or_default().push(AppDay {
                app_id: e.app.clone(),
                app_name: e.name.clone(),
                internet_up: 0,
                internet_down: e.internet,
                home_up: 0,
                home_down: e.home,
            });
        }
        let device = self.role.other();
        let mut core = lock(&self.core);
        for (day, apps) in days {
            let date = i64::from(day);
            if date > today + 1 || date < today - OLDEST_DAY {
                continue;
            }
            let with_phone_bytes = match device {
                Device::Pc => with_phone.get(&day).copied().unwrap_or(0),
                Device::Phone => 0,
            };
            core.set_day(&DayUsage {
                device,
                date: Date::from_days_since_epoch(date),
                apps,
                with_phone_bytes,
            })
            .map_err(|e| e.to_string())?;
        }
        drop(core);
        let mut saved = lock(&self.saved);
        let secs = unix().as_secs();
        saved.other_measured_until = theirs.measured_until.min(secs);
        saved.synced_at = secs;
        storage::save(&self.dir, &saved)
    }

    /// Marks which addresses are the phone's, so the PC counts traffic with it
    /// apart.
    fn set_phone_addresses(&self, addresses: Vec<IpAddr>) -> Result<(), String> {
        let mut core = lock(&self.core);
        let home = Home {
            phone_addresses: addresses,
            ..core.home().clone()
        };
        core.set_home(home).map_err(|e| e.to_string())
    }

    pub fn port(&self) -> u16 {
        lock(&self.saved).port
    }

    pub fn set_port(&self, port: u16) -> Result<(), String> {
        let mut saved = lock(&self.saved);
        saved.port = port;
        storage::save(&self.dir, &saved)
    }

    fn host(&self) -> Result<&Host, String> {
        self.host
            .as_ref()
            .ok_or_else(|| "only the PC does this".into())
    }

    /// PC: serves one connection from the home network.
    pub fn serve(&self, stream: TcpStream) -> Result<(), String> {
        let host = self.host()?;
        let from = stream.peer_addr().map_err(|e| e.to_string())?.ip();
        let ours = self.outgoing()?;
        match host.handle(stream, &ours).map_err(|e| e.to_string())? {
            Event::Paired(peer) => {
                // One phone: the core holds one phone's days.
                for old in host.peers() {
                    if old.key != peer.key {
                        host.forget(&old.key);
                    }
                }
                let mut saved = lock(&self.saved);
                saved.peers = host.peers();
                saved.other_measured_until = 0;
                saved.synced_at = 0;
                storage::save(&self.dir, &saved)?;
                drop(saved);
                self.set_phone_addresses(vec![from])
            }
            Event::Synced { theirs, .. } => {
                self.set_phone_addresses(vec![from])?;
                self.incoming(&theirs)
            }
        }
    }

    /// PC: makes the code the phone scans.
    pub fn start_pairing(&self, addrs: Vec<std::net::SocketAddr>) -> Result<Pairing, String> {
        if addrs.is_empty() {
            return Err("this computer is not on a home network".into());
        }
        let code = self
            .host()?
            .offer_pairing(addrs, PAIRING_FOR)
            .map_err(|e| e.to_string())?;
        let text = code.to_string();
        let qr_svg = qrcode::QrCode::new(&text)
            .map_err(|e| e.to_string())?
            .render::<qrcode::render::svg::Color<'_>>()
            .min_dimensions(240, 240)
            .build();
        Ok(Pairing {
            qr_svg,
            text,
            seconds: PAIRING_FOR.as_secs(),
        })
    }

    pub fn cancel_pairing(&self) {
        if let Some(host) = &self.host {
            host.cancel_pairing();
        }
    }

    /// Unpairs: the phone on the PC, or the PC on the phone.
    pub fn remove_device(&self, key: &str) -> Result<(), String> {
        let mut saved = lock(&self.saved);
        match &self.host {
            Some(host) => {
                let peer = host.peers().into_iter().find(|p| hex(&p.key) == key);
                let Some(peer) = peer else { return Ok(()) };
                host.forget(&peer.key);
                saved.peers = host.peers();
            }
            None => {
                if saved.pc.as_ref().is_none_or(|pc| hex(&pc.key) != key) {
                    return Ok(());
                }
                saved.pc = None;
            }
        }
        saved.other_measured_until = 0;
        saved.synced_at = 0;
        storage::save(&self.dir, &saved)?;
        drop(saved);
        match self.role {
            Role::Pc => self.set_phone_addresses(Vec::new()),
            Role::Phone => Ok(()),
        }
    }

    /// Phone: pairs with the PC that showed `code`. `reachable` keeps the
    /// addresses that are on this network.
    pub fn pair_with(
        &self,
        code: &str,
        name: &str,
        reachable: impl Fn(&Pc) -> Pc,
    ) -> Result<(), String> {
        if self.role != Role::Phone {
            return Err("only the phone does this".into());
        }
        let code: PairingCode = code
            .trim()
            .parse()
            .map_err(|_| "that is not a Lastgig pairing code".to_owned())?;
        let mut pc = lastgig_link::pair(&self.identity, &code, name).map_err(|e| e.to_string())?;
        // Keep only what is on this network, when that is known.
        let near = reachable(&pc);
        if !near.addrs.is_empty() {
            pc = near;
        }
        let mut saved = lock(&self.saved);
        saved.pc = Some(pc);
        saved.other_measured_until = 0;
        saved.synced_at = 0;
        storage::save(&self.dir, &saved)
    }

    /// Phone: trades totals with the PC, if paired and on its network.
    /// Returns whether a sync happened.
    pub fn sync(&self, reachable: impl Fn(&Pc) -> Pc) -> Result<bool, String> {
        let Some(pc) = lock(&self.saved).pc.clone() else {
            return Ok(false);
        };
        let near = reachable(&pc);
        if near.addrs.is_empty() {
            return Ok(false);
        }
        let ours = self.outgoing()?;
        let theirs = lastgig_link::sync(&self.identity, &near, &ours).map_err(|e| e.to_string())?;
        // It may have been removed while waiting.
        if lock(&self.saved).pc.as_ref().map(|p| p.key) != Some(pc.key) {
            return Ok(false);
        }
        self.incoming(&theirs)?;
        Ok(true)
    }
}
