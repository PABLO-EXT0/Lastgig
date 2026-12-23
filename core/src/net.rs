//! Home network or internet, judged by the remote address.

use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    Home,
    Internet,
}

/// An address range that is also home, such as the router's public IPv6 prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Network {
    pub addr: IpAddr,
    pub prefix_len: u8,
}

impl Network {
    pub fn contains(&self, ip: IpAddr) -> bool {
        let (net, ip, width) = match (self.addr, ip.to_canonical()) {
            (IpAddr::V4(n), IpAddr::V4(i)) => {
                (u128::from(u32::from(n)), u128::from(u32::from(i)), 32)
            }
            (IpAddr::V6(n), IpAddr::V6(i)) => (u128::from(n), u128::from(i), 128),
            _ => return false,
        };
        // A zero length would make the whole internet home.
        let len = u32::from(self.prefix_len).min(width);
        len > 0 && (net ^ ip) >> (width - len) == 0
    }
}

/// Private, shared (100.64/10), link-local, loopback, multicast, broadcast and
/// IPv6 unique-local addresses are home. Everything else is internet.
pub fn classify(ip: IpAddr) -> Place {
    let home = match ip.to_canonical() {
        IpAddr::V4(v4) => home_v4(v4),
        IpAddr::V6(v6) => {
            let s = v6.segments();
            // NAT64 (64:ff9b::/96) carries the real IPv4 address at the end.
            if s[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
                let [.., a, b, c, d] = v6.octets();
                home_v4(Ipv4Addr::new(a, b, c, d))
            } else {
                v6.is_loopback()
                    || v6.is_unspecified()
                    || v6.is_multicast()
                    || s[0] & 0xfe00 == 0xfc00 // unique local
                    || s[0] & 0xff80 == 0xfe80 // link-local and old site-local
            }
        }
    };
    if home {
        Place::Home
    } else {
        Place::Internet
    }
}

fn home_v4(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_multicast()
        || ip.is_broadcast()
        || a == 0
        || (a == 100 && (64..128).contains(&b))
}
