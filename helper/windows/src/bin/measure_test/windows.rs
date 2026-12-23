use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{self, BufRead, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::process::ExitCode;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use lastgig_helper_windows::addr::Locals;
use lastgig_helper_windows::etw::Monitor;
use lastgig_helper_windows::verdict::{Check, LIMIT_PERCENT};
use lastgig_helper_windows::Record;

const HELP: &str = "\
lastgig-measure-test (run as administrator)
  --url <http://...>        internet file to download instead of the default
  --local-url <http://...>  also download a file from another device at home
  --no-pause                do not wait for Enter at the end";

const INTERNET: [&str; 2] = [
    "http://speed.cloudflare.com/__down?bytes=25000000",
    "http://speedtest.tele2.net/10MB.zip",
];
const LOCAL_TCP_BYTES: usize = 50_000_000;
const UDP_PACKETS: usize = 3000;
const UDP_BYTES: usize = 1200;
const TIMEOUT: Duration = Duration::from_secs(30);
/// Events reach us within about a second; wait well past that.
const SETTLE: Duration = Duration::from_secs(4);

#[derive(Default)]
struct Args {
    url: Option<String>,
    local_url: Option<String>,
    no_pause: bool,
}

fn args() -> Result<Args, String> {
    let mut out = Args::default();
    let mut rest = std::env::args().skip(1);
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--url" => out.url = Some(rest.next().ok_or("--url needs a value")?),
            "--local-url" => out.local_url = Some(rest.next().ok_or("--local-url needs a value")?),
            "--no-pause" => out.no_pause = true,
            _ => return Err(HELP.into()),
        }
    }
    Ok(out)
}

struct Report(String);

impl Report {
    fn say(&mut self, line: impl AsRef<str>) {
        println!("{}", line.as_ref());
        let _ = writeln!(self.0, "{}", line.as_ref());
    }
}

/// What this program sent and received during one test.
struct Transfer {
    /// The address the other end has.
    remote: IpAddr,
    up: u64,
    down: u64,
}

pub fn run() -> ExitCode {
    let args = match args() {
        Ok(args) => args,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    };
    let mut report = Report(String::new());
    let code = test(&args, &mut report);
    save(&report.0);
    if !args.no_pause {
        println!("Press Enter to close.");
        let _ = io::stdin().lock().read_line(&mut String::new());
    }
    ExitCode::from(code)
}

fn save(text: &str) {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let name = format!("lastgig-measure-{now}.txt");
    // Next to the program: "Run as administrator" starts in System32.
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join(&name)));
    for path in beside.into_iter().chain([name.into()]) {
        if std::fs::write(&path, text).is_ok() {
            println!("\nResult saved to {}. Send this file back.", path.display());
            return;
        }
    }
    println!("\nCould not save the result file; copy the text above instead.");
}

/// 0 passed, 1 failed, 2 could not run.
fn test(args: &Args, report: &mut Report) -> u8 {
    report.say(format!(
        "Lastgig measuring test {} (limit {LIMIT_PERCENT}%)",
        env!("CARGO_PKG_VERSION")
    ));
    let mut monitor = match Monitor::start("Lastgig measuring test") {
        Ok(monitor) => monitor,
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
            report.say("Not run: right-click the program and choose \"Run as administrator\".");
            return 2;
        }
        Err(e) => {
            report.say(format!("Not run: could not start measuring: {e}"));
            return 2;
        }
    };
    thread::sleep(Duration::from_secs(1));

    let mut checks: Vec<Check> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let mut seen: Vec<Record> = Vec::new();

    // This computer's address toward the internet is also the one a local copy
    // to ourselves can use. Nothing is sent by asking.
    let own = |bind: &str, far: &str| -> Option<IpAddr> {
        let socket = UdpSocket::bind(bind).ok()?;
        socket.connect(far).ok()?;
        Some(socket.local_addr().ok()?.ip())
    };
    let v4 = own("0.0.0.0:0", "192.0.2.1:9").unwrap_or(IpAddr::from([127, 0, 0, 1]));
    let v6 = own("[::]:0", "[2001:db8::1]:9");
    let locals = Locals::new(Vec::new());

    let mut locals_tests = vec![("local TCP IPv4", v4, false), ("local UDP IPv4", v4, true)];
    match v6 {
        Some(v6) => {
            locals_tests.push(("local TCP IPv6", v6, false));
            locals_tests.push(("local UDP IPv6", v6, true));
        }
        None => report.say("SKIP  local IPv6: this PC has no IPv6 route"),
    }
    let me = std::process::id();
    let my_file = format!("\\{}", my_file_name());
    let is_me = |r: &Record| r.app_id.ends_with(&my_file) || r.app_id == format!("pid:{me}");

    let mut run = |name: &str,
                   home: bool,
                   required: bool,
                   transfer: &dyn Fn() -> io::Result<Transfer>,
                   report: &mut Report|
     -> bool {
        seen.extend(monitor.records().try_iter());
        report.say(format!("...   {name}"));
        let done = transfer();
        thread::sleep(SETTLE);
        let records: Vec<Record> = monitor.records().try_iter().collect();
        seen.extend(records.iter().cloned());
        let t = match done {
            Ok(t) => t,
            Err(e) => {
                let line = format!("{name}: the transfer itself failed: {e}");
                if required {
                    errors.push(line);
                } else {
                    report.say(format!("SKIP  {line}"));
                }
                return false;
            }
        };
        // Bytes this program moved, split the way the meter would split them.
        let mut sums: BTreeMap<bool, (u64, u64)> = BTreeMap::new();
        for r in records.iter().filter(|r| is_me(r)) {
            let at_home = r.remote == t.remote.to_canonical() && home || locals.is_home(r.remote);
            let sum = sums.entry(at_home).or_default();
            sum.0 += r.bytes_up;
            sum.1 += r.bytes_down;
        }
        let (right_up, right_down) = sums.get(&home).copied().unwrap_or_default();
        let (wrong_up, wrong_down) = sums.get(&!home).copied().unwrap_or_default();
        let (column, other) = if home {
            ("home", "internet")
        } else {
            ("internet", "home")
        };
        let size = t.up.max(t.down);
        let mut add = |column, direction, expected, measured| {
            let check = Check {
                test: name.into(),
                column,
                direction,
                expected,
                measured,
                transfer: size,
            };
            report.say(check.line());
            checks.push(check);
        };
        add(column, "down", t.down, right_down);
        // A download's upload is only the request: too small to judge.
        if t.up * 100 > size {
            add(column, "up", t.up, right_up);
        }
        add(other, "both", 0, wrong_up + wrong_down);
        true
    };

    for (name, ip, udp) in locals_tests {
        let copy = move || if udp { local_udp(ip) } else { local_tcp(ip) };
        run(name, true, true, &copy, report);
    }
    if let Some(url) = &args.local_url {
        run(
            "home device download",
            true,
            true,
            &|| download(url, None),
            report,
        );
    }

    let urls: Vec<&str> = match &args.url {
        Some(url) => vec![url],
        None => INTERNET.to_vec(),
    };
    for (label, want_v6) in [("internet IPv4", false), ("internet IPv6", true)] {
        if want_v6 && v6.is_none() {
            report.say("SKIP  internet IPv6: this PC has no IPv6 route");
            continue;
        }
        let fetch = || {
            let mut last = io::Error::other("no address to download from");
            for url in &urls {
                match download(url, Some(want_v6)) {
                    Ok(t) => return Ok(t),
                    Err(e) => last = e,
                }
            }
            Err(last)
        };
        run(label, false, !want_v6, &fetch, report);
    }

    let running = monitor.is_running();
    let stats = monitor.stop();
    seen.extend(monitor.records().try_iter());

    report.say("");
    for column in ["home", "internet"] {
        for direction in ["down", "up", "both"] {
            let of: Vec<&Check> = checks
                .iter()
                .filter(|c| c.column == column && c.direction == direction)
                .collect();
            let Some(worst) = of
                .iter()
                .max_by(|a, b| a.error_percent().abs().total_cmp(&b.error_percent().abs()))
            else {
                continue;
            };
            let what = if direction == "both" {
                "leaked in"
            } else {
                direction
            };
            report.say(format!(
                "Column {column:<8} {what:<9} {}  worst error {:+.2}%",
                if of.iter().all(|c| c.passed()) {
                    "PASS"
                } else {
                    "FAIL"
                },
                worst.error_percent()
            ));
        }
    }
    for error in &errors {
        report.say(format!("FAIL  {error}"));
    }
    if stats.lost > 0 {
        report.say(format!(
            "FAIL  Windows dropped {} events or buffers",
            stats.lost
        ));
    }
    if !running {
        report.say("FAIL  measuring stopped before the test ended");
    }
    let passed = running
        && stats.lost == 0
        && errors.is_empty()
        && !checks.is_empty()
        && checks.iter().all(Check::passed);
    report.say(if passed {
        "RESULT: PASS"
    } else {
        "RESULT: FAIL"
    });

    report.say("\nDetails");
    for ((protocol, direction, is_v6), count) in &stats.events {
        report.say(format!(
            "events {protocol:?} {direction:?} IPv{}: {count}",
            if *is_v6 { 6 } else { 4 }
        ));
    }
    report.say(format!(
        "events with the addresses the other way round: {}",
        stats.swapped
    ));
    // Names and totals only, no addresses or paths. A VPN or an antivirus that
    // relays traffic shows up here.
    let mut apps: BTreeMap<&str, (u64, u64)> = BTreeMap::new();
    for r in &seen {
        let sum = apps.entry(&r.app_name).or_default();
        sum.0 += r.bytes_up;
        sum.1 += r.bytes_down;
    }
    for (app, (up, down)) in apps {
        report.say(format!("app {app}: up {up} down {down}"));
    }
    u8::from(!passed)
}

fn my_file_name() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.file_name()?.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "lastgig-measure-test.exe".into())
}

/// A copy from this program to itself through one of the PC's own addresses.
/// It both sends and receives, so both amounts count.
fn local_tcp(ip: IpAddr) -> io::Result<Transfer> {
    let listener = TcpListener::bind((ip, 0))?;
    let address = listener.local_addr()?;
    let client = TcpStream::connect_timeout(&address, TIMEOUT)?;
    let (mut server, _) = listener.accept()?;
    client.set_read_timeout(Some(TIMEOUT))?;
    server.set_write_timeout(Some(TIMEOUT))?;
    let sender = thread::spawn(move || -> io::Result<()> {
        let block = [7u8; 64 * 1024];
        let mut left = LOCAL_TCP_BYTES;
        while left > 0 {
            let n = left.min(block.len());
            server.write_all(&block[..n])?;
            left -= n;
        }
        Ok(())
    });
    let received = io::copy(&mut &client, &mut io::sink())?;
    sender
        .join()
        .map_err(|_| io::Error::other("sender failed"))??;
    Ok(Transfer {
        remote: ip,
        up: LOCAL_TCP_BYTES as u64,
        down: received,
    })
}

fn local_udp(ip: IpAddr) -> io::Result<Transfer> {
    let receiver = UdpSocket::bind((ip, 0))?;
    receiver.set_read_timeout(Some(Duration::from_secs(2)))?;
    let sender = UdpSocket::bind((ip, 0))?;
    sender.connect(receiver.local_addr()?)?;
    let reader = thread::spawn(move || {
        let mut buffer = [0u8; 2048];
        let mut total = 0u64;
        while total < (UDP_PACKETS * UDP_BYTES) as u64 {
            match receiver.recv(&mut buffer) {
                Ok(n) => total += n as u64,
                Err(_) => break,
            }
        }
        total
    });
    let mut sent = 0u64;
    for i in 0..UDP_PACKETS {
        sent += sender.send(&[7u8; UDP_BYTES])? as u64;
        // Paced, so the receiver keeps up.
        if i % 20 == 19 {
            thread::sleep(Duration::from_millis(2));
        }
    }
    let received = reader
        .join()
        .map_err(|_| io::Error::other("reader failed"))?;
    Ok(Transfer {
        remote: ip,
        up: sent,
        down: received,
    })
}

/// A plain HTTP download, so the bytes on the connection can be counted
/// exactly (headers included) and compared.
fn download(url: &str, want_v6: Option<bool>) -> io::Result<Transfer> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| io::Error::other("only http:// addresses work here"))?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let with_port = if host.rsplit(']').next().is_some_and(|s| s.contains(':')) {
        host.to_string()
    } else {
        format!("{host}:80")
    };
    let address: SocketAddr = with_port
        .to_socket_addrs()?
        .find(|a| want_v6.is_none_or(|v6| a.is_ipv6() == v6))
        .ok_or_else(|| io::Error::other("no address of that kind"))?;
    let mut stream = TcpStream::connect_timeout(&address, TIMEOUT)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    let request = format!(
        "GET /{path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: measure-test\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(request.as_bytes())?;
    let mut buffer = vec![0u8; 64 * 1024];
    let n = stream.read(&mut buffer)?;
    let status = String::from_utf8_lossy(&buffer[..n.min(32)]).into_owned();
    if !status.starts_with("HTTP/1.1 200") && !status.starts_with("HTTP/1.0 200") {
        return Err(io::Error::other(format!(
            "the server answered {:?}",
            status.lines().next().unwrap_or("")
        )));
    }
    let down = n as u64 + io::copy(&mut stream, &mut io::sink())?;
    if down < 1_000_000 {
        return Err(io::Error::other("the file is smaller than 1 MB"));
    }
    Ok(Transfer {
        remote: address.ip(),
        up: request.len() as u64,
        down,
    })
}
