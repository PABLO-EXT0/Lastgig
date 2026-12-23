use std::net::IpAddr;

/// Whether an address belongs to a home network: private, link-local or this
/// computer. Carrier-grade NAT (100.64.0.0/10) does not count.
///
/// This cannot tell a home network from another private one, such as a work
/// VPN or a café. The keys are what keep strangers out.
pub fn is_home_addr(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v4) => v4.is_private() || v4.is_link_local() || v4.is_loopback(),
        IpAddr::V6(v6) => v6.is_loopback() || v6.is_unique_local() || v6.is_unicast_link_local(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_home_ranges_pass() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.0.9",
            "169.254.1.1",
            "::1",
            "fe80::1",
            "fd12:3456::1",
            "::ffff:192.168.1.2",
        ] {
            assert!(is_home_addr(ip.parse().unwrap()), "{ip}");
        }
        for ip in [
            "8.8.8.8",
            "172.32.0.1",
            "172.15.0.1",
            "192.169.0.1",
            "100.64.0.1",
            "0.0.0.0",
            "224.0.0.1",
            "255.255.255.255",
            "2001:db8::1",
            "2606:4700::1111",
            "::",
            "::ffff:8.8.8.8",
        ] {
            assert!(!is_home_addr(ip.parse().unwrap()), "{ip}");
        }
    }
}
