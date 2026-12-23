//! This device's place on the home network.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use if_addrs::{IfAddr, Interface};
use lastgig_link::is_home_addr;

/// Interfaces that are not the home Wi-Fi or cable: mobile data, VPNs and
/// virtual machines.
const NOT_HOME: [&str; 12] = [
    "lo", "rmnet", "ccmni", "tun", "tap", "wg", "ppp", "docker", "veth", "virbr", "br-", "clat",
];

fn home_interfaces() -> Vec<(Ipv4Addr, Ipv4Addr)> {
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|Interface { name, addr, .. }| {
            if NOT_HOME.iter().any(|p| name.starts_with(p)) {
                return None;
            }
            match addr {
                IfAddr::V4(v4) if is_home_addr(IpAddr::V4(v4.ip)) => Some((v4.ip, v4.netmask)),
                _ => None,
            }
        })
        .collect()
}

/// Where a phone can reach this computer, for the pairing code.
pub fn own_addrs(port: u16) -> Vec<SocketAddr> {
    home_interfaces()
        .into_iter()
        .take(8)
        .map(|(ip, _)| SocketAddr::new(IpAddr::V4(ip), port))
        .collect()
}

/// The PC's addresses that are on a network this phone is on right now, so
/// nothing is sent over mobile data, a VPN or to some other network's device.
pub fn on_this_network(addrs: &[SocketAddr]) -> Vec<SocketAddr> {
    let ours = home_interfaces();
    addrs
        .iter()
        .copied()
        .filter(|a| ours.iter().any(|&net| same_subnet(a.ip(), net)))
        .collect()
}

fn same_subnet(ip: IpAddr, (ours, mask): (Ipv4Addr, Ipv4Addr)) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let mask = u32::from(mask);
            mask != 0 && u32::from(ip) & mask == u32::from(ours) & mask
        }
        IpAddr::V6(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_same_subnet_counts() {
        let net = (
            "192.168.1.5".parse().unwrap(),
            "255.255.255.0".parse().unwrap(),
        );
        assert!(same_subnet("192.168.1.9".parse().unwrap(), net));
        assert!(!same_subnet("192.168.2.9".parse().unwrap(), net));
        assert!(!same_subnet("10.0.0.1".parse().unwrap(), net));
        let none = (net.0, Ipv4Addr::UNSPECIFIED);
        assert!(!same_subnet("8.8.8.8".parse().unwrap(), none));
    }
}
