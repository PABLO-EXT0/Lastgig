//! The helper's side, without anything that belongs to one system: connections,
//! requests and what is sent back. Who may connect is decided by the
//! [`Listener`].

use std::{
    collections::BTreeSet,
    io::{self, Read},
    time::{Duration, Instant},
};

use crate::{
    client::write_all, encode, is_system, Lines, Message, NotPaused, Record, Request, Status,
    MAX_PAUSED, MAX_REQUEST, VERSION,
};

const MAX_CLIENTS: usize = 4;
const STATUS_EVERY: Duration = Duration::from_secs(1);
const RECORDS_PER_MESSAGE: usize = 200;
/// A client that does not take its messages is dropped.
const PATIENCE: Duration = Duration::from_millis(500);

/// What the system-specific half does.
pub trait Backend {
    /// Waits about a fifth of a second and returns what moved meanwhile. This
    /// paces the service.
    fn records(&mut self) -> Vec<Record>;
    /// Replaces the list of programs to keep without internet.
    fn set_paused(&mut self, apps: BTreeSet<String>);
    /// Keeps the pauses in step with programs starting and addresses changing.
    fn maintain(&mut self);
    fn status(&mut self) -> Status;
}

pub trait Listener {
    /// Reads and writes must return `WouldBlock` instead of waiting.
    type Conn: Read + io::Write;
    /// A new connection from the one user and program allowed in, if any is
    /// waiting. Others are closed here and never returned.
    fn accept(&mut self) -> Option<Self::Conn>;
    /// The app the pauses are for has been deleted, so there may be nothing
    /// left that could lift them.
    fn app_gone(&mut self) -> bool {
        false
    }
}

struct Peer<C> {
    conn: C,
    lines: Lines,
}

impl<C: Read + io::Write> Peer<C> {
    fn send(&mut self, data: &[u8]) -> bool {
        write_all(&mut self.conn, data, PATIENCE).is_ok()
    }

    /// The requests waiting, or `None` if the connection is finished.
    fn receive(&mut self) -> Option<Vec<Request>> {
        let mut chunk = [0u8; 16 * 1024];
        let mut requests = Vec::new();
        // Bounded, so that one client cannot keep the service busy.
        for _ in 0..128 {
            match self.conn.read(&mut chunk) {
                Ok(0) => return None,
                Ok(n) => self.lines.push(&chunk[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return None,
            }
            while let Some(line) = self.lines.pop().ok()? {
                requests.push(serde_json::from_slice(&line).ok()?);
            }
        }
        Some(requests)
    }
}

pub struct Server<L: Listener> {
    listener: L,
    peers: Vec<Peer<L::Conn>>,
    status_sent: Instant,
    /// The list as the app sent it, including what is refused.
    wanted: BTreeSet<String>,
    app_gone: bool,
}

impl<L: Listener> Server<L> {
    pub fn new(listener: L) -> Self {
        Self {
            listener,
            peers: Vec::new(),
            status_sent: Instant::now(),
            wanted: BTreeSet::new(),
            app_gone: false,
        }
    }

    /// One round: measure, listen, answer.
    pub fn step(&mut self, backend: &mut impl Backend) -> io::Result<()> {
        let records = backend.records();
        let mut newcomers = false;
        while let Some(conn) = self.listener.accept() {
            let mut peer = Peer {
                conn,
                lines: Lines::new(MAX_REQUEST),
            };
            if peer.send(&encode(&Message::Hello { version: VERSION })?) {
                if self.peers.len() == MAX_CLIENTS {
                    self.peers.remove(0);
                }
                self.peers.push(peer);
                newcomers = true;
            }
        }

        let mut changed = false;
        let mut asked = false;
        let wanted = &mut self.wanted;
        self.peers.retain_mut(|peer| {
            let Some(requests) = peer.receive() else {
                return false;
            };
            for Request::SetPaused { apps } in requests {
                if apps.len() > MAX_PAUSED {
                    return false;
                }
                *wanted = apps.into_iter().collect();
                asked = true;
            }
            true
        });
        let gone = self.listener.app_gone();
        if asked || gone != self.app_gone {
            self.app_gone = gone;
            backend.set_paused(self.allowed());
            changed = true;
        }
        backend.maintain();

        let mut out = Vec::new();
        for part in records.chunks(RECORDS_PER_MESSAGE) {
            out.push(encode(&Message::Records {
                records: part.to_vec(),
            })?);
        }
        if changed || newcomers || self.status_sent.elapsed() >= STATUS_EVERY {
            out.push(encode(&Message::Status(self.status(backend)))?);
            self.status_sent = Instant::now();
        }
        self.peers
            .retain_mut(|peer| out.iter().all(|line| peer.send(line)));
        Ok(())
    }

    /// What may be paused of what was asked for.
    fn allowed(&self) -> BTreeSet<String> {
        if self.app_gone {
            return BTreeSet::new();
        }
        let apps = self.wanted.iter();
        apps.filter(|app| !is_system(app)).cloned().collect()
    }

    /// The backend's status, with what was held back from it and why.
    fn status(&self, backend: &mut impl Backend) -> Status {
        let mut status = backend.status();
        for app in &self.wanted {
            let reason = if is_system(app) {
                "it is part of the system, and the whole computer needs it"
            } else if self.app_gone {
                "Lastgig\u{2019}s program file is gone, so every pause is lifted"
            } else {
                continue;
            };
            status.not_paused.push(NotPaused {
                app_id: app.clone(),
                reason: reason.into(),
            });
        }
        status
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::Write,
        sync::{
            atomic::{AtomicBool, Ordering},
            Arc, Mutex,
        },
    };

    use super::*;
    use crate::{Client, Event};

    #[derive(Default)]
    struct Pipe {
        data: Vec<u8>,
        closed: bool,
    }

    struct End {
        read: Arc<Mutex<Pipe>>,
        write: Arc<Mutex<Pipe>>,
    }

    fn pair() -> (End, End) {
        let (a, b) = (Arc::<Mutex<Pipe>>::default(), Arc::default());
        (
            End {
                read: Arc::clone(&a),
                write: Arc::clone(&b),
            },
            End { read: b, write: a },
        )
    }

    impl Read for End {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let mut p = self.read.lock().unwrap();
            if p.data.is_empty() {
                return if p.closed {
                    Ok(0)
                } else {
                    Err(io::ErrorKind::WouldBlock.into())
                };
            }
            let n = buf.len().min(p.data.len());
            buf[..n].copy_from_slice(&p.data[..n]);
            p.data.drain(..n);
            Ok(n)
        }
    }

    impl Write for End {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.write.lock().unwrap().data.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Drop for End {
        fn drop(&mut self) {
            self.write.lock().unwrap().closed = true;
        }
    }

    struct Waiting(Vec<End>, Arc<AtomicBool>);

    impl Listener for Waiting {
        type Conn = End;
        fn accept(&mut self) -> Option<End> {
            self.0.pop()
        }
        fn app_gone(&mut self) -> bool {
            self.1.load(Ordering::SeqCst)
        }
    }

    #[derive(Default)]
    struct Fake {
        records: Vec<Record>,
        paused: BTreeSet<String>,
    }

    impl Backend for Fake {
        fn records(&mut self) -> Vec<Record> {
            std::mem::take(&mut self.records)
        }
        fn set_paused(&mut self, apps: BTreeSet<String>) {
            self.paused = apps;
        }
        fn maintain(&mut self) {}
        fn status(&mut self) -> Status {
            Status {
                measuring: true,
                paused: self.paused.iter().cloned().collect(),
                ..Status::default()
            }
        }
    }

    fn drain(client: &mut Client) -> Vec<Event> {
        std::iter::from_fn(|| client.next(Duration::ZERO).unwrap()).collect()
    }

    #[test]
    fn talks_to_a_client() {
        let (near, far) = pair();
        let mut server = Server::new(Waiting(vec![far], Arc::default()));
        let mut client = Client::over(near);
        let record = Record {
            unix_ms: 1,
            app_id: "/bin/a".into(),
            app_name: "a".into(),
            remote: "8.8.8.8".parse().unwrap(),
            bytes_up: 2,
            bytes_down: 3,
        };
        let mut backend = Fake {
            records: vec![record.clone(); 450],
            ..Fake::default()
        };
        server.step(&mut backend).unwrap();
        let events = drain(&mut client);
        let got: usize = events
            .iter()
            .map(|e| match e {
                Event::Records(r) => r.len(),
                Event::Status(_) => 0,
            })
            .sum();
        assert_eq!(got, 450);
        assert!(matches!(events.last(), Some(Event::Status(s)) if s.measuring));

        client.set_paused(&["/bin/a".into()]).unwrap();
        server.step(&mut backend).unwrap();
        let events = drain(&mut client);
        assert!(matches!(&events[..], [Event::Status(s)] if s.paused == ["/bin/a"]));

        // The pauses stay when the app closes.
        drop(client);
        server.step(&mut backend).unwrap();
        assert!(server.peers.is_empty());
        assert_eq!(backend.paused.len(), 1);
    }

    #[test]
    fn a_deleted_app_lifts_every_pause() {
        let (near, far) = pair();
        let gone = Arc::new(AtomicBool::new(false));
        let mut server = Server::new(Waiting(vec![far], gone.clone()));
        let mut client = Client::over(near);
        let mut backend = Fake::default();
        client.set_paused(&["/bin/a".into()]).unwrap();
        server.step(&mut backend).unwrap();
        assert_eq!(backend.paused.len(), 1);
        drain(&mut client);

        gone.store(true, Ordering::SeqCst);
        server.step(&mut backend).unwrap();
        assert!(backend.paused.is_empty());
        let events = drain(&mut client);
        assert!(matches!(&events[..], [Event::Status(s)]
            if s.paused.is_empty() && s.not_paused.len() == 1));
        // Asking again changes nothing while it is gone.
        client.set_paused(&["/bin/a".into()]).unwrap();
        server.step(&mut backend).unwrap();
        assert!(backend.paused.is_empty());

        gone.store(false, Ordering::SeqCst);
        server.step(&mut backend).unwrap();
        assert_eq!(backend.paused.len(), 1);
    }

    #[test]
    fn system_programs_are_never_paused() {
        let (near, far) = pair();
        let mut server = Server::new(Waiting(vec![far], Arc::default()));
        let mut client = Client::over(near);
        let mut backend = Fake::default();
        client
            .set_paused(&["/bin/a".into(), "/usr/sbin/sshd".into()])
            .unwrap();
        server.step(&mut backend).unwrap();
        assert_eq!(backend.paused, BTreeSet::from(["/bin/a".into()]));
        let events = drain(&mut client);
        let Some(Event::Status(status)) = events.last() else {
            panic!("no status");
        };
        assert_eq!(status.not_paused[0].app_id, "/usr/sbin/sshd");
    }

    #[test]
    fn drops_nonsense() {
        for bad in [&b"not json\n"[..], b"{\"type\":\"run\",\"apps\":[]}\n"] {
            let (mut near, far) = pair();
            let mut server = Server::new(Waiting(vec![far], Arc::default()));
            near.write_all(bad).unwrap();
            let mut backend = Fake::default();
            server.step(&mut backend).unwrap();
            assert!(server.peers.is_empty());
        }
        let (mut near, far) = pair();
        let mut server = Server::new(Waiting(vec![far], Arc::default()));
        near.write_all(&vec![b'a'; MAX_REQUEST + 100_000]).unwrap();
        server.step(&mut Fake::default()).unwrap();
        assert!(server.peers.is_empty());
    }
}
