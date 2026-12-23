//! Where this PC's own traffic numbers come from: the measuring helper, which
//! also does the pausing.

use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use lastgig_core::Record;
use lastgig_helper_proto::{Client, Event, NotPaused, Status, MAX_PAUSED};
use serde::Serialize;

/// How long one read of the helper waits, which is also how soon a changed
/// pause list is sent.
const WAIT: Duration = Duration::from_millis(100);
const RECONNECT: Duration = Duration::from_secs(2);
/// Records kept while nothing takes them.
const MAX_WAITING: usize = 100_000;

/// Why there is no working connection to the helper.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Problem {
    /// Not installed or not running.
    Absent,
    /// It runs, but does not accept this copy of the app.
    Refused,
    /// It was there and stopped answering, or cannot be understood.
    Lost,
}

/// What the screens are told about the helper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HelperState {
    pub connected: bool,
    pub problem: Option<Problem>,
    pub error: Option<String>,
    /// Why it is connected but not measuring.
    pub measure_error: Option<String>,
    pub pause_error: Option<String>,
    /// Programs that are without internet right now.
    pub paused: Vec<String>,
    /// Programs that were asked for and still have internet, with the reason.
    pub not_paused: Vec<(String, String)>,
}

impl HelperState {
    fn down(problem: Problem, error: Option<String>) -> Self {
        HelperState {
            connected: false,
            problem: Some(problem),
            error,
            measure_error: None,
            pause_error: None,
            paused: Vec::new(),
            not_paused: Vec::new(),
        }
    }
}

/// The PC measuring helper, seen from the app.
pub trait PcSource: Send {
    /// What was moved since the last call. `None` means nothing is measuring,
    /// which is never the same as measuring and finding no traffic.
    fn take(&mut self) -> Option<Vec<Record>>;
    /// The whole list of programs that should be without internet.
    fn set_paused(&mut self, apps: &[String]);
    fn state(&self) -> HelperState;
}

/// No helper at all.
#[cfg(test)]
pub struct NoHelper;

#[cfg(test)]
impl PcSource for NoHelper {
    fn take(&mut self) -> Option<Vec<Record>> {
        None
    }

    fn set_paused(&mut self, _: &[String]) {}

    fn state(&self) -> HelperState {
        HelperState::down(Problem::Absent, None)
    }
}

struct Shared {
    records: Vec<Record>,
    /// `None` while not connected, or before the first status.
    status: Option<Status>,
    problem: Problem,
    error: Option<String>,
    /// `None` until the app has said, so a helper's pauses are not lifted just
    /// because the app has only now started.
    wanted: Option<Vec<String>>,
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The helper, talked to on a thread of its own that reconnects for good.
pub struct Helper(Arc<Mutex<Shared>>);

impl Helper {
    pub fn start(connect: impl Fn() -> io::Result<Client> + Send + 'static) -> Self {
        let shared = Arc::new(Mutex::new(Shared {
            records: Vec::new(),
            status: None,
            problem: Problem::Absent,
            error: None,
            wanted: None,
        }));
        let theirs = Arc::downgrade(&shared);
        thread::spawn(move || loop {
            let Some(shared) = theirs.upgrade() else {
                return;
            };
            let (problem, error) = match connect() {
                Ok(client) => session(client, &shared),
                Err(e) => {
                    let problem = match e.kind() {
                        io::ErrorKind::PermissionDenied => Problem::Refused,
                        _ => Problem::Absent,
                    };
                    (problem, e)
                }
            };
            {
                let mut shared = lock(&shared);
                shared.status = None;
                shared.problem = problem;
                shared.error = Some(error.to_string());
            }
            drop(shared);
            thread::sleep(RECONNECT);
        });
        Helper(shared)
    }
}

/// Runs until the connection fails, or the app is done with the helper.
fn session(mut client: Client, shared: &Arc<Mutex<Shared>>) -> (Problem, io::Error) {
    // Every new connection is told the list again: a helper that restarted has
    // nothing paused.
    let mut sent: Option<Vec<String>> = None;
    let mut heard = false;
    loop {
        // Only this thread still holds it.
        if Arc::strong_count(shared) == 1 {
            return (Problem::Lost, io::ErrorKind::Interrupted.into());
        }
        let wanted = lock(shared).wanted.clone();
        let change = wanted.filter(|w| sent.as_ref() != Some(w));
        let told = match change {
            Some(wanted) => client.set_paused(&wanted).map(|()| sent = Some(wanted)),
            None => Ok(()),
        };
        match told.and_then(|()| client.next(WAIT)) {
            Ok(Some(Event::Records(records))) => {
                let mut shared = lock(shared);
                if shared.records.len() < MAX_WAITING {
                    shared.records.extend(records.into_iter().map(|r| Record {
                        unix_ms: r.unix_ms,
                        app_id: r.app_id,
                        app_name: r.app_name,
                        remote: r.remote,
                        bytes_up: r.bytes_up,
                        bytes_down: r.bytes_down,
                    }));
                }
            }
            Ok(Some(Event::Status(status))) => {
                heard = true;
                lock(shared).status = Some(status);
            }
            Ok(None) => {}
            Err(e) => {
                // A helper that turns a program away just closes on it.
                let closed = matches!(
                    e.kind(),
                    io::ErrorKind::UnexpectedEof
                        | io::ErrorKind::ConnectionReset
                        | io::ErrorKind::BrokenPipe
                );
                let problem = if closed && !heard {
                    Problem::Refused
                } else {
                    Problem::Lost
                };
                return (problem, e);
            }
        }
    }
}

impl PcSource for Helper {
    fn take(&mut self) -> Option<Vec<Record>> {
        let mut shared = lock(&self.0);
        let records = std::mem::take(&mut shared.records);
        let measuring = shared.status.as_ref().is_some_and(|s| s.measuring);
        (measuring || !records.is_empty()).then_some(records)
    }

    fn set_paused(&mut self, apps: &[String]) {
        let mut apps = apps.to_vec();
        apps.truncate(MAX_PAUSED);
        lock(&self.0).wanted = Some(apps);
    }

    fn state(&self) -> HelperState {
        let shared = lock(&self.0);
        let Some(status) = shared.status.clone() else {
            return HelperState::down(shared.problem, shared.error.clone());
        };
        HelperState {
            connected: true,
            problem: None,
            error: None,
            measure_error: status.measure_error,
            pause_error: status.pause_error,
            paused: status.paused,
            not_paused: status
                .not_paused
                .into_iter()
                .map(|NotPaused { app_id, reason }| (app_id, reason))
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::net::{TcpListener, TcpStream};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;

    use lastgig_helper_proto::server::{Backend, Listener, Server};

    use super::*;

    struct Tcp(TcpListener);

    impl Listener for Tcp {
        type Conn = TcpStream;
        fn accept(&mut self) -> Option<TcpStream> {
            let (stream, _) = self.0.accept().ok()?;
            stream.set_nonblocking(true).ok()?;
            Some(stream)
        }
    }

    struct Fake(Arc<Mutex<BTreeSet<String>>>);

    impl Backend for Fake {
        fn records(&mut self) -> Vec<lastgig_helper_proto::Record> {
            thread::sleep(Duration::from_millis(20));
            Vec::new()
        }
        fn set_paused(&mut self, apps: BTreeSet<String>) {
            *self.0.lock().unwrap() = apps;
        }
        fn maintain(&mut self) {}
        fn status(&mut self) -> Status {
            Status {
                measuring: true,
                paused: self.0.lock().unwrap().iter().cloned().collect(),
                ..Status::default()
            }
        }
    }

    #[track_caller]
    fn until(helper: &Helper, what: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(15);
        while !what() {
            assert!(Instant::now() < end, "timed out, {:?}", helper.state());
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// A helper that stops when `stop` is set, with nothing paused at first.
    fn serve(
        listener: TcpListener,
        paused: Arc<Mutex<BTreeSet<String>>>,
        stop: Arc<AtomicBool>,
    ) -> thread::JoinHandle<TcpListener> {
        thread::spawn(move || {
            let again = listener.try_clone().unwrap();
            // Windows does not promise that a copy keeps this.
            listener.set_nonblocking(true).unwrap();
            let mut server = Server::new(Tcp(listener));
            let mut backend = Fake(paused);
            while !stop.load(Ordering::SeqCst) {
                server.step(&mut backend).unwrap();
            }
            again
        })
    }

    #[test]
    fn says_when_measuring_stops_and_sends_the_pauses_again() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let paused = Arc::new(Mutex::new(BTreeSet::new()));
        let server = serve(listener, paused.clone(), stop.clone());
        let up = Arc::new(AtomicBool::new(true));
        let reachable = up.clone();
        let mut helper = Helper::start(move || {
            if !reachable.load(Ordering::SeqCst) {
                return Err(io::ErrorKind::NotFound.into());
            }
            let stream = TcpStream::connect(addr)?;
            stream.set_nonblocking(true)?;
            Ok(Client::over(stream))
        });
        helper.set_paused(&["/bin/a".into()]);
        until(&helper, || helper.state().paused == ["/bin/a"]);
        assert!(helper.take().is_some());

        up.store(false, Ordering::SeqCst);
        stop.store(true, Ordering::SeqCst);
        let listener = server.join().unwrap();
        until(&helper, || !helper.state().connected);
        assert!(helper.take().is_none());
        assert!(helper.state().paused.is_empty());

        // A new helper has nothing paused until it is told.
        let paused = Arc::new(Mutex::new(BTreeSet::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let server = serve(listener, paused.clone(), stop.clone());
        up.store(true, Ordering::SeqCst);
        until(&helper, || paused.lock().unwrap().contains("/bin/a"));
        stop.store(true, Ordering::SeqCst);
        server.join().unwrap();
    }
}
