//! The layout of the kernel's classic `TcpIp` and `UdpIp` events
//! (`TcpIp_TypeGroup1` and `TypeGroup3`, `UdpIp_TypeGroup1`).
//!
//! All of them start with: PID u32, size u32, daddr, saddr, dport, sport.
//! Addresses and ports are in network byte order.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use crate::addr::Locals;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Protocol {
    Tcp,
    Udp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Direction {
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetEvent {
    pub protocol: Protocol,
    pub direction: Direction,
    /// The process that owns the connection (from the event's data, not its
    /// header).
    pub pid: u32,
    pub size: u32,
    pub daddr: IpAddr,
    pub saddr: IpAddr,
    pub dport: u16,
    pub sport: u16,
}

impl NetEvent {
    /// The far end: whichever address is not this computer's. When that does
    /// not decide it (both or neither are ours), `daddr`.
    pub fn remote(&self, locals: &Locals) -> IpAddr {
        if locals.is_own(self.daddr) && !locals.is_own(self.saddr) {
            self.saddr
        } else {
            self.daddr
        }
    }
}

/// Reads one event. `opcode` 10/11 are IPv4 send/receive, 26/27 IPv6. Other
/// opcodes (connect, retransmit, ...) and short data give `None`.
pub fn parse(protocol: Protocol, opcode: u8, data: &[u8]) -> Option<NetEvent> {
    let (direction, v6) = match opcode {
        10 => (Direction::Up, false),
        11 => (Direction::Down, false),
        26 => (Direction::Up, true),
        27 => (Direction::Down, true),
        _ => return None,
    };
    let width = if v6 { 16 } else { 4 };
    let ports = 8 + 2 * width;
    if data.len() < ports + 4 {
        return None;
    }
    let ip = |at: usize| -> Option<IpAddr> {
        let bytes = data.get(at..at + width)?;
        Some(if v6 {
            IpAddr::V6(Ipv6Addr::from(<[u8; 16]>::try_from(bytes).ok()?))
        } else {
            IpAddr::V4(Ipv4Addr::from(<[u8; 4]>::try_from(bytes).ok()?))
        })
    };
    let u32_at = |at: usize| Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?));
    let port = |at: usize| Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?));
    Some(NetEvent {
        protocol,
        direction,
        pid: u32_at(0)?,
        size: u32_at(4)?,
        daddr: ip(8)?,
        saddr: ip(8 + width)?,
        dport: port(ports)?,
        sport: port(ports + 2)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(pid: u32, size: u32, daddr: &[u8], saddr: &[u8], tail: usize) -> Vec<u8> {
        let mut d = Vec::new();
        d.extend(pid.to_le_bytes());
        d.extend(size.to_le_bytes());
        d.extend(daddr);
        d.extend(saddr);
        d.extend(443u16.to_be_bytes());
        d.extend(50000u16.to_be_bytes());
        d.extend(vec![0; tail]);
        d
    }

    #[test]
    fn reads_ipv4() {
        let d = data(1234, 1460, &[93, 184, 216, 34], &[192, 168, 1, 5], 16);
        let e = parse(Protocol::Tcp, 11, &d).unwrap();
        assert_eq!(e.direction, Direction::Down);
        assert_eq!((e.pid, e.size), (1234, 1460));
        assert_eq!(e.daddr, "93.184.216.34".parse::<IpAddr>().unwrap());
        assert_eq!(e.saddr, "192.168.1.5".parse::<IpAddr>().unwrap());
        assert_eq!((e.dport, e.sport), (443, 50000));
    }

    #[test]
    fn reads_ipv6() {
        let far: Ipv6Addr = "2606:4700::1111".parse().unwrap();
        let near: Ipv6Addr = "fd00::5".parse().unwrap();
        let d = data(7, 9, &far.octets(), &near.octets(), 8);
        let e = parse(Protocol::Udp, 26, &d).unwrap();
        assert_eq!((e.protocol, e.direction), (Protocol::Udp, Direction::Up));
        assert_eq!((e.daddr, e.saddr), (IpAddr::V6(far), IpAddr::V6(near)));
        assert_eq!((e.dport, e.sport), (443, 50000));
    }

    #[test]
    fn skips_other_opcodes_and_short_data() {
        let d = data(1, 1, &[1; 4], &[2; 4], 0);
        assert!(parse(Protocol::Tcp, 10, &d).is_some());
        assert!(parse(Protocol::Tcp, 14, &d).is_none());
        assert!(parse(Protocol::Tcp, 10, &d[..19]).is_none());
        assert!(parse(Protocol::Tcp, 26, &d).is_none());
        assert!(parse(Protocol::Tcp, 10, &[]).is_none());
    }

    #[test]
    fn remote_is_the_address_that_is_not_ours() {
        let locals = Locals::new(vec![("192.168.1.5".parse().unwrap(), 24)]);
        let far: IpAddr = "8.8.8.8".parse().unwrap();
        let d = data(1, 1, &[8, 8, 8, 8], &[192, 168, 1, 5], 0);
        assert_eq!(parse(Protocol::Tcp, 10, &d).unwrap().remote(&locals), far);
        // The same answer if a receive event names the addresses the other way.
        let d = data(1, 1, &[192, 168, 1, 5], &[8, 8, 8, 8], 0);
        assert_eq!(parse(Protocol::Tcp, 11, &d).unwrap().remote(&locals), far);
    }
}
