use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use lastgig_core::{AppTotal, Date, Plan, Record, GB};
use lastgig_link::Pc;

use crate::engine::{Engine, PhoneDay, Role};
use crate::source::{HelperState, NoHelper, PcSource};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("lastgig-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        Folder(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

struct Once(Vec<Record>);

impl PcSource for Once {
    fn take(&mut self) -> Option<Vec<Record>> {
        Some(std::mem::take(&mut self.0))
    }

    fn set_paused(&mut self, _: &[String]) {}

    fn state(&self) -> HelperState {
        NoHelper.state()
    }
}

/// A source that remembers what it was told to pause.
struct Fake(Vec<Record>, Vec<String>);

impl PcSource for Fake {
    fn take(&mut self) -> Option<Vec<Record>> {
        Some(std::mem::take(&mut self.0))
    }

    fn set_paused(&mut self, apps: &[String]) {
        self.1 = apps.to_vec();
    }

    fn state(&self) -> HelperState {
        NoHelper.state()
    }
}

fn record(app: &str, remote: &str, bytes: u64) -> Record {
    Record {
        unix_ms: now_ms(),
        app_id: app.into(),
        app_name: app.into(),
        remote: remote.parse().unwrap(),
        bytes_up: 0,
        bytes_down: bytes,
    }
}

fn everything(pc: &Pc) -> Pc {
    pc.clone()
}

fn local(port: u16) -> Vec<SocketAddr> {
    vec![SocketAddr::from(([127, 0, 0, 1], port))]
}

/// The next connection to the PC.
fn next(pc: &Engine) -> TcpStream {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(15);
    loop {
        if let Some(stream) = pc.accept() {
            return stream;
        }
        assert!(std::time::Instant::now() < end, "nobody connected");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[test]
fn without_a_helper_nothing_is_measuring() {
    let dir = Folder::new("none");
    let pc = Engine::open(dir.0.clone(), Role::Pc).unwrap();
    pc.measure(&mut NoHelper).unwrap();
    let view = pc.view().unwrap();
    assert!(!view.measuring);
    assert!(view.overview.apps.is_empty());
    assert!(view.devices.is_empty());
}

#[test]
fn the_key_is_kept_and_private() {
    let dir = Folder::new("key");
    Engine::open(dir.0.clone(), Role::Pc).unwrap();
    let key = std::fs::read(dir.0.join("identity.key")).unwrap();
    Engine::open(dir.0.clone(), Role::Pc).unwrap();
    assert_eq!(std::fs::read(dir.0.join("identity.key")).unwrap(), key);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(dir.0.join("identity.key")).unwrap();
        assert_eq!(mode.permissions().mode() & 0o777, 0o600);
    }
}

#[test]
fn pairing_syncing_and_removing() {
    let (pc_dir, phone_dir) = (Folder::new("pc"), Folder::new("phone"));
    let pc = Engine::open(pc_dir.0.clone(), Role::Pc).unwrap();
    let phone = Engine::open(phone_dir.0.clone(), Role::Phone).unwrap();
    let plan = Plan {
        size_bytes: 200 * GB,
        reset_day: 1,
    };
    pc.set_plan(plan).unwrap();
    phone.set_plan(plan).unwrap();
    // Chosen later, on the computer only.
    std::thread::sleep(std::time::Duration::from_millis(5));
    let plan = Plan {
        size_bytes: 150 * GB,
        ..plan
    };
    pc.set_plan(plan).unwrap();
    pc.measure(&mut Once(vec![Record {
        unix_ms: now_ms(),
        app_id: "/usr/bin/steam".into(),
        app_name: "Steam".into(),
        remote: "8.8.8.8".parse().unwrap(),
        bytes_up: 0,
        bytes_down: 3 * GB,
    }]))
    .unwrap();
    phone
        .set_phone_days(&[PhoneDay {
            date: Date::at(now_ms(), 0),
            apps: vec![AppTotal {
                app_id: "com.example".into(),
                app_name: "Example".into(),
                bytes_up: GB,
                bytes_down: GB,
            }],
        }])
        .unwrap();

    assert!(!pc.listening());
    assert!(pc.accept().is_none());
    assert!(!pc.listening());
    let code = pc.start_pairing(local).unwrap();
    assert!(pc.listening());
    assert!(code.qr_svg.contains("<svg"));
    let serve = |times: usize| {
        for _ in 0..times {
            let _ = pc.serve(next(&pc), || {});
        }
    };
    std::thread::scope(|s| {
        s.spawn(|| serve(2));
        phone.pair_with(&code.text, "My phone", everything).unwrap();
        assert!(phone.sync(everything).unwrap());
    });

    let seen = pc.view().unwrap();
    assert_eq!(seen.devices[0].name, "My phone");
    assert_eq!(seen.overview.phone_bytes, 2 * GB);
    assert!(seen.other_current);
    let seen = phone.view().unwrap();
    assert_eq!(seen.overview.pc_bytes, 3 * GB);
    assert_eq!(seen.overview.meter.unwrap().used_bytes, 5 * GB);
    assert!(seen.other_current);
    assert_eq!(seen.plan, Some(plan));
    assert_eq!(pc.view().unwrap().plan, Some(plan));

    // Another network: nothing is dialled.
    let nowhere = |pc: &Pc| Pc {
        key: pc.key,
        addrs: Vec::new(),
    };
    assert!(!phone.sync(nowhere).unwrap());

    // Paired: it keeps listening after the code is gone.
    pc.cancel_pairing();
    assert!(pc.accept().is_none());
    assert!(pc.listening());

    pc.remove_device(&pc.view().unwrap().devices[0].key)
        .unwrap();
    assert!(pc.view().unwrap().devices.is_empty());
    assert!(pc.accept().is_none());
    assert!(!pc.listening());
    assert!(phone.sync(everything).is_err());
}

#[test]
fn a_sync_under_way_during_remove_or_pairing_leaves_nothing() {
    let (pc_dir, phone_dir) = (Folder::new("race-pc"), Folder::new("race-phone"));
    let pc = Engine::open(pc_dir.0.clone(), Role::Pc).unwrap();
    let phone = Engine::open(phone_dir.0.clone(), Role::Phone).unwrap();
    let pair = || {
        let code = pc.start_pairing(local).unwrap();
        std::thread::scope(|s| {
            s.spawn(|| pc.serve(next(&pc), || {}));
            phone.pair_with(&code.text, "My phone", everything).unwrap();
        });
    };
    pair();
    let theirs = phone.outgoing().unwrap();

    // Remove lands between the exchange and the storing, on the PC.
    let before = pc.pairing_count();
    let key = pc.peer_keys()[0];
    pc.remove_device(&pc.view().unwrap().devices[0].key)
        .unwrap();
    let from = "127.0.0.1".parse().unwrap();
    assert!(!pc.synced(before, key, from, &theirs).unwrap());
    assert_eq!(pc.view().unwrap().synced_at, 0);

    // And the same phone pairing again is still a change.
    pair();
    assert!(!pc.synced(before, key, from, &theirs).unwrap());
    assert_eq!(pc.view().unwrap().synced_at, 0);
    assert!(pc.synced(pc.pairing_count(), key, from, &theirs).unwrap());

    // On the phone, Remove while the PC is answering.
    std::thread::scope(|s| {
        s.spawn(|| {
            pc.serve(next(&pc), || {
                phone
                    .remove_device(&phone.view().unwrap().devices[0].key)
                    .unwrap();
            })
        });
        assert!(!phone.sync(everything).unwrap());
    });
    assert_eq!(phone.view().unwrap().synced_at, 0);
}

#[test]
fn a_big_download_is_paused_and_told_once() {
    let dir = Folder::new("big");
    let pc = Engine::open(dir.0.clone(), Role::Pc).unwrap();
    pc.set_offset(0);
    let mut source = Fake(vec![record("/bin/a", "8.8.8.8", 6 * GB)], Vec::new());
    pc.measure(&mut source).unwrap();
    assert!(pc.check_rules().unwrap());
    pc.measure(&mut source).unwrap();
    assert_eq!(source.1, ["/bin/a"]);
    let notices = pc.view().unwrap().notices;
    assert_eq!(notices.len(), 1);
    assert!(!pc.check_rules().unwrap());

    pc.resume_app("/bin/a").unwrap();
    pc.measure(&mut source).unwrap();
    assert!(source.1.is_empty());
    assert!(pc.view().unwrap().notices.is_empty());

    pc.pause_app("/bin/a").unwrap();
    pc.measure(&mut source).unwrap();
    assert_eq!(source.1, ["/bin/a"]);
    pc.resume_all().unwrap();
    pc.measure(&mut source).unwrap();
    assert!(source.1.is_empty());
}

#[test]
fn the_file_check_waits_for_the_phone_and_names_what_leaked() {
    use crate::engine::CheckView;

    let (pc_dir, phone_dir) = (Folder::new("check-pc"), Folder::new("check-phone"));
    let pc = Engine::open(pc_dir.0.clone(), Role::Pc).unwrap();
    let phone = Engine::open(phone_dir.0.clone(), Role::Phone).unwrap();
    assert!(phone.check_start().is_err());

    let code = pc.start_pairing(local).unwrap();
    let day = |files: u64, photos: u64| {
        let app = |id: &str, bytes| AppTotal {
            app_id: id.into(),
            app_name: id.into(),
            bytes_up: 0,
            bytes_down: bytes,
        };
        [PhoneDay {
            date: Date::at(now_ms(), 0),
            apps: vec![app("files", files), app("photos", photos)],
        }]
    };
    std::thread::scope(|s| {
        s.spawn(|| {
            for _ in 0..3 {
                let _ = pc.serve(next(&pc), || {});
            }
        });
        phone.pair_with(&code.text, "My phone", everything).unwrap();
        phone.set_phone_days(&day(GB, 0)).unwrap();
        pc.measure(&mut Once(Vec::new())).unwrap();
        assert!(phone.sync(everything).unwrap());
        phone.check_start().unwrap();

        // The pairing came from here, so this is now the phone's address.
        pc.measure(&mut Once(vec![record("/bin/send", "127.0.0.1", 4 * GB)]))
            .unwrap();
        phone.set_phone_days(&day(5 * GB, 3 * GB)).unwrap();
        phone.check_stop(false).unwrap();
        assert!(matches!(
            phone.view().unwrap().check,
            CheckView::Run { waiting: true, .. }
        ));
        // Times are in whole seconds, and the sync has to come after the stop.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        assert!(phone.sync(everything).unwrap());
    });
    let CheckView::Done(result) = phone.view().unwrap().check else {
        panic!("not done");
    };
    assert_eq!(result.local_bytes, 4 * GB);
    assert_eq!(result.leak_bytes, 3 * GB);
    assert_eq!(result.leaks[0].app.app_id, "photos");
    phone.check_reset().unwrap();
    assert_eq!(phone.view().unwrap().check, CheckView::Idle);
}

#[test]
fn system_programs_are_never_paused() {
    let dir = Folder::new("system");
    let pc = Engine::open(dir.0.clone(), Role::Pc).unwrap();
    pc.set_offset(0);
    let sshd = "/usr/sbin/sshd";
    let mut source = Fake(vec![record(sshd, "8.8.8.8", 6 * GB)], Vec::new());
    pc.measure(&mut source).unwrap();
    assert!(pc.check_rules().unwrap());
    pc.measure(&mut source).unwrap();
    assert!(source.1.is_empty());
    assert!(pc.pause_app(sshd).is_err());
    let view = pc.view().unwrap();
    assert_eq!(view.essential, [sshd]);
    assert!(view.overview.apps[0].paused.is_none());
    assert_eq!(view.notices.len(), 1);
}
