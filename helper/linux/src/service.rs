//! The service: measures, pauses, and talks to the app over a Unix socket.
//!
//! Who gets in: processes of the one user the helper was installed for, and,
//! unless installed with `--any-app`, only ones running the installed app file.
//! That keeps other users and other programs out. It is no wall against a
//! hostile program of the same user, which can steer the app it runs beside;
//! all it could do here is what the app can: read the traffic records and
//! change which programs are paused.

use std::{
    collections::BTreeSet,
    env,
    ffi::OsStr,
    fs, io,
    os::{
        fd::AsRawFd,
        linux::net::SocketAddrExt,
        unix::{
            ffi::OsStrExt,
            fs::{chown, DirBuilderExt, MetadataExt},
            net::{SocketAddr, UnixDatagram, UnixListener, UnixStream},
        },
    },
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use lastgig_helper_proto::{
    server::{Backend, Listener, Server},
    NotPaused, Record, Status, SOCKET_PATH,
};

use crate::{Monitor, Pauser, Tunnel};

const INTERVAL: Duration = Duration::from_millis(200);
const RETRY: Duration = Duration::from_secs(5);
const HOUSEKEEPING: Duration = Duration::from_secs(5);
/// There while the Underpass VPN is on.
const TUNNEL: &str = "/sys/class/net/underpass0";

pub struct Config {
    /// The one user who may connect.
    pub uid: u32,
    /// The app's program file. `None` lets any program of that user in.
    pub app: Option<PathBuf>,
}

/// The app file must be one that only root can change, or checking it would
/// mean nothing.
pub fn check_app(app: &Path) -> io::Result<()> {
    let refuse = |why: &str, at: &Path| {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{}: {why}", at.display()),
        ))
    };
    if !app.is_absolute() {
        return refuse("not a full path", app);
    }
    let real = fs::canonicalize(app)?;
    if real != app {
        return refuse("is a link; give the file it points to", app);
    }
    if !fs::metadata(app)?.is_file() {
        return refuse("not a file", app);
    }
    for part in app.ancestors() {
        let meta = fs::metadata(part)?;
        if meta.uid() != 0 || meta.mode() & 0o022 != 0 {
            return refuse("can be changed by others than root", part);
        }
    }
    Ok(())
}

/// The user and PID at the other end.
fn peer(stream: &UnixStream) -> io::Result<(u32, i32)> {
    // SAFETY: a C structure for which zeroes are valid, and its size.
    unsafe {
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
        Ok((cred.uid, cred.pid))
    }
}

/// Compares the files themselves, not their names: a user can make any name
/// point anywhere inside a mount namespace of their own.
fn runs(pid: i32, app: &Path) -> io::Result<bool> {
    check_app(app)?;
    let theirs = fs::metadata(format!("/proc/{pid}/exe"))?;
    let ours = fs::metadata(app)?;
    Ok((theirs.dev(), theirs.ino()) == (ours.dev(), ours.ino()))
}

fn allowed(stream: &UnixStream, config: &Config) -> io::Result<bool> {
    let (uid, pid) = peer(stream)?;
    if uid != config.uid {
        return Ok(false);
    }
    match &config.app {
        None => Ok(true),
        Some(app) => runs(pid, app),
    }
}

/// The file to look for to know the app at `pid` is still installed. An
/// AppImage runs from a mount that goes when it closes, so it is the image
/// itself.
fn app_file(pid: i32) -> Option<PathBuf> {
    let exe = fs::read_link(format!("/proc/{pid}/exe")).ok()?;
    if exe.to_string_lossy().contains("/.mount_") {
        let environment = fs::read(format!("/proc/{pid}/environ")).ok()?;
        return environment
            .split(|&b| b == 0)
            .find_map(|v| v.strip_prefix(b"APPIMAGE="))
            .map(|path| PathBuf::from(OsStr::from_bytes(path)));
    }
    let exe = exe.to_str()?;
    Some(exe.strip_suffix(" (deleted)").unwrap_or(exe).into())
}

/// Only a file that is certainly not there: one that can't be looked at is not
/// taken for deleted.
fn is_gone(path: &Path) -> bool {
    fs::metadata(path).is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
}

struct Socket {
    listener: UnixListener,
    config: Config,
    /// The app's file: the one installed for, else the last one let in.
    watched: Option<PathBuf>,
}

impl Socket {
    fn bind(path: &Path, config: Config) -> io::Result<Self> {
        let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        match fs::DirBuilder::new().mode(0o755).create(dir) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
            _ => {}
        }
        let meta = fs::symlink_metadata(dir)?;
        if !meta.is_dir() || meta.uid() != 0 || meta.mode() & 0o022 != 0 {
            return Err(io::Error::other(format!(
                "{} is not a directory that only root can change",
                dir.display()
            )));
        }
        match UnixStream::connect(path) {
            Ok(_) => return Err(io::Error::other("another helper is already running")),
            Err(_) => {
                let _ = fs::remove_file(path);
            }
        }
        // SAFETY: only sets the mask for new files; this process has one thread.
        let old = unsafe { libc::umask(0o177) };
        let listener = UnixListener::bind(path);
        // SAFETY: as above.
        unsafe { libc::umask(old) };
        let listener = listener?;
        // The mask made it 0600. Changing the mode after giving it away would
        // need one more capability.
        chown(path, Some(config.uid), None)?;
        listener.set_nonblocking(true)?;
        let watched = config.app.clone();
        Ok(Self {
            listener,
            config,
            watched,
        })
    }
}

impl Listener for Socket {
    type Conn = UnixStream;

    fn accept(&mut self) -> Option<UnixStream> {
        // A few per round, so that a flood cannot stall the service.
        for _ in 0..16 {
            let Ok((stream, _)) = self.listener.accept() else {
                break;
            };
            if allowed(&stream, &self.config).unwrap_or(false)
                && stream.set_nonblocking(true).is_ok()
            {
                if self.config.app.is_none() {
                    self.watched = peer(&stream).ok().and_then(|(_, pid)| app_file(pid));
                }
                return Some(stream);
            }
            eprintln!("refused a connection");
        }
        None
    }

    fn app_gone(&mut self) -> bool {
        self.watched.as_deref().is_some_and(is_gone)
    }
}

#[derive(Default)]
struct System {
    monitor: Option<Monitor>,
    measure_error: Option<String>,
    retry: Option<Instant>,
    pauser: Option<Pauser>,
    pause_error: Option<String>,
    /// What is asked for while nothing can be paused.
    wanted: BTreeSet<String>,
    tunnel: Tunnel,
    /// The clock the tunnel's waiting times are measured on.
    started: Option<Instant>,
}

impl System {
    fn start() -> Self {
        let mut system = Self::default();
        match Pauser::start() {
            Ok(p) => system.pauser = Some(p),
            Err(e) => {
                eprintln!("pausing is not available: {e}");
                system.pause_error = Some(e.to_string());
            }
        }
        system.start_monitor();
        system
    }

    fn start_monitor(&mut self) {
        match Monitor::start() {
            Ok(m) => {
                self.monitor = Some(m);
                self.measure_error = None;
            }
            Err(e) => self.measuring_failed(&e),
        }
    }

    fn measuring_failed(&mut self, error: &io::Error) {
        eprintln!("measuring is not working: {error}");
        self.monitor = None;
        self.measure_error = Some(error.to_string());
        self.retry = Some(Instant::now() + RETRY);
    }

    /// A pauser that fails is dropped, which lifts every pause, and the app is
    /// told.
    fn pause_failed(&mut self, error: &io::Error) {
        eprintln!("pausing stopped working: {error}");
        self.pauser = None;
        self.pause_error = Some(error.to_string());
    }
}

impl Backend for System {
    fn records(&mut self) -> Vec<Record> {
        if self.monitor.is_none() && self.retry.is_none_or(|at| Instant::now() >= at) {
            self.start_monitor();
        }
        let Some(monitor) = &mut self.monitor else {
            thread::sleep(INTERVAL);
            return Vec::new();
        };
        match monitor.next_batch(INTERVAL) {
            Ok(records) => self
                .tunnel
                .apply(
                    self.started
                        .get_or_insert_with(Instant::now)
                        .elapsed()
                        .as_millis() as u64,
                    Path::new(TUNNEL).exists(),
                    records,
                )
                .into_iter()
                .map(|r| Record {
                    unix_ms: r.unix_ms as i64,
                    app_id: r.app_id,
                    app_name: r.app_name,
                    remote: r.remote,
                    bytes_up: r.bytes_up,
                    bytes_down: r.bytes_down,
                })
                .collect(),
            Err(e) => {
                self.measuring_failed(&e);
                Vec::new()
            }
        }
    }

    fn set_paused(&mut self, apps: BTreeSet<String>) {
        self.wanted.clone_from(&apps);
        if let Some(pauser) = &mut self.pauser {
            if let Err(e) = pauser.set(apps) {
                self.pause_failed(&e);
            }
        }
    }

    fn maintain(&mut self) {
        if let Some(pauser) = &mut self.pauser {
            if let Err(e) = pauser.refresh() {
                self.pause_failed(&e);
            }
        }
    }

    fn status(&mut self) -> Status {
        let (paused, not_paused) = match &self.pauser {
            Some(p) => {
                let (paused, not) = p.state();
                (paused.to_vec(), not.to_vec())
            }
            None => (
                Vec::new(),
                self.wanted
                    .iter()
                    .map(|app| NotPaused {
                        app_id: app.clone(),
                        reason: "pausing is not available".into(),
                    })
                    .collect(),
            ),
        };
        Status {
            measuring: self.monitor.is_some(),
            measure_error: self.measure_error.clone(),
            pause_error: self.pause_error.clone(),
            paused,
            not_paused,
        }
    }
}

/// systemd's watchdog: a helper that hangs is killed, which lifts its pauses.
fn alive(notify: Option<&str>) {
    let Some(path) = notify else { return };
    let address = match path.strip_prefix('@') {
        Some(name) => SocketAddr::from_abstract_name(name),
        None => SocketAddr::from_pathname(path),
    };
    if let (Ok(address), Ok(socket)) = (address, UnixDatagram::unbound()) {
        let _ = socket.send_to_addr(b"WATCHDOG=1", &address);
    }
}

/// True once this program's file has been deleted or replaced.
fn removed() -> bool {
    fs::read_link("/proc/self/exe").is_ok_and(|p| p.to_string_lossy().ends_with(" (deleted)"))
}

/// Serves until the program is removed or something fails. Every way out,
/// being killed included, lifts every pause.
pub fn run(config: Config) -> io::Result<()> {
    if let Some(app) = &config.app {
        check_app(app)?;
    }
    let notify = env::var("NOTIFY_SOCKET").ok();
    let socket = Socket::bind(Path::new(SOCKET_PATH), config)?;
    let mut system = System::start();
    let mut server = Server::new(socket);
    let mut checked: Option<Instant> = None;
    loop {
        server.step(&mut system)?;
        if checked.is_none_or(|t| t.elapsed() >= HOUSEKEEPING) {
            checked = Some(Instant::now());
            alive(notify.as_deref());
            if removed() {
                eprintln!("the helper's file is gone or changed; stopping");
                return Ok(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_right_user_and_program() {
        let (a, _b) = UnixStream::pair().unwrap();
        let (uid, pid) = peer(&a).unwrap();
        assert_eq!(pid, std::process::id() as i32);
        let any = Config { uid, app: None };
        assert!(allowed(&a, &any).unwrap());
        let other_user = Config {
            uid: uid + 1,
            app: None,
        };
        assert!(!allowed(&a, &other_user).unwrap());
        // A root-owned program that is not this test.
        let other_app = Config {
            uid,
            app: Some(fs::canonicalize("/bin/sh").unwrap()),
        };
        assert!(!allowed(&a, &other_app).unwrap_or(false));
    }

    #[test]
    fn a_deleted_app_is_seen() {
        let own = app_file(std::process::id() as i32).unwrap();
        assert!(!is_gone(&own));
        assert!(is_gone(Path::new("/nonexistent/lastgig")));
    }

    #[test]
    fn app_file_must_belong_to_root() {
        assert!(check_app(Path::new("sh")).is_err());
        assert!(check_app(&fs::canonicalize("/bin/sh").unwrap()).is_ok());
        let loose = env::temp_dir().join(format!("lastgig-app-{}", std::process::id()));
        fs::write(&loose, "x").unwrap();
        // /tmp can be written by everyone.
        assert!(check_app(&loose).is_err());
        fs::remove_file(&loose).unwrap();
    }
}
