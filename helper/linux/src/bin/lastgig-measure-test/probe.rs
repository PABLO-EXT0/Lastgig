//! The programs that move the data. Each is a copy of this binary under its own
//! name, started with `--probe`, so that the measuring has a separate app to
//! find. They print what they really moved, which is what the result is compared
//! with.

use std::{
    env,
    io::{self, BufRead, BufReader, Read, Write},
    net::{IpAddr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket},
    thread,
    time::Duration,
};

const TIMEOUT: Duration = Duration::from_secs(30);
const DATAGRAM: usize = 1200;

pub fn main(args: &[String]) -> io::Result<()> {
    let bad = || io::Error::other("bad probe arguments");
    let arg = |i: usize| args.get(i).map(String::as_str).ok_or_else(bad);
    match arg(0)? {
        "tcp-receive" => tcp_receive(arg(1)?.parse().map_err(|_| bad())?),
        "tcp-send" => tcp_send(
            arg(1)?.parse().map_err(|_| bad())?,
            arg(2)?.parse().map_err(|_| bad())?,
        ),
        "udp-receive" => udp_receive(arg(1)?.parse().map_err(|_| bad())?),
        "udp-send" => udp_send(
            arg(1)?.parse().map_err(|_| bad())?,
            arg(2)?.parse().map_err(|_| bad())?,
        ),
        "http" => http(arg(1)?),
        _ => Err(bad()),
    }
}

fn say(line: impl std::fmt::Display) -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "{line}")?;
    out.flush()
}

fn tcp_receive(ip: IpAddr) -> io::Result<()> {
    let listener = TcpListener::bind((ip, 0))?;
    say(listener.local_addr()?.port())?;
    let (mut stream, _) = listener.accept()?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    say(io::copy(&mut stream, &mut io::sink())?)
}

fn tcp_send(to: SocketAddr, bytes: u64) -> io::Result<()> {
    let mut stream = TcpStream::connect_timeout(&to, TIMEOUT)?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    let sent = io::copy(&mut io::repeat(0x5a).take(bytes), &mut stream)?;
    say(sent)
}

fn udp_receive(ip: IpAddr) -> io::Result<()> {
    let socket = UdpSocket::bind((ip, 0))?;
    say(socket.local_addr()?.port())?;
    socket.set_read_timeout(Some(TIMEOUT))?;
    let mut buffer = [0u8; DATAGRAM];
    let mut total = 0u64;
    loop {
        match socket.recv_from(&mut buffer) {
            Ok((n, _)) => total += n as u64,
            // Quiet after the first datagram: the sender has finished.
            Err(_) if total > 0 => break,
            Err(e) => return Err(e),
        }
        socket.set_read_timeout(Some(Duration::from_secs(1)))?;
    }
    say(total)
}

fn udp_send(to: SocketAddr, count: u32) -> io::Result<()> {
    // Not connected, as with most QUIC traffic, so the address travels with
    // each datagram.
    let socket = UdpSocket::bind(if to.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" })?;
    let data = [0x5au8; DATAGRAM];
    let mut total = 0u64;
    for i in 0..count {
        total += socket.send_to(&data, to)? as u64;
        if i % 16 == 15 {
            thread::sleep(Duration::from_millis(1));
        }
    }
    say(total)
}

/// Plain HTTP, so that nothing needs installing and every byte on the socket is
/// known. Goes through the proxy named in the environment, if there is one.
/// Prints: address, bytes sent, bytes received, size of the file.
fn http(url: &str) -> io::Result<()> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| io::Error::other("only http:// addresses"))?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let proxy = ["http_proxy", "HTTP_PROXY", "https_proxy", "all_proxy"]
        .iter()
        .find_map(|v| env::var(v).ok().filter(|p| !p.is_empty()));
    // A server on this computer is reached directly.
    let proxy = proxy.filter(|_| !host.starts_with("127.") && !host.starts_with("localhost"));
    let (server, target) = match &proxy {
        Some(p) => {
            let p = p.strip_prefix("http://").unwrap_or(p);
            let p = p.trim_end_matches('/');
            if p.contains('@') || p.contains("://") {
                return Err(io::Error::other("this kind of proxy is not supported"));
            }
            (p.to_owned(), url.to_owned())
        }
        None => (host.to_owned(), format!("/{path}")),
    };
    let server = if server.contains(':') {
        server
    } else {
        format!("{server}:80")
    };

    let mut last = io::Error::other("the name has no address");
    let mut stream = None;
    for address in server.to_socket_addrs()? {
        match TcpStream::connect_timeout(&address, Duration::from_secs(10)) {
            Ok(s) => {
                stream = Some(s);
                break;
            }
            Err(e) => last = e,
        }
    }
    let mut stream = stream.ok_or(last)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    let remote = stream.peer_addr()?.ip().to_canonical();

    let request = format!(
        "GET {target} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: lastgig-measure-test\r\nAccept-Encoding: identity\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(request.as_bytes())?;

    let mut reader = BufReader::new(stream);
    let mut head = 0u64;
    let mut status = String::new();
    let mut length = None;
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            return Err(io::Error::other("the answer stopped early"));
        }
        head += n as u64;
        if status.is_empty() {
            status = line.trim().to_owned();
        } else if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse::<u64>().ok();
            }
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
    }
    if status.split(' ').nth(1) != Some("200") {
        return Err(io::Error::other(format!("the server answered: {status}")));
    }
    let body = io::copy(&mut reader, &mut io::sink())?;
    if length.is_some_and(|l| l != body) || body < 1_000_000 {
        return Err(io::Error::other(format!("only {body} bytes arrived")));
    }
    say(format!("{remote} {} {} {body}", request.len(), head + body))
}
