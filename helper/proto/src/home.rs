use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// The address ranges a paused program may still talk to, as (network, prefix
/// length). The fixed ones match `lastgig_core::classify`; `locals` are this
/// computer's addresses with their on-link prefix lengths, which add its own
/// addresses and a public IPv6 network it sits in.
pub fn home_ranges(locals: &[(IpAddr, u8)]) -> Vec<(IpAddr, u8)> {
    let v4 = |a, b, c, d, len| (IpAddr::V4(Ipv4Addr::new(a, b, c, d)), len);
    let v6 = |first: u16, len| (IpAddr::V6(Ipv6Addr::new(first, 0, 0, 0, 0, 0, 0, 0)), len);
    let home4 = [
        v4(0, 0, 0, 0, 8),
        v4(10, 0, 0, 0, 8),
        v4(100, 64, 0, 0, 10),
        v4(127, 0, 0, 0, 8),
        v4(169, 254, 0, 0, 16),
        v4(172, 16, 0, 0, 12),
        v4(192, 168, 0, 0, 16),
        v4(224, 0, 0, 0, 4),
        v4(255, 255, 255, 255, 32),
    ];
    let mut ranges = home4.to_vec();
    ranges.extend([
        (IpAddr::V6(Ipv6Addr::UNSPECIFIED), 128),
        (IpAddr::V6(Ipv6Addr::LOCALHOST), 128),
        v6(0xfc00, 7),
        v6(0xfe80, 9),
        v6(0xff00, 8),
    ]);
    // The same IPv4 ranges written the NAT64 way (64:ff9b::/96).
    for (ip, len) in home4 {
        if let IpAddr::V4(ip) = ip {
            let [a, b, c, d] = ip.octets();
            let [hi, lo] = [u16::from_be_bytes([a, b]), u16::from_be_bytes([c, d])];
            let nat = Ipv6Addr::new(0x64, 0xff9b, 0, 0, 0, 0, hi, lo);
            ranges.push((IpAddr::V6(nat), 96 + len));
        }
    }
    for &(ip, len) in locals {
        match ip.to_canonical() {
            ip @ IpAddr::V4(_) => ranges.push((ip, 32)),
            IpAddr::V6(ip) => {
                ranges.push((IpAddr::V6(ip), 128));
                // Global unicast only, and never wider than a /48.
                if ip.segments()[0] & 0xe000 == 0x2000 && (48..=64).contains(&len) {
                    let mask = u128::MAX << (128 - u32::from(len));
                    ranges.push((IpAddr::V6(Ipv6Addr::from(u128::from(ip) & mask)), len));
                }
            }
        }
    }
    ranges.sort_unstable();
    ranges.dedup();
    ranges
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(ranges: &[(IpAddr, u8)], ip: &str) -> bool {
        let ip: IpAddr = ip.parse().unwrap();
        ranges.iter().any(|&(net, len)| {
            let (a, b, width) = match (net, ip) {
                (IpAddr::V4(n), IpAddr::V4(i)) => (u32::from(n).into(), u32::from(i).into(), 32u32),
                (IpAddr::V6(n), IpAddr::V6(i)) => (u128::from(n), u128::from(i), 128),
                _ => return false,
            };
            (a ^ b) >> (width - u32::from(len)) == 0
        })
    }

    #[test]
    fn home_and_internet() {
        let r = home_ranges(&[
            ("2001:db8:1:2::5".parse().unwrap(), 64),
            ("203.0.113.9".parse().unwrap(), 24),
            ("2001:db8:9::1".parse().unwrap(), 0),
        ]);
        for ip in [
            "127.0.0.53",
            "192.168.1.1",
            "172.31.255.255",
            "100.127.0.1",
            "::1",
            "fe80::1",
            "fd00::1",
            "ff02::fb",
            "203.0.113.9",
            "2001:db8:1:2::99",
            "64:ff9b::c0a8:101",
        ] {
            assert!(home(&r, ip), "{ip} should be home");
        }
        for ip in [
            "8.8.8.8",
            "172.32.0.1",
            "203.0.113.10",
            "2606:4700::1111",
            "2001:db8:1:3::1",
            "2001:db8:9::2",
            "64:ff9b::808:808",
        ] {
            assert!(!home(&r, ip), "{ip} should be internet");
        }
        assert!(r.iter().all(|&(_, len)| len > 0));
    }
}
