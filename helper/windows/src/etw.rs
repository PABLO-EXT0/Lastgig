//! Measuring: a private real-time ETW session on the kernel's network events.
//!
//! It uses its own system logger session (Windows 8 and later), so it does not
//! take over the shared "NT Kernel Logger". Needs admin rights.

use std::collections::{BTreeMap, HashMap};
use std::io;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS};
use windows_sys::Win32::System::Diagnostics::Etw::{
    CloseTrace, ControlTraceW, OpenTraceW, ProcessTrace, StartTraceW, CONTROLTRACE_HANDLE,
    EVENT_RECORD, EVENT_TRACE_CONTROL_STOP, EVENT_TRACE_FLAG_NETWORK_TCPIP, EVENT_TRACE_LOGFILEW,
    EVENT_TRACE_PROPERTIES, EVENT_TRACE_REAL_TIME_MODE, EVENT_TRACE_SYSTEM_LOGGER_MODE,
    PROCESSTRACE_HANDLE, PROCESS_TRACE_MODE_EVENT_RECORD, PROCESS_TRACE_MODE_REAL_TIME,
    WNODE_FLAG_TRACED_GUID,
};

use crate::addr::Locals;
use crate::events::{self, Direction, Protocol};
use crate::record::{app_name, Record};
use crate::sys;

/// Provider of the classic TcpIp events.
const TCP_IP: GUID = GUID::from_u128(0x9a280ac0_c8e0_11d1_84e2_00c04fb998a2);
/// Provider of the classic UdpIp events.
const UDP_IP: GUID = GUID::from_u128(0xbf3a50c5_a9c9_4988_a005_2df0b7c80f80);

/// How long a program's path is trusted before asking again (PIDs are reused).
const PATH_AGE: Duration = Duration::from_secs(2);
const LOCALS_AGE: Duration = Duration::from_secs(5);

/// What was seen while measuring, to judge whether the numbers can be trusted.
#[derive(Debug, Default, Clone)]
pub struct Stats {
    /// Events per (protocol, direction, IPv6).
    pub events: BTreeMap<(Protocol, Direction, bool), u64>,
    /// Events where `daddr` was this computer and `saddr` was not.
    pub swapped: u64,
    /// Events and buffers Windows dropped. Not zero means an undercount.
    pub lost: u64,
}

/// A running measurement. Dropping it stops the session.
pub struct Monitor {
    session: CONTROLTRACE_HANDLE,
    consumer: Option<JoinHandle<Stats>>,
    records: Receiver<Record>,
    lost: u64,
}

/// `EVENT_TRACE_PROPERTIES` followed by room for the session name, as Windows
/// wants it.
#[repr(C)]
struct Properties {
    base: EVENT_TRACE_PROPERTIES,
    name: [u16; 128],
}

impl Properties {
    fn new() -> Self {
        // SAFETY: a C structure for which all zeroes is valid.
        let mut p: Self = unsafe { std::mem::zeroed() };
        p.base.Wnode.BufferSize = size_of::<Self>() as u32;
        p.base.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        p.base.Wnode.ClientContext = 2; // system time
        p.base.LoggerNameOffset = std::mem::offset_of!(Properties, name) as u32;
        p.base.LogFileMode = EVENT_TRACE_REAL_TIME_MODE | EVENT_TRACE_SYSTEM_LOGGER_MODE;
        p.base.EnableFlags = EVENT_TRACE_FLAG_NETWORK_TCPIP;
        p.base.BufferSize = 64; // KB
        p.base.MinimumBuffers = 32;
        p.base.MaximumBuffers = 256;
        p.base.FlushTimer = 1; // seconds
        p
    }
}

/// Stops a session by handle, or by name when the handle is zero.
fn stop_session(session: CONTROLTRACE_HANDLE, name: *const u16) -> Option<u64> {
    let mut p = Properties::new();
    // SAFETY: the properties have the size they declare.
    let status = unsafe { ControlTraceW(session, name, &mut p.base, EVENT_TRACE_CONTROL_STOP) };
    (status == 0).then(|| u64::from(p.base.EventsLost) + u64::from(p.base.RealTimeBuffersLost))
}

struct State {
    send: Sender<Record>,
    locals: Locals,
    locals_read: Instant,
    paths: HashMap<u32, (Instant, Option<String>)>,
    stats: Stats,
}

impl State {
    fn path(&mut self, pid: u32) -> Option<String> {
        let now = Instant::now();
        match self.paths.get(&pid) {
            Some((read, path)) if now.duration_since(*read) < PATH_AGE => path.clone(),
            old => {
                // Keep the last known path of a program that has just exited.
                let path = sys::process_path(pid).or_else(|| old.and_then(|(_, p)| p.clone()));
                self.paths.insert(pid, (now, path.clone()));
                path
            }
        }
    }

    fn event(&mut self, protocol: Protocol, opcode: u8, unix_ms: u64, data: &[u8]) {
        let Some(event) = events::parse(protocol, opcode, data) else {
            return;
        };
        if self.locals_read.elapsed() > LOCALS_AGE {
            self.locals = sys::locals();
            self.locals_read = Instant::now();
        }
        let key = (protocol, event.direction, event.daddr.is_ipv6());
        *self.stats.events.entry(key).or_default() += 1;
        let remote = event.remote(&self.locals);
        if remote != event.daddr {
            self.stats.swapped += 1;
        }
        let (app_id, name) = match self.path(event.pid) {
            Some(path) => {
                let name = app_name(&path);
                (path, name)
            }
            None => (format!("pid:{}", event.pid), "unknown".into()),
        };
        let size = u64::from(event.size);
        let (bytes_up, bytes_down) = match event.direction {
            Direction::Up => (size, 0),
            Direction::Down => (0, size),
        };
        // Fails only when nobody is listening any more.
        let _ = self.send.send(Record {
            unix_ms,
            app_id,
            app_name: name,
            remote: remote.to_canonical(),
            bytes_up,
            bytes_down,
        });
    }
}

unsafe extern "system" fn on_event(record: *mut EVENT_RECORD) {
    // SAFETY: Windows passes a valid record; UserContext is the `State` given
    // to OpenTraceW, used only by the thread inside ProcessTrace.
    unsafe {
        let record = &*record;
        let id = record.EventHeader.ProviderId;
        let same = |g: GUID| {
            (id.data1, id.data2, id.data3, id.data4) == (g.data1, g.data2, g.data3, g.data4)
        };
        let protocol = if same(TCP_IP) {
            Protocol::Tcp
        } else if same(UDP_IP) {
            Protocol::Udp
        } else {
            return;
        };
        if record.UserData.is_null() {
            return;
        }
        let data = std::slice::from_raw_parts(
            record.UserData.cast::<u8>(),
            usize::from(record.UserDataLength),
        );
        // FILETIME (100 ns since 1601) to Unix milliseconds.
        let unix_ms =
            (record.EventHeader.TimeStamp - 116_444_736_000_000_000).max(0) as u64 / 10_000;
        let state = &mut *record.UserContext.cast::<State>();
        state.event(
            protocol,
            record.EventHeader.EventDescriptor.Opcode,
            unix_ms,
            data,
        );
    }
}

impl Monitor {
    /// Starts measuring. A leftover session with the same name is stopped
    /// first. `PermissionDenied` means no admin rights.
    pub fn start(session_name: &str) -> io::Result<Self> {
        if session_name.len() >= 128 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let name = sys::wide(session_name);
        let mut session = CONTROLTRACE_HANDLE { Value: 0 };
        let start = |session: &mut CONTROLTRACE_HANDLE| {
            let mut p = Properties::new();
            // SAFETY: the name is terminated and fits in the properties.
            unsafe { StartTraceW(session, name.as_ptr(), &mut p.base) }
        };
        let mut status = start(&mut session);
        if status == ERROR_ALREADY_EXISTS {
            stop_session(CONTROLTRACE_HANDLE { Value: 0 }, name.as_ptr());
            status = start(&mut session);
        }
        if status == ERROR_ACCESS_DENIED {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        if status != 0 {
            return Err(io::Error::from_raw_os_error(status as i32));
        }

        let (send, records) = mpsc::channel();
        let (opened, open_result) = mpsc::channel();
        let consumer = std::thread::spawn(move || {
            let mut state = Box::new(State {
                send,
                locals: sys::locals(),
                locals_read: Instant::now(),
                paths: HashMap::new(),
                stats: Stats::default(),
            });
            let mut name = name;
            // SAFETY: a C structure for which all zeroes is valid. `name` and
            // `state` outlive ProcessTrace.
            unsafe {
                let mut log: EVENT_TRACE_LOGFILEW = std::mem::zeroed();
                log.LoggerName = name.as_mut_ptr();
                log.Anonymous1.ProcessTraceMode =
                    PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
                log.Anonymous2.EventRecordCallback = Some(on_event);
                log.Context = (&raw mut *state).cast();
                let trace: PROCESSTRACE_HANDLE = OpenTraceW(&mut log);
                if trace.Value == u64::MAX {
                    let _ = opened.send(Err(io::Error::last_os_error()));
                } else {
                    let _ = opened.send(Ok(()));
                    // Returns once the session is stopped and drained.
                    ProcessTrace(&trace, 1, std::ptr::null(), std::ptr::null());
                    CloseTrace(trace);
                }
            }
            state.stats
        });
        let monitor = Self {
            session,
            consumer: Some(consumer),
            records,
            lost: 0,
        };
        match open_result.recv() {
            Ok(Ok(())) => Ok(monitor),
            Ok(Err(error)) => Err(error),
            Err(_) => Err(io::Error::other("the event reader stopped")),
        }
    }

    /// One record per send or receive, about a second after it happens.
    pub fn records(&self) -> &Receiver<Record> {
        &self.records
    }

    /// False once events have stopped arriving: the meter must then say so.
    pub fn is_running(&self) -> bool {
        self.consumer.as_ref().is_some_and(|c| !c.is_finished())
    }

    /// Stops measuring. Records not yet read stay readable.
    pub fn stop(&mut self) -> Stats {
        let Some(consumer) = self.consumer.take() else {
            return Stats::default();
        };
        self.lost = stop_session(self.session, std::ptr::null()).unwrap_or(0);
        let mut stats = consumer.join().unwrap_or_default();
        stats.lost = self.lost;
        stats
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.stop();
    }
}
