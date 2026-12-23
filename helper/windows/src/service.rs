//! The service: measures, pauses, and talks to the app over a named pipe.
//!
//! Who gets in: the pipe's permissions allow only the one user the helper was
//! installed for, and, unless installed with `--any-app`, the program at the
//! other end must be the installed app file. Remote computers are refused. This
//! is no wall against a hostile program of the same user, which can steer the
//! app it runs beside.

use std::collections::BTreeSet;
use std::io;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use lastgig_helper_proto::pipe::Pipe;
use lastgig_helper_proto::server::{Backend, Listener, Server};
use lastgig_helper_proto::{NotPaused, Record, Status, PIPE_NAME};
use windows_sys::Win32::Foundation::{
    GetLastError, LocalFree, ERROR_NO_DATA, ERROR_PIPE_CONNECTED, HANDLE, INVALID_HANDLE_VALUE,
    NO_ERROR,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeClientProcessId,
    PIPE_NOWAIT, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
};
use windows_sys::Win32::System::Services::*;

use crate::etw::Monitor;
use crate::filters::{pipe_permissions, same_path};
use crate::record::per_second;
use crate::sys;
use crate::wfp::Pauser;

pub const SERVICE_NAME: &str = "LastgigHelper";

const INTERVAL: Duration = Duration::from_millis(200);
const RETRY: Duration = Duration::from_secs(5);
const MAINTAIN: Duration = Duration::from_secs(2);
/// Waiting pipe plus connected ones.
const MAX_INSTANCES: u32 = 8;

#[derive(Debug, Clone)]
pub struct Config {
    /// The one user who may connect.
    pub sid: String,
    /// The app's program file. `None` lets any program of that user in.
    pub app: Option<String>,
}

/// The security descriptor new pipes are made with.
struct Permissions(PSECURITY_DESCRIPTOR);

impl Drop for Permissions {
    fn drop(&mut self) {
        // SAFETY: allocated by the conversion below, freed once.
        unsafe { LocalFree(self.0) };
    }
}

struct PipeListener {
    permissions: Permissions,
    waiting: Option<Pipe>,
    app: Option<String>,
    /// The app's file: the one installed for, else the last one let in.
    watched: Option<String>,
}

impl PipeListener {
    fn new(config: &Config) -> io::Result<Self> {
        let text = pipe_permissions(&config.sid).ok_or(io::ErrorKind::InvalidInput)?;
        let text = sys::wide(&text);
        let mut descriptor = null_mut();
        // SAFETY: a terminated string; the result is freed on drop.
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                text.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut listener = Self {
            permissions: Permissions(descriptor),
            waiting: None,
            app: config.app.clone(),
            watched: config.app.clone(),
        };
        // Fails if anything else already holds the name.
        listener.waiting = Some(listener.instance(FILE_FLAG_FIRST_PIPE_INSTANCE)?);
        Ok(listener)
    }

    fn instance(&self, first: u32) -> io::Result<Pipe> {
        let name = sys::wide(PIPE_NAME);
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.permissions.0,
            bInheritHandle: 0,
        };
        // SAFETY: terminated name and valid attributes; the handle is checked
        // and then owned by the Pipe.
        unsafe {
            let handle: HANDLE = CreateNamedPipeW(
                name.as_ptr(),
                PIPE_ACCESS_DUPLEX | first,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS,
                MAX_INSTANCES,
                1 << 20,
                1 << 16,
                0,
                &attributes,
            );
            if handle == INVALID_HANDLE_VALUE {
                Err(io::Error::last_os_error())
            } else {
                Ok(Pipe::from_handle(handle))
            }
        }
    }

    fn allowed(&mut self, pipe: &Pipe) -> bool {
        let mut pid = 0;
        // SAFETY: a connected pipe handle.
        let known = unsafe { GetNamedPipeClientProcessId(pipe.handle(), &mut pid) } != 0;
        let path = known.then(|| sys::process_path(pid)).flatten();
        match &self.app {
            Some(app) => path.is_some_and(|path| same_path(&path, app)),
            None => {
                self.watched = path;
                true
            }
        }
    }
}

impl Listener for PipeListener {
    type Conn = Pipe;

    fn accept(&mut self) -> Option<Pipe> {
        if self.waiting.is_none() {
            // None is free while the most connections are open.
            self.waiting = self.instance(0).ok();
        }
        let pipe = self.waiting.as_ref()?;
        // SAFETY: a pipe handle in no-wait mode.
        let error = unsafe {
            match ConnectNamedPipe(pipe.handle(), null_mut()) {
                0 => GetLastError(),
                // Listening from now on; nobody there yet.
                _ => NO_ERROR,
            }
        };
        match error {
            ERROR_PIPE_CONNECTED => {}
            // Came and left again.
            ERROR_NO_DATA => {
                // SAFETY: our pipe.
                unsafe { DisconnectNamedPipe(pipe.handle()) };
                return None;
            }
            _ => return None,
        }
        let pipe = self.waiting.take()?;
        self.waiting = self.instance(0).ok();
        if self.allowed(&pipe) {
            Some(pipe)
        } else {
            None
        }
    }

    fn app_gone(&mut self) -> bool {
        // Only a file that is certainly not there.
        self.watched.as_deref().is_some_and(|path| {
            std::fs::metadata(path).is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
        })
    }
}

#[derive(Default)]
struct System {
    monitor: Option<Monitor>,
    measure_error: Option<String>,
    retry: Option<Instant>,
    pauser: Option<Pauser>,
    pause_error: Option<String>,
    maintained: Option<Instant>,
    wanted: BTreeSet<String>,
}

impl System {
    fn start() -> Self {
        let mut system = Self::default();
        match Pauser::start() {
            Ok(p) => system.pauser = Some(p),
            Err(e) => system.pause_error = Some(e.to_string()),
        }
        system.start_monitor();
        system
    }

    fn start_monitor(&mut self) {
        match Monitor::start("Lastgig Helper") {
            Ok(m) => {
                self.monitor = Some(m);
                self.measure_error = None;
            }
            Err(e) => {
                self.measure_error = Some(e.to_string());
                self.retry = Some(Instant::now() + RETRY);
            }
        }
    }

    /// A pauser that fails is dropped, which lifts every pause, and the app is
    /// told.
    fn pause_failed(&mut self, error: &io::Error) {
        self.pauser = None;
        self.pause_error = Some(error.to_string());
    }
}

impl Backend for System {
    fn records(&mut self) -> Vec<Record> {
        if self.monitor.is_none() && self.retry.is_none_or(|at| Instant::now() >= at) {
            self.start_monitor();
        }
        let Some(monitor) = &self.monitor else {
            std::thread::sleep(INTERVAL);
            return Vec::new();
        };
        let end = Instant::now() + INTERVAL;
        let mut events = Vec::new();
        let stopped = loop {
            let left = end.saturating_duration_since(Instant::now());
            match monitor.records().recv_timeout(left) {
                Ok(record) => events.push(record),
                Err(RecvTimeoutError::Timeout) => break !monitor.is_running(),
                Err(RecvTimeoutError::Disconnected) => break true,
            }
            if left.is_zero() {
                break false;
            }
        };
        if stopped {
            self.monitor = None;
            self.measure_error = Some("the event reader stopped".into());
            self.retry = Some(Instant::now() + RETRY);
        }
        per_second(events)
            .into_iter()
            .map(|r| Record {
                unix_ms: r.unix_ms as i64,
                app_id: r.app_id,
                app_name: r.app_name,
                remote: r.remote,
                bytes_up: r.bytes_up,
                bytes_down: r.bytes_down,
            })
            .collect()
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
        if self.maintained.is_some_and(|t| t.elapsed() < MAINTAIN) {
            return;
        }
        self.maintained = Some(Instant::now());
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

static CONFIG: OnceLock<Config> = OnceLock::new();
static STOP: AtomicBool = AtomicBool::new(false);
static STATUS_HANDLE: OnceLock<usize> = OnceLock::new();

fn report(state: SERVICE_STATUS_CURRENT_STATE, failure: u32) {
    let Some(&handle) = STATUS_HANDLE.get() else {
        return;
    };
    let status = SERVICE_STATUS {
        dwServiceType: SERVICE_WIN32_OWN_PROCESS,
        dwCurrentState: state,
        dwControlsAccepted: if state == SERVICE_RUNNING {
            SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN
        } else {
            0
        },
        dwWin32ExitCode: failure,
        dwServiceSpecificExitCode: 0,
        dwCheckPoint: 0,
        dwWaitHint: 10_000,
    };
    // SAFETY: the handle from registration and a valid structure.
    unsafe { SetServiceStatus(handle as SERVICE_STATUS_HANDLE, &status) };
}

unsafe extern "system" fn control(
    code: u32,
    _event: u32,
    _data: *mut core::ffi::c_void,
    _context: *mut core::ffi::c_void,
) -> u32 {
    if code == SERVICE_CONTROL_STOP || code == SERVICE_CONTROL_SHUTDOWN {
        STOP.store(true, Ordering::SeqCst);
        report(SERVICE_STOP_PENDING, 0);
    }
    NO_ERROR
}

fn serve(config: &Config) -> io::Result<()> {
    let listener = PipeListener::new(config)?;
    let mut system = System::start();
    let mut server = Server::new(listener);
    report(SERVICE_RUNNING, 0);
    while !STOP.load(Ordering::SeqCst) {
        server.step(&mut system)?;
    }
    Ok(())
}

unsafe extern "system" fn service_main(_count: u32, _args: *mut windows_sys::core::PWSTR) {
    let name = sys::wide(SERVICE_NAME);
    // SAFETY: a terminated name and a handler that lives for the process.
    let handle = unsafe { RegisterServiceCtrlHandlerExW(name.as_ptr(), Some(control), null()) };
    if handle.is_null() {
        return;
    }
    let _ = STATUS_HANDLE.set(handle as usize);
    report(SERVICE_START_PENDING, 0);
    let failed = CONFIG.get().is_none_or(|c| serve(c).is_err());
    // A failure code makes Windows restart the service.
    report(SERVICE_STOPPED, u32::from(failed));
}

/// Runs under the service manager. Fails if started by hand.
pub fn run(config: Config) -> io::Result<()> {
    let _ = CONFIG.set(config);
    let mut name = sys::wide(SERVICE_NAME);
    let table = [
        SERVICE_TABLE_ENTRYW {
            lpServiceName: name.as_mut_ptr(),
            lpServiceProc: Some(service_main),
        },
        SERVICE_TABLE_ENTRYW {
            lpServiceName: null_mut(),
            lpServiceProc: None,
        },
    ];
    // SAFETY: the table ends with an empty entry and outlives the call.
    if unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
