//! Home network or internet, from the remote address.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// This computer's addresses, each with its on-link prefix length.
#[derive(Debug, Clone, Default)]
pub struct Locals(Vec<(IpAddr, u8)>);

impl Locals {
    pub fn new(addresses: Vec<(IpAddr, u8)>) -> Self {
        Self(addresses)
    }

    pub fn addresses(&self) -> impl Iterator<Item = IpAddr> + '_ {
        self.0.iter().map(|(ip, _)| *ip)
    }

    /// Each address with its prefix length.
    pub fn with_prefixes(&self) -> impl Iterator<Item = (IpAddr, u8)> + '_ {
        self.0.iter().copied()
    }

    /// One of this computer's own addresses, loopback included.
    pub fn is_own(&self, ip: IpAddr) -> bool {
        let ip = ip.to_canonical();
        ip.is_loopback() || self.addresses().any(|own| own == ip)
    }

    /// Traffic with this address does not pass through the provider: a private,
    /// link-local, multicast or own address, or a public IPv6 address in the
    /// same network as one of ours (at least a /48, so a short or missing
    /// prefix cannot swallow the internet).
    pub fn is_home(&self, ip: IpAddr) -> bool {
        let ip = ip.to_canonical();
        if self.is_own(ip) || ip.is_multicast() || ip.is_unspecified() {
            return true;
        }
        match ip {
            IpAddr::V4(v4) => is_private_v4(v4),
            IpAddr::V6(v6) => {
                is_private_v6(v6)
                    || self.0.iter().any(|(own, len)| match own {
                        IpAddr::V6(own) => (48..=64).contains(len) && same_prefix(*own, v6, *len),
                        IpAddr::V4(_) => false,
                    })
            }
        }
    }
}

fn is_private_v4(ip: Ipv4Addr) -> bool {
    ip.is_private() || ip.is_link_local() || ip.is_broadcast()
}

/// `fc00::/7` (unique local) and `fe80::/10` (link local).
fn is_private_v6(ip: Ipv6Addr) -> bool {
    let first = ip.segments()[0];
    first & 0xfe00 == 0xfc00 || first & 0xffc0 == 0xfe80
}

fn same_prefix(a: Ipv6Addr, b: Ipv6Addr, len: u8) -> bool {
    let shift = 128 - u32::from(len);
    u128::from(a) >> shift == u128::from(b) >> shift
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn home_and_internet() {
        let locals = Locals::new(vec![(ip("2001:db8:1:2::5"), 64), (ip("100.70.0.2"), 32)]);
        for home in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.0.9",
            "169.254.1.1",
            "224.0.0.251",
            "255.255.255.255",
            "100.70.0.2",
            "::1",
            "fe80::1",
            "fd12::1",
            "ff02::fb",
            "::ffff:192.168.0.9",
            "2001:db8:1:2::99",
        ] {
            assert!(locals.is_home(ip(home)), "{home} should be home");
        }
        for internet in [
            "8.8.8.8",
            "172.32.0.1",
            "100.64.0.1",
            "2606:4700::1111",
            "2001:db8:1:3::99",
            "::ffff:8.8.8.8",
        ] {
            assert!(
                !locals.is_home(ip(internet)),
                "{internet} should be internet"
            );
        }
    }
}
