//! The app's side.
//!
//! Single-threaded: call [`Client::next`] in a loop on a thread of its own, and
//! call [`Client::set_paused`] on that same thread between calls.
//!
//! ```no_run
//! use std::time::Duration;
//! use lastgig_helper_proto::{Client, Event};
//!
//! # fn main() -> std::io::Result<()> {
//! let mut helper = Client::connect()?;
//! helper.set_paused(&["/usr/bin/steam".into()])?;
//! loop {
//!     match helper.next(Duration::from_millis(200))? {
//!         Some(Event::Records(records)) => drop(records),
//!         Some(Event::Status(status)) => drop(status),
//!         None => {}
//!     }
//! }
//! # }
//! ```

use std::{
    io::{self, Read, Write},
    thread,
    time::{Duration, Instant},
};

use crate::{
    encode, Lines, Message, Record, Request, Status, MAX_MESSAGE, MAX_PAUSED, MAX_REQUEST, VERSION,
};

/// The helper sends a status every second. After this long without one, it is
/// not there and nothing it said is current.
pub const STALE: Duration = Duration::from_secs(5);

#[derive(Debug)]
pub enum Event {
    Records(Vec<Record>),
    Status(Status),
}

/// A connection that does not block when there is nothing to read.
pub trait Connection: Read + Write + Send {}
impl<T: Read + Write + Send> Connection for T {}

pub struct Client {
    stream: Box<dyn Connection>,
    lines: Lines,
    heard: Instant,
    greeted: bool,
}

fn invalid(text: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, text.to_owned())
}

/// Writes everything to a connection that may be full for a moment.
pub(crate) fn write_all(
    stream: &mut (impl Write + ?Sized),
    mut data: &[u8],
    patience: Duration,
) -> io::Result<()> {
    let start = Instant::now();
    while !data.is_empty() {
        match stream.write(data) {
            Ok(0) => {}
            Ok(n) => {
                data = &data[n..];
                continue;
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
        if start.elapsed() > patience {
            return Err(io::ErrorKind::TimedOut.into());
        }
        thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

impl Client {
    /// Connects to the helper on this computer. Fails if it is not installed or
    /// not running. A helper that does not accept this program closes the
    /// connection, which the first [`Client::next`] reports.
    #[cfg(target_os = "linux")]
    pub fn connect() -> io::Result<Self> {
        use std::os::{fd::AsRawFd, unix::net::UnixStream};

        let stream = UnixStream::connect(crate::SOCKET_PATH)?;
        // SAFETY: a C structure for which zeroes are valid, and its size.
        let uid = unsafe {
            let mut cred: libc::ucred = std::mem::zeroed();
            let mut len = size_of::<libc::ucred>() as libc::socklen_t;
            if libc::getsockopt(
                stream.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_PEERCRED,
                (&raw mut cred).cast(),
                &mut len,
            ) != 0
            {
                return Err(io::Error::last_os_error());
            }
            cred.uid
        };
        if uid != 0 {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "the helper's socket is not owned by the system",
            ));
        }
        stream.set_nonblocking(true)?;
        Ok(Self::over(stream))
    }

    #[cfg(target_os = "windows")]
    pub fn connect() -> io::Result<Self> {
        Ok(Self::over(crate::pipe::Pipe::connect(crate::PIPE_NAME)?))
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    pub fn connect() -> io::Result<Self> {
        Err(io::ErrorKind::Unsupported.into())
    }

    /// Talks over an already open connection (tests).
    pub fn over(stream: impl Connection + 'static) -> Self {
        Self {
            stream: Box::new(stream),
            lines: Lines::new(MAX_MESSAGE),
            heard: Instant::now(),
            greeted: false,
        }
    }

    /// Replaces the list of paused programs. The next [`Event::Status`] tells
    /// what took effect. Send it again after every reconnect: a helper that
    /// restarted has nothing paused.
    pub fn set_paused(&mut self, apps: &[String]) -> io::Result<()> {
        let line = encode(&Request::SetPaused {
            apps: apps.to_vec(),
        })?;
        if apps.len() > MAX_PAUSED || line.len() > MAX_REQUEST {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        write_all(self.stream.as_mut(), &line, Duration::from_secs(2))
    }

    /// Waits up to `wait` for something from the helper. Any error means the
    /// connection is gone or silent: show that measuring has stopped, drop this
    /// client and connect again later.
    pub fn next(&mut self, wait: Duration) -> io::Result<Option<Event>> {
        let start = Instant::now();
        let mut chunk = [0u8; 16 * 1024];
        loop {
            while let Some(line) = self.lines.pop()? {
                let message: Message =
                    serde_json::from_slice(&line).map_err(|_| invalid("not a helper message"))?;
                self.heard = Instant::now();
                match message {
                    Message::Hello { version } if version == VERSION => self.greeted = true,
                    Message::Hello { .. } => {
                        return Err(invalid("the helper is another version"));
                    }
                    _ if !self.greeted => return Err(invalid("no greeting")),
                    Message::Records { records } => return Ok(Some(Event::Records(records))),
                    Message::Status(status) => return Ok(Some(Event::Status(status))),
                }
            }
            if self.heard.elapsed() > STALE {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "the helper stopped answering",
                ));
            }
            match self.stream.read(&mut chunk) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(n) => self.lines.push(&chunk[..n]),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    if start.elapsed() >= wait {
                        return Ok(None);
                    }
                    thread::sleep(Duration::from_millis(10));
                }
                Err(e) => return Err(e),
            }
        }
    }
}
