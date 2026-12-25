use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use lastgig_link::{
    pair, sync, Error, Event, Host, Identity, PairingCode, Pc, Snapshot, Usage, MAX_MESSAGE,
};

const MINUTE: Duration = Duration::from_secs(60);

fn host() -> Arc<Host> {
    Arc::new(Host::new(Identity::generate().unwrap(), Vec::new()))
}

fn totals(app: &str, internet: u64) -> Snapshot {
    Snapshot {
        measured_until: 1_800_000_000,
        entries: vec![Usage {
            day: 20_000,
            app: app.into(),
            name: String::new(),
            home: 7,
            internet,
        }],
        with_phone: Vec::new(),
        plan: None,
    }
}

/// Handles the next `n` connections and reports what each did.
fn serve(
    host: &Arc<Host>,
    n: usize,
    ours: Snapshot,
) -> (SocketAddr, JoinHandle<Vec<Result<Event, Error>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let host = host.clone();
    let thread = thread::spawn(move || {
        (0..n)
            .map(|_| host.handle(listener.accept().unwrap().0, || Ok(ours.clone())))
            .collect()
    });
    (addr, thread)
}

fn paired(host: &Arc<Host>) -> (Identity, Pc) {
    let phone = Identity::generate().unwrap();
    let (addr, server) = serve(host, 1, Snapshot::default());
    let code = host.offer_pairing(vec![addr], MINUTE).unwrap();
    let pc = pair(&phone, &code, "Pixel").unwrap();
    assert!(matches!(server.join().unwrap()[0], Ok(Event::Paired(_))));
    (phone, pc)
}

#[test]
fn pairs_through_the_qr_text_then_syncs_both_ways() {
    let host = host();
    let phone = Identity::generate().unwrap();
    let (addr, server) = serve(&host, 3, totals("firefox", 100));

    let text = host.offer_pairing(vec![addr], MINUTE).unwrap().to_string();
    let code: PairingCode = text.parse().unwrap();
    let pc = pair(&phone, &code, "Pix\nel").unwrap();
    for _ in 0..2 {
        let theirs = sync(&phone, &pc, &totals("camera", 5)).unwrap();
        assert_eq!(theirs, totals("firefox", 100));
    }

    let events = server.join().unwrap();
    assert!(matches!(&events[0], Ok(Event::Paired(p)) if p.name == "Pixel"));
    for event in &events[1..] {
        let Ok(Event::Synced { peer, theirs }) = event else {
            panic!("{event:?}");
        };
        assert_eq!(peer.key, phone.public_key());
        assert_eq!(*theirs, totals("camera", 5));
    }
}

#[test]
fn stored_keys_and_peers_still_work_after_a_restart() {
    let identity = Identity::generate().unwrap();
    let first = Arc::new(Host::new(identity.clone(), Vec::new()));
    let (phone, mut pc) = paired(&first);

    let restored = Identity::from_bytes(&identity.private_bytes()).unwrap();
    let peers = serde_json::from_str(&serde_json::to_string(&first.peers()).unwrap()).unwrap();
    let second = Arc::new(Host::new(restored, peers));
    let (addr, server) = serve(&second, 1, Snapshot::default());
    pc.addrs = vec![addr];
    sync(&phone, &pc, &Snapshot::default()).unwrap();
    assert!(server.join().unwrap()[0].is_ok());
}

#[test]
fn an_unpaired_phone_gets_nothing() {
    let host = host();
    let (_, mut pc) = paired(&host);
    let (addr, server) = serve(&host, 1, totals("secret", 1));
    pc.addrs = vec![addr];
    let stranger = Identity::generate().unwrap();
    let result = sync(&stranger, &pc, &Snapshot::default());
    assert!(matches!(result, Err(Error::Refused)), "{result:?}");
    assert!(matches!(server.join().unwrap()[0], Err(Error::UnknownPeer)));
}

#[test]
fn a_forgotten_phone_is_refused() {
    let host = host();
    let (phone, mut pc) = paired(&host);
    assert!(host.forget(&phone.public_key()));
    let (addr, server) = serve(&host, 1, Snapshot::default());
    pc.addrs = vec![addr];
    assert!(sync(&phone, &pc, &Snapshot::default()).is_err());
    assert!(matches!(server.join().unwrap()[0], Err(Error::UnknownPeer)));
}

#[test]
fn an_impostor_pc_with_another_key_gets_no_totals() {
    let real = host();
    let (phone, mut pc) = paired(&real);
    // It even lists the phone as paired, but has its own key.
    let impostor = Arc::new(Host::new(Identity::generate().unwrap(), real.peers()));
    let (addr, server) = serve(&impostor, 1, Snapshot::default());
    pc.addrs = vec![addr];
    assert!(sync(&phone, &pc, &totals("secret", 1)).is_err());
    assert!(matches!(server.join().unwrap()[0], Err(Error::Noise(_))));
}

#[test]
fn a_guessed_secret_or_wrong_pc_key_does_not_pair() {
    let host = host();
    let other = host_code_key();
    let (addr, server) = serve(&host, 3, Snapshot::default());
    let code = host.offer_pairing(vec![addr], MINUTE).unwrap().to_string();
    let parts: Vec<&str> = code.splitn(5, ':').collect();
    let with = |key: &str, secret: &str| -> PairingCode {
        format!("lastgig-pair:1:{key}:{secret}:{}", parts[4])
            .parse()
            .unwrap()
    };
    let phone = Identity::generate().unwrap();

    assert!(pair(&phone, &with(parts[2], &"0".repeat(64)), "guess").is_err());
    assert!(pair(&phone, &with(&other, parts[3]), "wrong key").is_err());
    assert!(host.peers().is_empty());
    // A failed try does not use the code up.
    pair(&phone, &code.parse().unwrap(), "Pixel").unwrap();

    let events = server.join().unwrap();
    assert!(matches!(events[0], Err(Error::Noise(_))));
    assert!(matches!(events[1], Err(Error::Noise(_))));
    assert_eq!(host.peers().len(), 1);
}

fn host_code_key() -> String {
    let code = host()
        .offer_pairing(vec!["127.0.0.1:1".parse().unwrap()], MINUTE)
        .unwrap()
        .to_string();
    code.split(':').nth(2).unwrap().to_owned()
}

#[test]
fn a_used_code_is_refused() {
    let host = host();
    let (addr, server) = serve(&host, 2, Snapshot::default());
    let code = host.offer_pairing(vec![addr], MINUTE).unwrap();
    pair(&Identity::generate().unwrap(), &code, "first").unwrap();
    let again = pair(&Identity::generate().unwrap(), &code, "second");
    assert!(matches!(again, Err(Error::Refused)), "{again:?}");
    assert!(matches!(
        server.join().unwrap()[1],
        Err(Error::NoPairingCode)
    ));
    assert_eq!(host.peers().len(), 1);
}

#[test]
fn an_expired_cancelled_or_replaced_code_is_refused() {
    let host = host();
    let phone = Identity::generate().unwrap();
    let (addr, server) = serve(&host, 3, Snapshot::default());

    let expired = host.offer_pairing(vec![addr], Duration::ZERO).unwrap();
    assert!(pair(&phone, &expired, "late").is_err());

    let cancelled = host.offer_pairing(vec![addr], MINUTE).unwrap();
    host.cancel_pairing();
    assert!(pair(&phone, &cancelled, "cancelled").is_err());

    let replaced = host.offer_pairing(vec![addr], MINUTE).unwrap();
    host.offer_pairing(vec![addr], MINUTE).unwrap();
    assert!(pair(&phone, &replaced, "old").is_err());

    server.join().unwrap();
    assert!(host.peers().is_empty());
}

#[test]
fn the_phone_never_dials_outside_the_home_network() {
    let phone = Identity::generate().unwrap();
    let pc = Pc {
        key: [1; 32],
        addrs: vec!["8.8.8.8:443".parse().unwrap()],
    };
    assert!(matches!(
        sync(&phone, &pc, &Snapshot::default()),
        Err(Error::NotHome)
    ));
}

#[test]
fn oversized_totals_and_codes_are_refused() {
    let phone = Identity::generate().unwrap();
    let pc = Pc {
        key: [1; 32],
        addrs: vec!["127.0.0.1:1".parse().unwrap()],
    };
    let long_name = totals(&"a".repeat(257), 1);
    assert!(matches!(sync(&phone, &pc, &long_name), Err(Error::TooBig)));
    assert!("x".repeat(MAX_MESSAGE).parse::<PairingCode>().is_err());
}

#[test]
fn rubbish_and_oversized_frames_end_the_connection() {
    let host = host();
    let (addr, server) = serve(&host, 2, totals("secret", 1));
    for bytes in [&[9u8][..], &[2, 0xff, 0xff]] {
        let mut stream = TcpStream::connect(addr).unwrap();
        stream.write_all(bytes).unwrap();
        let mut reply = Vec::new();
        let _ = stream.read_to_end(&mut reply);
        assert!(reply.is_empty());
    }
    let events = server.join().unwrap();
    assert!(matches!(events[0], Err(Error::Malformed)));
    assert!(matches!(events[1], Err(Error::TooBig)));
}
