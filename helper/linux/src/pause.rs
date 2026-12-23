//! Keeps chosen programs without internet, with `bpf/pause.bpf.c`. Needs root
//! and Linux 5.12 or later.
//!
//! Everything lives only as long as this process's file descriptors, so a helper
//! that stops, crashes or is killed lifts every pause.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io,
    net::IpAddr,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    path::Path,
    time::{Duration, Instant},
};

use aya::{
    maps::{
        lpm_trie::{Key, LpmTrie},
        HashMap as BpfHashMap, Map, MapData,
    },
    programs::{
        CgroupAttachMode, CgroupSkb, CgroupSkbAttachType, CgroupSock, CgroupSockAddr, ProgramError,
    },
    Ebpf,
};
use lastgig_helper_proto::{home_ranges, NotPaused};

static PROGRAM: &[u8] = aya::include_bytes_aligned!(concat!(env!("OUT_DIR"), "/pause.bpf.o"));

const ADDRESSES_EVERY: Duration = Duration::from_secs(5);

/// The file a program runs, as the kernel names it.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct ExeKey {
    ino: u64,
    dev: u64,
}

// SAFETY: two integers with no padding, matching the C structure.
unsafe impl aya::Pod for ExeKey {}

pub struct Pauser {
    paused: BpfHashMap<MapData, ExeKey, u8>,
    marked: BpfHashMap<MapData, u64, ExeKey>,
    home4: LpmTrie<MapData, [u8; 4], u8>,
    home6: LpmTrie<MapData, [u8; 16], u8>,
    // Holds the programs attached.
    _ebpf: Ebpf,
    wanted: BTreeSet<String>,
    keys: HashSet<ExeKey>,
    home: BTreeSet<(IpAddr, u8)>,
    addresses_read: Instant,
    active: Vec<String>,
    failed: Vec<NotPaused>,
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

/// Where the unified cgroup tree is mounted.
fn cgroup_root() -> io::Result<File> {
    let mounts = fs::read_to_string("/proc/self/mountinfo")?;
    let path = mounts
        .lines()
        .find_map(|line| {
            let (mount, filesystem) = line.split_once(" - ")?;
            let mut fields = mount.split(' ').skip(3);
            let (root, point) = (fields.next()?, fields.next()?);
            (root == "/" && filesystem.starts_with("cgroup2 ")).then(|| point.to_owned())
        })
        .ok_or_else(|| io::Error::other("cgroup2 is not mounted"))?;
    File::open(path)
}

fn program<'a, T>(ebpf: &'a mut Ebpf, name: &str) -> io::Result<&'a mut T>
where
    &'a mut T: TryFrom<&'a mut aya::programs::Program, Error = ProgramError>,
{
    ebpf.program_mut(name)
        .ok_or_else(|| io::Error::other(format!("program {name} is missing")))?
        .try_into()
        .map_err(other)
}

fn attach(ebpf: &mut Ebpf, cgroup: &File) -> io::Result<()> {
    // The kernel links aya makes (Linux 5.7 and later) always allow other
    // programs beside them, and end with this process.
    let mode = CgroupAttachMode::Single;
    let create: &mut CgroupSock = program(ebpf, "created")?;
    create.load().map_err(other)?;
    create.attach(cgroup, mode).map_err(other)?;
    for name in ["connect4", "connect6", "sendmsg4", "sendmsg6"] {
        let p: &mut CgroupSockAddr = program(ebpf, name)?;
        p.load().map_err(other)?;
        p.attach(cgroup, mode).map_err(other)?;
    }
    for (name, direction) in [
        ("egress", CgroupSkbAttachType::Egress),
        ("ingress", CgroupSkbAttachType::Ingress),
    ] {
        let p: &mut CgroupSkb = program(ebpf, name)?;
        p.load().map_err(other)?;
        p.attach(cgroup, direction, mode).map_err(other)?;
    }
    Ok(())
}

/// The filesystem number the kernel uses for a mount. `stat` is not enough:
/// btrfs reports another one for every subvolume.
fn mount_device(mountinfo: &str, mount_id: &str) -> Option<u64> {
    mountinfo.lines().find_map(|line| {
        let mut fields = line.split(' ');
        if fields.next()? != mount_id {
            return None;
        }
        let (major, minor) = fields.nth(1)?.split_once(':')?;
        Some(major.parse::<u64>().ok()? << 20 | minor.parse::<u64>().ok()?)
    })
}

/// The key of the program file at `path`, seen with the mounts of `process`
/// ("self" or a PID).
fn key_of(path: &Path, process: &str) -> Option<ExeKey> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_PATH)
        .open(path)
        .ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() {
        return None;
    }
    let info = fs::read_to_string(format!("/proc/self/fdinfo/{}", file.as_raw_fd())).ok()?;
    let mount_id = info.lines().find_map(|l| l.strip_prefix("mnt_id:"))?.trim();
    let find = |p: &str| {
        let mounts = fs::read_to_string(format!("/proc/{p}/mountinfo")).ok()?;
        mount_device(&mounts, mount_id)
    };
    Some(ExeKey {
        ino: meta.ino(),
        dev: find(process).or_else(|| find("self"))?,
    })
}

fn syscall_fd(result: libc::c_long) -> io::Result<OwnedFd> {
    if result < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a descriptor the kernel just gave us.
    Ok(unsafe { OwnedFd::from_raw_fd(result as i32) })
}

/// The kernel's number for each socket a process has open.
fn socket_cookies(pid: u32) -> io::Result<Vec<u64>> {
    let mut sockets = Vec::new();
    for entry in fs::read_dir(format!("/proc/{pid}/fd"))?.flatten() {
        let is_socket =
            fs::read_link(entry.path()).is_ok_and(|to| to.to_string_lossy().starts_with("socket:"));
        if is_socket {
            sockets.extend(entry.file_name().to_string_lossy().parse::<i32>());
        }
    }
    if sockets.is_empty() {
        return Ok(Vec::new());
    }
    // SAFETY: plain system calls with no pointers.
    let process = syscall_fd(unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) })?;
    let mut cookies = Vec::new();
    for fd in sockets {
        // A copy of the program's descriptor, closed again right after.
        // SAFETY: as above.
        let copy =
            syscall_fd(unsafe { libc::syscall(libc::SYS_pidfd_getfd, process.as_raw_fd(), fd, 0) });
        let copy = match copy {
            Ok(copy) => copy,
            // Closed meanwhile.
            Err(e) if matches!(e.raw_os_error(), Some(libc::EBADF | libc::ESRCH)) => continue,
            Err(e) => return Err(e),
        };
        let mut cookie = 0u64;
        let mut len = size_of::<u64>() as libc::socklen_t;
        // SAFETY: room for one u64 and its size.
        let status = unsafe {
            libc::getsockopt(
                copy.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_COOKIE,
                (&raw mut cookie).cast(),
                &mut len,
            )
        };
        if status == 0 {
            cookies.push(cookie);
        }
    }
    Ok(cookies)
}

/// This computer's addresses with their prefix lengths.
fn addresses() -> io::Result<Vec<(IpAddr, u8)>> {
    let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: fills in a list that is freed below.
    if unsafe { libc::getifaddrs(&mut list) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let mut found = Vec::new();
    let mut entry = list;
    while !entry.is_null() {
        // SAFETY: entries and their addresses are valid until freeifaddrs, and
        // the family says which structure an address is.
        unsafe {
            let (address, mask) = ((*entry).ifa_addr, (*entry).ifa_netmask);
            if !address.is_null() && !mask.is_null() {
                match i32::from((*address).sa_family) {
                    libc::AF_INET => {
                        let a = &*address.cast::<libc::sockaddr_in>();
                        let m = &*mask.cast::<libc::sockaddr_in>();
                        let ip = IpAddr::from(a.sin_addr.s_addr.to_ne_bytes());
                        found.push((ip, m.sin_addr.s_addr.count_ones() as u8));
                    }
                    libc::AF_INET6 => {
                        let a = &*address.cast::<libc::sockaddr_in6>();
                        let m = &*mask.cast::<libc::sockaddr_in6>();
                        let ip = IpAddr::from(a.sin6_addr.s6_addr);
                        let len = u128::from_ne_bytes(m.sin6_addr.s6_addr).count_ones();
                        found.push((ip, len as u8));
                    }
                    _ => {}
                }
            }
            entry = (*entry).ifa_next;
        }
    }
    // SAFETY: the list from getifaddrs, freed once.
    unsafe { libc::freeifaddrs(list) };
    Ok(found)
}

impl Pauser {
    pub fn start() -> io::Result<Self> {
        let mut ebpf = Ebpf::load(PROGRAM).map_err(other)?;
        attach(&mut ebpf, &cgroup_root()?)?;
        let mut map = |name: &str| -> io::Result<Map> {
            ebpf.take_map(name)
                .ok_or_else(|| io::Error::other(format!("map {name} is missing")))
        };
        let paused = BpfHashMap::try_from(map("paused")?).map_err(other)?;
        let marked = BpfHashMap::try_from(map("marked")?).map_err(other)?;
        let home4 = LpmTrie::try_from(map("home4")?).map_err(other)?;
        let home6 = LpmTrie::try_from(map("home6")?).map_err(other)?;
        let mut pauser = Self {
            paused,
            marked,
            home4,
            home6,
            _ebpf: ebpf,
            wanted: BTreeSet::new(),
            keys: HashSet::new(),
            home: BTreeSet::new(),
            addresses_read: Instant::now(),
            active: Vec::new(),
            failed: Vec::new(),
        };
        pauser.read_addresses()?;
        Ok(pauser)
    }

    fn read_addresses(&mut self) -> io::Result<()> {
        self.addresses_read = Instant::now();
        let ranges: BTreeSet<_> = home_ranges(&addresses()?).into_iter().collect();
        for &(ip, len) in ranges.difference(&self.home) {
            match ip {
                IpAddr::V4(ip) => {
                    self.home4
                        .insert(&Key::new(len.into(), ip.octets()), 1, 0)
                        .map_err(other)?;
                }
                IpAddr::V6(ip) => {
                    self.home6
                        .insert(&Key::new(len.into(), ip.octets()), 1, 0)
                        .map_err(other)?;
                }
            }
        }
        for &(ip, len) in self.home.difference(&ranges) {
            // Already gone is fine.
            let _ = match ip {
                IpAddr::V4(ip) => self.home4.remove(&Key::new(len.into(), ip.octets())),
                IpAddr::V6(ip) => self.home6.remove(&Key::new(len.into(), ip.octets())),
            };
        }
        self.home = ranges;
        Ok(())
    }

    /// Replaces the list of programs to keep without internet, by path.
    pub fn set(&mut self, apps: BTreeSet<String>) -> io::Result<()> {
        self.wanted = apps;
        self.refresh()
    }

    /// Finds the paused programs' processes and sockets again. Call it a few
    /// times a second: a connection a program accepted, rather than made, is
    /// only caught here.
    pub fn refresh(&mut self) -> io::Result<()> {
        if self.addresses_read.elapsed() >= ADDRESSES_EVERY {
            self.read_addresses()?;
        }
        let own = key_of(Path::new("/proc/self/exe"), "self");
        let mut keys: BTreeMap<&str, HashSet<ExeKey>> = BTreeMap::new();
        let mut errors: BTreeMap<&str, String> = BTreeMap::new();
        for app in &self.wanted {
            if !app.starts_with('/') {
                errors.insert(app, "its path is not known".into());
                continue;
            }
            keys.entry(app)
                .or_default()
                .extend(key_of(Path::new(app), "self"));
        }

        // Running ones, which may see the file in another place (a sandbox) or
        // still run the one an update replaced.
        let mut running: Vec<(u32, &str, ExeKey)> = Vec::new();
        if !keys.is_empty() {
            for entry in fs::read_dir("/proc")?.flatten() {
                let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
                    continue;
                };
                let Ok(exe) = fs::read_link(format!("/proc/{pid}/exe")) else {
                    continue;
                };
                let exe = exe.to_string_lossy();
                let exe = exe.strip_suffix(" (deleted)").unwrap_or(&exe);
                let Some(app) = self.wanted.get(exe) else {
                    continue;
                };
                let link = format!("/proc/{pid}/exe");
                if let Some(key) = key_of(Path::new(&link), &pid.to_string()) {
                    keys.entry(app).or_default().insert(key);
                    running.push((pid, app, key));
                }
            }
        }

        let mut now = HashSet::new();
        for (&app, found) in &keys {
            if found.is_empty() {
                errors.insert(app, "the program was not found".into());
            } else if own.is_some_and(|own| found.contains(&own)) {
                errors.insert(app, "the helper does not pause itself".into());
            } else {
                now.extend(found.iter().copied());
            }
        }
        for key in now.difference(&self.keys) {
            self.paused.insert(key, 1, 0).map_err(other)?;
        }
        for key in self.keys.difference(&now) {
            self.paused.remove(key).map_err(other)?;
        }
        self.keys = now;

        let mut cookies = HashMap::new();
        for (pid, app, key) in running {
            if !self.keys.contains(&key) {
                continue;
            }
            match socket_cookies(pid) {
                Ok(found) => cookies.extend(found.into_iter().map(|c| (c, key))),
                // Gone already.
                Err(e) if matches!(e.raw_os_error(), Some(libc::ESRCH | libc::ENOENT)) => {}
                Err(e) => {
                    let text = format!("its open connections could not be reached: {e}");
                    errors.insert(app, text);
                }
            }
        }
        for (cookie, key) in cookies {
            self.marked.insert(cookie, key, 0).map_err(other)?;
        }

        self.active = keys
            .keys()
            .filter(|app| !errors.contains_key(*app))
            .map(|app| (*app).to_owned())
            .collect();
        self.failed = errors
            .into_iter()
            .map(|(app, reason)| NotPaused {
                app_id: app.to_owned(),
                reason,
            })
            .collect();
        Ok(())
    }

    /// The programs without internet, and those asked for that are not.
    pub fn state(&self) -> (&[String], &[NotPaused]) {
        (&self.active, &self.failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mounts() {
        let info = "22 1 0:21 / /proc rw - proc proc rw\n\
                    36 1 259:3 /@ / rw shared:1 - btrfs /dev/nvme0n1p3 rw\n";
        assert_eq!(mount_device(info, "36"), Some(259 << 20 | 3));
        assert_eq!(mount_device(info, "22"), Some(21));
        assert_eq!(mount_device(info, "1"), None);
    }

    #[test]
    fn keys_and_addresses_of_this_computer() {
        let key = key_of(Path::new("/proc/self/exe"), "self");
        assert!(key.is_some_and(|k| k.ino != 0));
        assert_eq!(key_of(Path::new("/nonexistent"), "self"), None);
        let all = addresses().unwrap();
        assert!(all.iter().any(|(ip, len)| ip.is_loopback() && *len >= 8));
    }
}
