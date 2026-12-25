//! Stops traffic through the Underpass VPN from being counted twice.
//!
//! Each app's bytes are counted at its own socket, with the real remote address.
//! The same bytes then leave again, encrypted, from Underpass's helper, which is
//! counted too. Only what the helper moved beyond what the apps did (the cost of
//! encrypting, and its own traffic) is kept.
//!
//! The two sides of one transfer do not land in the same batch, so unmatched
//! bytes of either side wait [`CARRY_MS`] for the other. App bytes that wait
//! longer are forgotten, so that traffic which never went through the tunnel
//! can't hide the helper's later on. Helper bytes that wait longer are reported.

use std::{collections::VecDeque, net::IpAddr};

use lastgig_helper_proto::home_ranges;

use crate::Record;

/// The program that sends the tunnel's traffic.
pub const ENGINE: &str = "/usr/local/lib/underpass/underpass-helper";
const ENGINE_NAME: &str = "Underpass";
const CARRY_MS: u64 = 3_000;
/// About what socket buffers can hold between an app and the helper.
const MOST_APP_BYTES: u64 = 16 << 20;

/// One direction's bytes that the other side has not matched yet.
#[derive(Debug, Default)]
struct Carry {
    /// (when seen, bytes) the apps moved.
    apps: VecDeque<(u64, u64)>,
    /// (when seen, the helper's record, bytes still unmatched).
    engine: VecDeque<(u64, Record, u64)>,
}

impl Carry {
    fn match_up(&mut self) {
        while let (Some(app), Some(engine)) = (self.apps.front_mut(), self.engine.front_mut()) {
            let both = app.1.min(engine.2);
            app.1 -= both;
            engine.2 -= both;
            if app.1 == 0 {
                self.apps.pop_front();
            }
            if engine.2 == 0 {
                self.engine.pop_front();
            }
        }
    }

    /// Drops what has waited too long, and returns the helper's part of it.
    fn expire(&mut self, now_ms: u64, all: bool) -> Vec<(Record, u64)> {
        let old = |at: u64| all || now_ms.saturating_sub(at) > CARRY_MS;
        while self.apps.front().is_some_and(|a| old(a.0)) {
            self.apps.pop_front();
        }
        let mut out = Vec::new();
        while self.engine.front().is_some_and(|e| old(e.0)) {
            out.extend(self.engine.pop_front().map(|(_, r, bytes)| (r, bytes)));
        }
        out
    }

    fn limit(&mut self) {
        let mut total: u64 = self.apps.iter().map(|a| a.1).sum();
        while total > MOST_APP_BYTES {
            let Some(first) = self.apps.front_mut() else {
                break;
            };
            let cut = first.1.min(total - MOST_APP_BYTES);
            first.1 -= cut;
            total -= cut;
            if first.1 == 0 {
                self.apps.pop_front();
            }
        }
    }
}

#[derive(Debug, Default)]
pub struct Tunnel {
    up: Carry,
    down: Carry,
    was_on: bool,
}

/// Whether the address is out on the internet, as far as the helper can tell.
fn internet(ip: IpAddr) -> bool {
    // An address as a number at the top of 128 bits, and whether it is IPv4.
    let bits = |ip: IpAddr| match ip {
        IpAddr::V4(ip) => (u128::from(u32::from(ip)) << 96, true),
        IpAddr::V6(ip) => (u128::from(ip), false),
    };
    let (ip, v4) = bits(ip.to_canonical());
    !home_ranges(&[]).into_iter().any(|(net, len)| {
        let (net, net_v4) = bits(net);
        net_v4 == v4 && (net ^ ip) >> (128 - u32::from(len)) == 0
    })
}

fn report(out: &mut Vec<Record>, mut record: Record, up: u64, down: u64) {
    let same = out
        .iter_mut()
        .find(|r| r.app_id == ENGINE && r.remote == record.remote);
    match same {
        Some(r) => {
            r.bytes_up += up;
            r.bytes_down += down;
        }
        None => {
            record.app_name = ENGINE_NAME.into();
            record.bytes_up = up;
            record.bytes_down = down;
            out.push(record);
        }
    }
}

impl Tunnel {
    /// Takes one batch and returns what to count. Call it for every batch, empty
    /// ones too. `now_ms` is from a clock that only goes forward, and `on` says
    /// whether the tunnel's interface exists.
    pub fn apply(&mut self, now_ms: u64, on: bool, records: Vec<Record>) -> Vec<Record> {
        // The batch in which the tunnel went can still hold its traffic.
        let active = on || self.was_on;
        self.was_on = on;
        let mut out = Vec::new();
        for r in self.up.expire(now_ms, false) {
            report(&mut out, r.0, r.1, 0);
        }
        for r in self.down.expire(now_ms, false) {
            report(&mut out, r.0, 0, r.1);
        }
        for record in records {
            if !active || !internet(record.remote) {
                out.push(record);
            } else if record.app_id == ENGINE {
                if record.bytes_up > 0 {
                    let bytes = record.bytes_up;
                    self.up.engine.push_back((now_ms, record.clone(), bytes));
                }
                if record.bytes_down > 0 {
                    let bytes = record.bytes_down;
                    self.down.engine.push_back((now_ms, record, bytes));
                }
            } else {
                if record.bytes_up > 0 {
                    self.up.apps.push_back((now_ms, record.bytes_up));
                }
                if record.bytes_down > 0 {
                    self.down.apps.push_back((now_ms, record.bytes_down));
                }
                out.push(record);
            }
        }
        for carry in [&mut self.up, &mut self.down] {
            carry.match_up();
            carry.limit();
        }
        if !on {
            // Nothing more is coming to match.
            for r in self.up.expire(now_ms, true) {
                report(&mut out, r.0, r.1, 0);
            }
            for r in self.down.expire(now_ms, true) {
                report(&mut out, r.0, 0, r.1);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SERVER: &str = "203.0.113.5";

    fn rec(app: &str, remote: &str, up: u64, down: u64) -> Record {
        Record {
            unix_ms: 0,
            app_id: app.into(),
            app_name: app.into(),
            remote: remote.parse().unwrap(),
            bytes_up: up,
            bytes_down: down,
        }
    }

    fn app(up: u64, down: u64) -> Record {
        rec("/usr/bin/app", "8.8.8.8", up, down)
    }

    fn engine(up: u64, down: u64) -> Record {
        rec(ENGINE, SERVER, up, down)
    }

    /// The (up, down) reported for the helper.
    fn extra(out: &[Record]) -> (u64, u64) {
        out.iter()
            .filter(|r| r.app_id == ENGINE)
            .fold((0, 0), |s, r| (s.0 + r.bytes_up, s.1 + r.bytes_down))
    }

    #[test]
    fn only_the_excess_is_kept_per_direction() {
        let mut t = Tunnel::default();
        let out = t.apply(0, true, vec![app(100, 1000), engine(110, 1050)]);
        assert_eq!(out, [app(100, 1000)]);
        let out = t.apply(CARRY_MS + 1, true, Vec::new());
        assert_eq!(extra(&out), (10, 50));
        assert_eq!(out[0].app_name, "Underpass");
    }

    #[test]
    fn either_side_may_come_first() {
        let mut t = Tunnel::default();
        assert!(t.apply(0, true, vec![engine(0, 500)]).is_empty());
        assert_eq!(t.apply(1000, true, vec![app(500, 0)]), [app(500, 0)]);
        t.apply(2000, true, vec![app(0, 500), engine(520, 0)]);
        assert_eq!(extra(&t.apply(9000, true, Vec::new())), (20, 0));
    }

    #[test]
    fn old_app_bytes_do_not_hide_the_helper() {
        let mut t = Tunnel::default();
        t.apply(0, true, vec![app(0, 1000)]);
        t.apply(CARRY_MS + 1, true, vec![engine(0, 300)]);
        assert_eq!(
            extra(&t.apply(2 * CARRY_MS + 2, true, Vec::new())),
            (0, 300)
        );
    }

    #[test]
    fn app_bytes_waiting_are_limited() {
        let mut t = Tunnel::default();
        t.apply(0, true, vec![app(0, 3 * MOST_APP_BYTES)]);
        t.apply(200, true, vec![engine(0, MOST_APP_BYTES + 7)]);
        assert_eq!(extra(&t.apply(9000, true, Vec::new())), (0, 7));
    }

    #[test]
    fn local_traffic_is_left_alone() {
        let mut t = Tunnel::default();
        let dns = rec("/usr/lib/systemd/systemd-resolved", "172.19.0.2", 40, 90);
        let lan = rec(ENGINE, "192.168.1.1", 5, 5);
        let out = t.apply(0, true, vec![dns.clone(), lan.clone(), engine(40, 90)]);
        assert_eq!(out, [dns, lan]);
        assert_eq!(extra(&t.apply(9000, true, Vec::new())), (40, 90));
    }

    #[test]
    fn without_the_tunnel_nothing_changes() {
        let mut t = Tunnel::default();
        let batch = vec![app(10, 10), engine(10, 10)];
        assert_eq!(t.apply(0, false, batch.clone()), batch);
        // Another program of the same name is not the helper.
        let other = rec("/tmp/underpass-helper", SERVER, 1, 1);
        assert_eq!(t.apply(1, true, vec![other.clone()]), [other]);
    }

    #[test]
    fn disconnecting_reports_what_waits() {
        let mut t = Tunnel::default();
        t.apply(0, true, vec![engine(70, 0)]);
        assert_eq!(extra(&t.apply(200, false, Vec::new())), (70, 0));
        assert!(t.apply(400, false, Vec::new()).is_empty());
    }

    #[test]
    fn internet_addresses() {
        assert!(internet("8.8.8.8".parse().unwrap()));
        assert!(internet("2001:db8::1".parse().unwrap()));
        for home in [
            "172.19.0.2",
            "127.0.0.1",
            "::1",
            "::ffff:10.0.0.1",
            "fe80::1",
        ] {
            assert!(!internet(home.parse().unwrap()), "{home}");
        }
    }
}
