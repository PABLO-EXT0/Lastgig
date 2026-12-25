//! The Linux helper: the service with admin rights that measures and pauses.
//!
//! Code that only builds on Linux goes behind `#[cfg(target_os = "linux")]`,
//! because the workspace is also tested on Windows.

use std::{
    collections::HashMap,
    hash::Hash,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use serde::{Deserialize, Serialize};

#[cfg(target_os = "linux")]
mod monitor;
#[cfg(target_os = "linux")]
pub use monitor::Monitor;
#[cfg(target_os = "linux")]
mod pause;
#[cfg(target_os = "linux")]
pub use pause::Pauser;
#[cfg(target_os = "linux")]
pub mod service;
mod tunnel;
pub use tunnel::{Tunnel, ENGINE};

/// Bytes one app moved to or from one address since the previous record.
///
/// These are socket payload bytes. Packet headers and retransmissions, which a
/// provider also counts, are not included.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    /// When the bytes were read out of the kernel, in milliseconds since 1970.
    pub unix_ms: u64,
    /// Path of the executable. Only the process name if the process was gone
    /// before its path could be read.
    pub app_id: String,
    pub app_name: String,
    pub remote: IpAddr,
    pub bytes_up: u64,
    pub bytes_down: u64,
}

/// Turns the kernel's address family and bytes into an address. An IPv4 address
/// written the IPv6 way (`::ffff:a.b.c.d`) comes out as IPv4.
pub fn address(family: u16, bytes: [u8; 16]) -> Option<IpAddr> {
    match family {
        2 => Some(Ipv4Addr::new(bytes[0], bytes[1], bytes[2], bytes[3]).into()),
        10 => Some(IpAddr::from(Ipv6Addr::from(bytes)).to_canonical()),
        _ => None,
    }
}

/// Turns ever-growing totals into the amounts added since the last look.
#[derive(Debug)]
pub struct Deltas<K>(HashMap<K, (u64, u64)>);

impl<K: Eq + Hash> Default for Deltas<K> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl<K: Eq + Hash> Deltas<K> {
    /// The (up, down) added for `key`, or `None` if nothing was. A total that
    /// went down means the kernel dropped the entry and started it again.
    pub fn take(&mut self, key: K, up: u64, down: u64) -> Option<(u64, u64)> {
        let (old_up, old_down) = self.0.insert(key, (up, down)).unwrap_or_default();
        let (old_up, old_down) = if up < old_up || down < old_down {
            (0, 0)
        } else {
            (old_up, old_down)
        };
        let added = (up - old_up, down - old_down);
        (added != (0, 0)).then_some(added)
    }

    /// Forgets keys that the kernel no longer holds.
    pub fn retain(&mut self, keep: impl Fn(&K) -> bool) {
        self.0.retain(|k, _| keep(k));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        let mut b = [0u8; 16];
        b[..4].copy_from_slice(&[192, 168, 1, 7]);
        assert_eq!(address(2, b), Some("192.168.1.7".parse().unwrap()));
        let mapped = "::ffff:10.0.0.1".parse::<Ipv6Addr>().unwrap().octets();
        assert_eq!(address(10, mapped), Some("10.0.0.1".parse().unwrap()));
        let v6 = "2001:db8::1".parse::<Ipv6Addr>().unwrap().octets();
        assert_eq!(address(10, v6), Some("2001:db8::1".parse().unwrap()));
        assert_eq!(address(1, b), None);
    }

    #[test]
    fn deltas() {
        let mut d = Deltas::default();
        assert_eq!(d.take(1, 10, 0), Some((10, 0)));
        assert_eq!(d.take(1, 10, 0), None);
        assert_eq!(d.take(1, 15, 7), Some((5, 7)));
        // Started again from zero.
        assert_eq!(d.take(1, 3, 0), Some((3, 0)));
        d.retain(|_| false);
        assert_eq!(d.take(1, 3, 0), Some((3, 0)));
    }
}
