//! Which connections are served. Anyone on the home network can open one and
//! say nothing, so those must never keep the paired phone out.

use std::net::{IpAddr, Shutdown, TcpStream};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Connections served at once.
const MAX_OPEN: usize = 16;
/// Of those, how many from one address may still have to prove who they are.
const MAX_UNPROVED_PER_ADDR: usize = 2;

struct Open {
    id: u64,
    from: IpAddr,
    proved: bool,
    stream: TcpStream,
}

#[derive(Default)]
struct Table {
    open: Vec<Open>,
    next: u64,
}

#[derive(Clone, Default)]
pub struct Connections(Arc<Mutex<Table>>);

/// One connection being served; gives its place back when dropped.
pub struct Place {
    id: u64,
    table: Connections,
}

impl Connections {
    fn table(&self) -> MutexGuard<'_, Table> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A place for `stream`. To make room, the oldest connection that has not
    /// proved itself is closed: first one from the same address, so a flood
    /// from one computer only pushes out its own.
    pub fn admit(&self, stream: &TcpStream) -> Option<Place> {
        let from = stream.peer_addr().ok()?.ip();
        self.admit_from(stream, from)
    }

    fn admit_from(&self, stream: &TcpStream, from: IpAddr) -> Option<Place> {
        let stream = stream.try_clone().ok()?;
        let mut table = self.table();
        let same = |o: &Open| !o.proved && o.from == from;
        let close = if table.open.iter().filter(|o| same(o)).count() >= MAX_UNPROVED_PER_ADDR {
            table.open.iter().position(same)
        } else if table.open.len() >= MAX_OPEN {
            // All proved: nothing to give up.
            Some(table.open.iter().position(|o| !o.proved)?)
        } else {
            None
        };
        if let Some(at) = close {
            let _ = table.open.remove(at).stream.shutdown(Shutdown::Both);
        }
        table.next += 1;
        let id = table.next;
        table.open.push(Open {
            id,
            from,
            proved: false,
            stream,
        });
        Some(Place {
            id,
            table: self.clone(),
        })
    }
}

impl Place {
    /// The other end is the paired phone: it is not closed to make room.
    pub fn proved(&self) {
        let mut table = self.table.table();
        if let Some(open) = table.open.iter_mut().find(|o| o.id == self.id) {
            open.proved = true;
        }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.table.table().open.retain(|o| o.id != self.id);
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;
    use std::net::TcpListener;
    use std::time::Duration;

    use super::*;

    fn connect(listener: &TcpListener) -> (TcpStream, TcpStream) {
        let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        client
            .set_read_timeout(Some(Duration::from_millis(200)))
            .unwrap();
        (client, listener.accept().unwrap().0)
    }

    fn closed(mut client: &TcpStream) -> bool {
        matches!(client.read(&mut [0]), Ok(0))
    }

    #[test]
    fn idle_connections_make_room() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let connections = Connections::default();
        let ip = |n: u8| IpAddr::from([192, 168, 0, n]);
        let mut held = Vec::new();
        let mut admit = |from| {
            let (client, server) = connect(&listener);
            let place = connections.admit_from(&server, from)?;
            held.push(server);
            Some((client, place))
        };

        // One address only ever pushes out its own.
        let other = admit(ip(2)).unwrap();
        let first = admit(ip(1)).unwrap();
        let second = admit(ip(1)).unwrap();
        let third = admit(ip(1)).unwrap();
        assert!(closed(&first.0));
        assert!(!closed(&other.0) && !closed(&second.0) && !closed(&third.0));

        // Full of idle ones: the phone still gets in.
        let idle: Vec<_> = (10..30).map(|n| admit(ip(n)).unwrap()).collect();
        let phone = admit(ip(3)).unwrap();
        phone.1.proved();
        assert!(closed(&other.0));
        assert!(!closed(&phone.0));
        assert_eq!(connections.table().open.len(), MAX_OPEN);
        drop(idle);
        drop((first, second, third, other, phone));
        assert!(connections.table().open.is_empty());
    }

    #[test]
    fn proved_ones_are_never_closed() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let connections = Connections::default();
        let mut held = Vec::new();
        for n in 0..MAX_OPEN as u8 {
            let (client, server) = connect(&listener);
            let place = connections
                .admit_from(&server, IpAddr::from([10, 0, 0, n]))
                .unwrap();
            place.proved();
            held.push((client, server, place));
        }
        let (_client, server) = connect(&listener);
        assert!(connections.admit(&server).is_none());
    }
}
