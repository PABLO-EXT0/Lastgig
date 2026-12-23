use std::{
    env, fs,
    io::{self, BufRead, BufReader, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket},
    os::unix::fs::{chown, DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::{Child, ChildStdout, Command, ExitCode, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

use lastgig_helper_linux::{Monitor, Record};

use crate::{
    probe,
    score::{is_local, score, Check},
};

const RESULT: &str = "lastgig-measure-result.txt";
const COPY_BYTES: u64 = 200_000_000;
const DATAGRAMS: u32 = 8000;
const PLAIN_URLS: &[&str] = &[
    "http://speed.cloudflare.com/__down?bytes=25000000",
    "http://speedtest.tele2.net/10MB.zip",
    "http://cachefly.cachefly.net/10mb.test",
    "http://proof.ovh.net/files/10Mb.dat",
];
const CURL_URL: &str = "https://speed.cloudflare.com/__down?bytes=25000000";
const CURL_BYTES: u64 = 25_000_000;

pub fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--probe") {
        return match probe::main(&args[1..]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        };
    }
    let url = match args.as_slice() {
        [] => None,
        [flag, url] if flag == "--url" => Some(url.clone()),
        _ => {
            eprintln!("usage: sudo ./lastgig-measure-test [--url http://host/file]");
            return ExitCode::from(2);
        }
    };
    // SAFETY: takes nothing and cannot fail.
    if unsafe { libc::geteuid() } != 0 {
        eprintln!("Run it with sudo: measuring needs admin rights.");
        return ExitCode::from(2);
    }
    match run(url) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            let text = format!("Lastgig measuring test could not run: {e}\n{}", system());
            eprintln!("{text}");
            save(&text);
            ExitCode::from(2)
        }
    }
}

fn system() -> String {
    let read = |p: &str| fs::read_to_string(p).unwrap_or_default();
    let distro = read("/etc/os-release")
        .lines()
        .find_map(|l| l.strip_prefix("PRETTY_NAME="))
        .map_or_else(|| "unknown".into(), |v| v.trim_matches('"').to_owned());
    format!(
        "system: {distro}, kernel {}, {}, tool {}, commit {}\n",
        read("/proc/sys/kernel/osrelease").trim(),
        env::consts::ARCH,
        env!("CARGO_PKG_VERSION"),
        env!("LASTGIG_COMMIT"),
    )
}

/// Writes the result here and hands it to whoever typed sudo.
fn save(text: &str) {
    // Never write through a link someone else left under this name.
    let _ = fs::remove_file(RESULT);
    let written = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(RESULT)
        .and_then(|mut f| f.write_all(text.as_bytes()));
    match written {
        Ok(()) => {
            let id = |v: &str| env::var(v).ok().and_then(|s| s.parse::<u32>().ok());
            let _ = chown(RESULT, id("SUDO_UID"), id("SUDO_GID"));
            println!("\nSaved to {RESULT}. Send that file back.");
        }
        Err(e) => eprintln!("\nCould not save {RESULT}: {e}. Copy the text above instead."),
    }
}

/// Copies of this binary under their own names.
struct Probes(PathBuf);

impl Probes {
    fn new() -> io::Result<Self> {
        let nanos = std::time::UNIX_EPOCH
            .elapsed()
            .map_or(0, |d| d.subsec_nanos());
        let dir = env::temp_dir().join(format!("lastgig-probe-{}-{nanos}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&dir)?;
        let probes = Self(dir.canonicalize()?);
        let own = env::current_exe()?;
        for name in ["send", "receive", "udp-send", "udp-receive", "download"] {
            fs::copy(&own, probes.path(name))?;
        }
        Ok(probes)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(format!("lastgig-probe-{name}"))
    }

    fn app(&self, name: &str) -> String {
        self.path(name).to_string_lossy().into_owned()
    }

    fn start(&self, name: &str, args: &[&str]) -> io::Result<Running> {
        let mut child = Command::new(self.path(name))
            .arg("--probe")
            .args(args)
            .stdout(Stdio::piped())
            .spawn()?;
        let out = BufReader::new(child.stdout.take().expect("stdout is piped"));
        Ok(Running { child, out })
    }
}

impl Drop for Probes {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Running {
    child: Child,
    out: BufReader<ChildStdout>,
}

impl Running {
    fn line(&mut self) -> io::Result<String> {
        let mut line = String::new();
        if self.out.read_line(&mut line)? == 0 {
            return Err(io::Error::other("a test program failed, see above"));
        }
        Ok(line.trim().to_owned())
    }

    fn number(&mut self) -> io::Result<u64> {
        self.line()?.parse().map_err(io::Error::other)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// This computer's home network address, or the loopback one without it.
fn home_address() -> IpAddr {
    let found = UdpSocket::bind("0.0.0.0:0").and_then(|s| {
        // Sends nothing; only asks which address would be used.
        s.connect("192.0.2.1:9")?;
        s.local_addr()
    });
    match found {
        Ok(a) if is_local(a.ip()) && !a.ip().is_unspecified() => a.ip(),
        _ => Ipv4Addr::LOCALHOST.into(),
    }
}

/// Returns sender and receiver checks.
fn local(
    probes: &Probes,
    protocol: &str,
    ip: IpAddr,
    amount: u64,
    names: [&'static str; 2],
) -> io::Result<[Check; 2]> {
    let ip_text = ip.to_string();
    // TCP and UDP use separate apps, so their amounts stay apart.
    let (send, receive) = match protocol {
        "udp" => ("udp-send", "udp-receive"),
        _ => ("send", "receive"),
    };
    let mut receiver = probes.start(receive, &[&format!("{protocol}-receive"), &ip_text])?;
    let port = u16::try_from(receiver.number()?).map_err(io::Error::other)?;
    let to = SocketAddr::new(ip, port).to_string();
    let mut sender = probes.start(
        send,
        &[&format!("{protocol}-send"), &to, &amount.to_string()],
    )?;
    let sent = sender.number()?;
    let received = receiver.number()?;
    Ok([
        Check {
            name: names[0],
            app: probes.app(send),
            remote: ip,
            up: Some(sent),
            down: Some(0),
        },
        Check {
            name: names[1],
            app: probes.app(receive),
            remote: ip,
            up: Some(0),
            down: Some(received),
        },
    ])
}

/// What the network cards received, from the kernel's own counters.
fn cards() -> Vec<(String, u64)> {
    let Ok(dir) = fs::read_dir("/sys/class/net") else {
        return Vec::new();
    };
    dir.flatten()
        .filter(|e| e.file_name() != "lo")
        .filter_map(|e| {
            let n = fs::read_to_string(e.path().join("statistics/rx_bytes")).ok()?;
            Some((
                e.file_name().to_string_lossy().into_owned(),
                n.trim().parse().ok()?,
            ))
        })
        .collect()
}

fn download(probes: &Probes, url: Option<String>) -> (Option<Check>, Vec<String>) {
    let urls = match &url {
        Some(u) => vec![u.as_str()],
        None => PLAIN_URLS.to_vec(),
    };
    let mut notes = Vec::new();
    for url in urls {
        let before = cards();
        let got = probes
            .start("download", &["http", url])
            .and_then(|mut p| p.line());
        let after = cards();
        let fields: Option<(IpAddr, u64, u64, u64)> = got.ok().and_then(|line| {
            let mut f = line.split(' ');
            Some((
                f.next()?.parse().ok()?,
                f.next()?.parse().ok()?,
                f.next()?.parse().ok()?,
                f.next()?.parse().ok()?,
            ))
        });
        let Some((remote, sent, received, size)) = fields else {
            notes.push(format!("  no usable answer from {url}"));
            continue;
        };
        notes.push(format!(
            "  file: {url}, {size} bytes ({received} with headers)"
        ));
        // For information: how much more than the file crossed the network.
        let busiest = after
            .iter()
            .filter_map(|(name, n)| {
                let old = before.iter().find(|(b, _)| b == name)?.1;
                Some((name, n.saturating_sub(old)))
            })
            .max_by_key(|&(_, n)| n);
        if let Some((name, n)) = busiest.filter(|&(_, n)| n >= size) {
            notes.push(format!(
                "  network card {name} received {n} bytes, {:+.1}% over the file (packet headers, plus anything else running)",
                (n as f64 / size as f64 - 1.0) * 100.0
            ));
        }
        let check = Check {
            name: "internet download",
            app: probes.app("download"),
            remote,
            up: Some(sent),
            down: Some(size),
        };
        return (Some(check), notes);
    }
    (None, notes)
}

/// The same with a real program, if this computer has curl.
fn curl() -> Option<Result<Check, String>> {
    let path = env::var_os("PATH")?;
    let curl = env::split_paths(&path)
        .map(|d| d.join("curl"))
        .find(|p| p.is_file())?;
    let curl: PathBuf = curl.canonicalize().ok()?;
    let out = Command::new(&curl)
        .args(["--silent", "--show-error", "--fail", "--max-time", "60"])
        .args(["--output", "/dev/null"])
        .args(["--write-out", "%{remote_ip} %{size_download}", CURL_URL])
        .output();
    Some(check_curl(&curl, out))
}

fn check_curl(curl: &Path, out: io::Result<std::process::Output>) -> Result<Check, String> {
    let out = out.map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let (ip, size) = text.split_once(' ').ok_or("unexpected output")?;
    if size.trim().parse() != Ok(CURL_BYTES) {
        return Err(format!("got {size} bytes instead of {CURL_BYTES}"));
    }
    Ok(Check {
        name: "internet download with curl (encrypted)",
        app: curl.to_string_lossy().into_owned(),
        remote: ip
            .parse::<IpAddr>()
            .map_err(|e| e.to_string())?
            .to_canonical(),
        up: None,
        down: Some(CURL_BYTES),
    })
}

fn run(url: Option<String>) -> io::Result<bool> {
    let mut monitor = Monitor::start()?;
    let stop = Arc::new(AtomicBool::new(false));
    let measuring = thread::spawn({
        let stop = stop.clone();
        move || -> io::Result<Vec<Record>> {
            let mut records = Vec::new();
            while !stop.load(Ordering::Relaxed) {
                records.extend(monitor.next_batch(Duration::from_millis(250))?);
            }
            Ok(records)
        }
    });

    let probes = Probes::new()?;
    let home = home_address();
    println!("Copying {COPY_BYTES} bytes inside this computer ({home})...");
    let mut checks = Vec::new();
    checks.extend(local(
        &probes,
        "tcp",
        home,
        COPY_BYTES,
        ["local copy, sending side", "local copy, receiving side"],
    )?);
    println!("Sending {DATAGRAMS} datagrams the same way...");
    checks.extend(local(
        &probes,
        "udp",
        home,
        DATAGRAMS.into(),
        [
            "local datagrams (UDP), sending side",
            "local datagrams (UDP), receiving side",
        ],
    )?);

    println!("Downloading from the internet (uses about 50 MB of your quota)...");
    let mut missing = Vec::new();
    let (check, mut notes) = download(&probes, url);
    match check {
        Some(c) => checks.push(c),
        None => missing.push("internet download: nothing could be downloaded".to_owned()),
    }
    match curl() {
        Some(Ok(c)) => checks.push(c),
        Some(Err(e)) => missing.push(format!("internet download with curl: {e}")),
        None => notes.push("  curl is not installed, so that check was left out".into()),
    }

    // Let the last amounts be read.
    let wait = Instant::now();
    while wait.elapsed() < Duration::from_secs(1) && !measuring.is_finished() {
        thread::sleep(Duration::from_millis(50));
    }
    stop.store(true, Ordering::Relaxed);
    let records = measuring
        .join()
        .map_err(|_| io::Error::other("the measuring stopped unexpectedly"))??;

    let mut text = format!("Lastgig measuring test\n{}", system());
    let mut failed = 0;
    for check in &checks {
        let result = score(check, &records);
        failed += usize::from(!result.pass);
        text += &format!("\n{}\n{}\n", check.name, result.lines.join("\n"));
    }
    if !notes.is_empty() {
        text += &format!("\nnotes\n{}\n", notes.join("\n"));
    }
    for m in &missing {
        text += &format!("\nFAIL  {m}\n");
    }
    let pass = failed == 0 && missing.is_empty();
    text += &format!(
        "\nRESULT: {} ({} checks passed, {failed} failed, {} not run). Limit {}%.\n",
        if pass { "PASS" } else { "FAIL" },
        checks.len() - failed,
        missing.len(),
        crate::score::LIMIT * 100.0,
    );
    print!("\n{text}");

    // Only the test's own traffic goes into the file, never other apps'.
    text += "\nrecords of the test programs\n";
    // curl may also be running for something else, so for it the address has to
    // match as well.
    let ours = |r: &&Record| {
        checks.iter().any(|c| {
            c.app == r.app_id && (c.app.contains("/lastgig-probe-") || c.remote == r.remote)
        })
    };
    for r in records.iter().filter(ours) {
        text += &serde_json::to_string(r).map_err(io::Error::other)?;
        text.push('\n');
    }
    save(&text);
    Ok(pass)
}
