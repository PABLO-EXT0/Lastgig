//! What the helper reports.

use std::collections::BTreeMap;
use std::net::IpAddr;

use serde::{Deserialize, Serialize};

/// Bytes one app exchanged with one address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub unix_ms: u64,
    /// Full path of the program, or `pid:N` when it could not be read
    /// (usually because the program had already exited).
    pub app_id: String,
    pub app_name: String,
    pub remote: IpAddr,
    pub bytes_up: u64,
    pub bytes_down: u64,
}

/// The file name of a Windows path without `.exe`.
pub fn app_name(path: &str) -> String {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let cut = file.len().saturating_sub(4);
    match file.get(cut..) {
        Some(ext) if cut > 0 && ext.eq_ignore_ascii_case(".exe") => file[..cut].to_string(),
        _ => file.to_string(),
    }
}

/// ETW gives one event per send or receive. This adds them up per second, app
/// and address.
pub fn per_second(records: impl IntoIterator<Item = Record>) -> Vec<Record> {
    let mut sums: BTreeMap<(u64, String, IpAddr), Record> = BTreeMap::new();
    for mut r in records {
        r.unix_ms -= r.unix_ms % 1000;
        sums.entry((r.unix_ms, r.app_id.clone(), r.remote))
            .and_modify(|sum| {
                sum.bytes_up += r.bytes_up;
                sum.bytes_down += r.bytes_down;
            })
            .or_insert(r);
    }
    sums.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(unix_ms: u64, app: &str, up: u64, down: u64) -> Record {
        Record {
            unix_ms,
            app_id: app.into(),
            app_name: app.into(),
            remote: "1.1.1.1".parse().unwrap(),
            bytes_up: up,
            bytes_down: down,
        }
    }

    #[test]
    fn names_from_paths() {
        assert_eq!(app_name(r"C:\Program Files\A\Fire Fox.EXE"), "Fire Fox");
        assert_eq!(app_name("System"), "System");
        assert_eq!(app_name(".exe"), ".exe");
        assert_eq!(app_name("pid:12"), "pid:12");
        assert_eq!(app_name("né€"), "né€");
    }

    #[test]
    fn adds_up_within_a_second() {
        let out = per_second([
            record(1000, "a", 1, 2),
            record(1999, "a", 10, 20),
            record(2000, "a", 100, 200),
            record(1500, "b", 5, 5),
        ]);
        assert_eq!(
            out,
            vec![
                record(1000, "a", 11, 22),
                record(1000, "b", 5, 5),
                record(2000, "a", 100, 200),
            ]
        );
    }
}
