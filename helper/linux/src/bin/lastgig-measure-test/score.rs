//! Compares what was measured with what is known to have moved.

use std::net::IpAddr;

use lastgig_helper_linux::Record;

/// How far off a measured amount may be.
pub const LIMIT: f64 = 0.03;

/// Home network and this computer, as opposed to the internet.
pub fn is_local(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(a) => {
            a.is_private()
                || a.is_loopback()
                || a.is_link_local()
                || a.is_multicast()
                || a.is_broadcast()
        }
        IpAddr::V6(a) => {
            a.is_loopback() || a.is_multicast() || a.is_unique_local() || a.is_unicast_link_local()
        }
    }
}

/// One transfer as seen from one program.
pub struct Check {
    pub name: &'static str,
    pub app: String,
    pub remote: IpAddr,
    /// Known bytes, or `None` if not known for that direction.
    pub up: Option<u64>,
    pub down: Option<u64>,
}

pub struct Score {
    pub pass: bool,
    pub lines: Vec<String>,
}

fn mark(pass: bool) -> &'static str {
    if pass {
        "PASS"
    } else {
        "FAIL"
    }
}

pub fn score(check: &Check, records: &[Record]) -> Score {
    let mine: Vec<&Record> = records.iter().filter(|r| r.app_id == check.app).collect();
    let at_remote = |r: &&&Record| r.remote == check.remote;
    let up: u64 = mine.iter().filter(at_remote).map(|r| r.bytes_up).sum();
    let down: u64 = mine.iter().filter(at_remote).map(|r| r.bytes_down).sum();
    let all: u64 = mine.iter().map(|r| r.bytes_up + r.bytes_down).sum();

    let app_ok = !mine.is_empty();
    // Nearly everything the program moved must be under the address it used.
    let remote_ok = app_ok && (up + down) as f64 >= all as f64 * (1.0 - LIMIT);
    let kind = if is_local(check.remote) {
        "local"
    } else {
        "internet"
    };
    let mut lines = vec![
        format!("  app     {}  {}", mark(app_ok), check.app),
        format!("  remote  {}  {} ({kind})", mark(remote_ok), check.remote),
    ];
    let mut pass = app_ok && remote_ok;

    let largest = check.up.unwrap_or(0).max(check.down.unwrap_or(0));
    for (column, expected, measured) in [("up", check.up, up), ("down", check.down, down)] {
        let Some(expected) = expected else {
            lines.push(format!(
                "  {column:<7} ----  measured {measured}, not checked"
            ));
            continue;
        };
        // A direction that should be empty is judged against the other one.
        let base = if expected == 0 { largest } else { expected };
        let error = (measured as f64 - expected as f64) / base.max(1) as f64;
        let ok = app_ok && error.abs() <= LIMIT;
        pass &= ok;
        lines.push(format!(
            "  {column:<7} {}  expected {expected}, measured {measured}, error {:+.3}%",
            mark(ok),
            error * 100.0
        ));
    }
    Score { pass, lines }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(app: &str, remote: &str, up: u64, down: u64) -> Record {
        Record {
            unix_ms: 0,
            app_id: app.into(),
            app_name: app.into(),
            remote: remote.parse().unwrap(),
            bytes_up: up,
            bytes_down: down,
        }
    }

    fn check() -> Check {
        Check {
            name: "t",
            app: "/a".into(),
            remote: "10.0.0.1".parse().unwrap(),
            up: Some(0),
            down: Some(1000),
        }
    }

    #[test]
    fn within_the_limit() {
        let records = [
            record("/a", "10.0.0.1", 0, 500),
            record("/a", "10.0.0.1", 0, 530),
            record("/b", "10.0.0.1", 0, 9000),
        ];
        assert!(score(&check(), &records).pass);
    }

    #[test]
    fn too_far_off_wrong_app_or_wrong_address() {
        for r in [
            record("/a", "10.0.0.1", 0, 1031),
            record("/a", "10.0.0.1", 31, 1000),
            record("/b", "10.0.0.1", 0, 1000),
            record("/a", "10.0.0.2", 0, 1000),
        ] {
            assert!(!score(&check(), &[r]).pass);
        }
    }

    #[test]
    fn local_and_internet() {
        for a in [
            "127.0.0.1",
            "192.168.1.1",
            "fe80::1",
            "fd00::1",
            "::ffff:10.1.1.1",
        ] {
            assert!(is_local(a.parse().unwrap()), "{a}");
        }
        for a in ["1.1.1.1", "2606:4700::1111", "100.64.0.1"] {
            assert!(!is_local(a.parse().unwrap()), "{a}");
        }
    }
}
