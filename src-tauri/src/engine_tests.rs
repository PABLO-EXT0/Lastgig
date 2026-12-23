use std::net::TcpListener;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use lastgig_core::{AppTotal, Date, Plan, Record, GB};
use lastgig_link::Pc;

use crate::engine::{Engine, PhoneDay, Role};
use crate::source::{NoHelper, PcSource};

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
}

fn everything(pc: &Pc) -> Pc {
    pc.clone()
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

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let code = pc.start_pairing(vec![addr]).unwrap();
    assert!(code.qr_svg.contains("<svg"));
    let serve = |times: usize| {
        for _ in 0..times {
            let (stream, _) = listener.accept().unwrap();
            let _ = pc.serve(stream);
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

    // Another network: nothing is dialled.
    let nowhere = |pc: &Pc| Pc {
        key: pc.key,
        addrs: Vec::new(),
    };
    assert!(!phone.sync(nowhere).unwrap());

    pc.remove_device(&pc.view().unwrap().devices[0].key)
        .unwrap();
    assert!(pc.view().unwrap().devices.is_empty());
    std::thread::scope(|s| {
        s.spawn(|| serve(1));
        assert!(phone.sync(everything).is_err());
    });
}
