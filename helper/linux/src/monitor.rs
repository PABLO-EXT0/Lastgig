//! Loads the kernel program and reads its counts. Needs root.

use std::{
    collections::{HashMap, HashSet},
    io,
    os::fd::{AsRawFd, RawFd},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use aya::{
    maps::{HashMap as BpfHashMap, MapData, RingBuf},
    programs::{BtfTracePoint, FExit, ProgramError},
    Btf, BtfError, Ebpf,
};

use crate::{address, Deltas, Record};

static PROGRAM: &[u8] = aya::include_bytes_aligned!(concat!(env!("OUT_DIR"), "/meter.bpf.o"));

/// (program on a tracepoint, tracepoint, program and function for a kernel
/// without that tracepoint)
const TCP: &[(&str, &str, &str, &str)] = &[
    (
        "tcp_send_traced",
        "sock_send_length",
        "tcp_send",
        "tcp_sendmsg",
    ),
    (
        "tcp_recv_traced",
        "sock_recv_length",
        "tcp_recv",
        "tcp_recvmsg",
    ),
];

/// (program in meter.bpf.c, kernel function)
const HOOKS: &[(&str, &str)] = &[
    ("tcp_splice", "tcp_splice_read"),
    ("udp_send", "udp_sendmsg"),
    ("udp6_send", "udpv6_sendmsg"),
    ("udp_recv", "udp_recvmsg"),
    ("udp6_recv", "udpv6_recvmsg"),
];

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct RawKey {
    pid: u32,
    family: u16,
    pad: u16,
    addr: [u8; 16],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RawCount {
    up: u64,
    down: u64,
    comm: [u8; 16],
}

// SAFETY: plain integers with no padding, matching the C structures.
unsafe impl aya::Pod for RawKey {}
unsafe impl aya::Pod for RawCount {}

/// Measures while it lives. Dropping it removes everything from the kernel, and
/// so does the process ending in any way.
pub struct Monitor {
    counts: BpfHashMap<MapData, RawKey, RawCount>,
    new_keys: RingBuf<MapData>,
    // Holds the programs attached.
    _ebpf: Ebpf,
    deltas: Deltas<RawKey>,
    exes: HashMap<u32, String>,
}

fn other(e: impl std::error::Error) -> io::Error {
    let mut text = e.to_string();
    let mut source = e.source();
    while let Some(s) = source {
        text = format!("{text}: {s}");
        source = s.source();
    }
    io::Error::other(text)
}

fn missing(name: &str) -> io::Error {
    io::Error::other(format!("program {name} is missing"))
}

/// Attaches to a kernel tracepoint. `false` means this kernel does not have it.
fn trace(ebpf: &mut Ebpf, btf: &Btf, name: &str, tracepoint: &str) -> io::Result<bool> {
    let program: &mut BtfTracePoint = ebpf
        .program_mut(name)
        .ok_or_else(|| missing(name))?
        .try_into()
        .map_err(other)?;
    let fail = |e: ProgramError| io::Error::other(format!("{tracepoint}: {}", other(e)));
    match program.load(tracepoint, btf) {
        Ok(()) => {}
        Err(ProgramError::Btf(BtfError::UnknownBtfTypeName { .. })) => return Ok(false),
        Err(e) => return Err(fail(e)),
    }
    program.attach().map_err(fail)?;
    Ok(true)
}

/// Attaches to the return of a kernel function.
fn hook(ebpf: &mut Ebpf, btf: &Btf, name: &str, function: &str) -> io::Result<()> {
    let program: &mut FExit = ebpf
        .program_mut(name)
        .ok_or_else(|| missing(name))?
        .try_into()
        .map_err(other)?;
    let fail = |e: ProgramError| io::Error::other(format!("{function}: {}", other(e)));
    program.load(function, btf).map_err(fail)?;
    program.attach().map_err(fail)?;
    Ok(())
}

fn exe_of(pid: u32) -> Option<String> {
    let path = std::fs::read_link(format!("/proc/{pid}/exe")).ok()?;
    let path = path.to_string_lossy();
    // The kernel marks a program that was replaced while running, as happens
    // during an update.
    Some(path.strip_suffix(" (deleted)").unwrap_or(&path).to_owned())
}

/// Waits until `fd` can be read or the time is up.
fn wait(fd: RawFd, time: Duration) -> io::Result<()> {
    let mut p = libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    };
    let ms = time.as_micros().div_ceil(1000).min(i32::MAX as u128) as i32;
    // SAFETY: one valid pollfd.
    if unsafe { libc::poll(&mut p, 1, ms) } < 0 {
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::Interrupted {
            return Err(e);
        }
    }
    Ok(())
}

impl Monitor {
    pub fn start() -> io::Result<Self> {
        let btf = Btf::from_sys_fs().map_err(other)?;
        let mut ebpf = Ebpf::load(PROGRAM).map_err(other)?;
        for &(traced, tracepoint, name, function) in TCP {
            if !trace(&mut ebpf, &btf, traced, tracepoint)? {
                hook(&mut ebpf, &btf, name, function)?;
            }
        }
        for &(name, function) in HOOKS {
            hook(&mut ebpf, &btf, name, function)?;
        }
        let map = |ebpf: &mut Ebpf, name: &str| {
            ebpf.take_map(name)
                .ok_or_else(|| io::Error::other(format!("map {name} is missing")))
        };
        let counts = BpfHashMap::try_from(map(&mut ebpf, "counts")?).map_err(other)?;
        let new_keys = RingBuf::try_from(map(&mut ebpf, "new_keys")?).map_err(other)?;
        Ok(Self {
            counts,
            new_keys,
            _ebpf: ebpf,
            deltas: Deltas::default(),
            exes: HashMap::new(),
        })
    }

    /// Looks up the programs behind newly seen traffic.
    fn resolve_new(&mut self) {
        while let Some(item) = self.new_keys.next() {
            let Some(pid) = item.first_chunk::<4>().copied() else {
                continue;
            };
            let pid = u32::from_ne_bytes(pid);
            if let Some(exe) = exe_of(pid) {
                self.exes.insert(pid, exe);
            }
        }
    }

    /// Waits for `interval`, then returns what moved since the last call. Call
    /// it in a loop without long gaps, so that short-lived programs can still be
    /// named. An error means measuring has stopped working.
    pub fn next_batch(&mut self, interval: Duration) -> io::Result<Vec<Record>> {
        let end = Instant::now() + interval;
        loop {
            self.resolve_new();
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            wait(self.new_keys.as_raw_fd(), left)?;
        }
        self.read()
    }

    fn read(&mut self) -> io::Result<Vec<Record>> {
        let unix_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        let mut records = Vec::new();
        let mut live = HashSet::new();
        for entry in self.counts.iter() {
            let (key, count) = match entry {
                Ok(e) => e,
                // Dropped by the kernel while we were reading.
                Err(aya::maps::MapError::KeyNotFound) => continue,
                Err(e) => return Err(other(e)),
            };
            live.insert(key);
            let Some((bytes_up, bytes_down)) = self.deltas.take(key, count.up, count.down) else {
                continue;
            };
            let Some(remote) = address(key.family, key.addr) else {
                continue;
            };
            let comm = count.comm.split(|&b| b == 0).next().unwrap_or_default();
            let app_id = self
                .exes
                .get(&key.pid)
                .cloned()
                .unwrap_or_else(|| String::from_utf8_lossy(comm).into_owned());
            let app_name = app_id.rsplit('/').next().unwrap_or(&app_id).to_owned();
            records.push(Record {
                unix_ms,
                app_id,
                app_name,
                remote,
                bytes_up,
                bytes_down,
            });
        }
        self.deltas.retain(|k| live.contains(k));
        let pids: HashSet<u32> = live.iter().map(|k| k.pid).collect();
        self.exes.retain(|pid, _| pids.contains(pid));
        Ok(records)
    }
}
