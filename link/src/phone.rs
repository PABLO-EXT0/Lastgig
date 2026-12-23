//! The phone's side.

use std::fmt::{self, Write as _};
use std::io;
use std::net::{SocketAddr, TcpStream};
use std::str::FromStr;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::host::MAX_ADDRS;
use crate::wire::{self, Conn};
use crate::{is_home_addr, Error, Identity, PublicKey, Snapshot};

const SCHEME: &str = "lastgig-pair:1:";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// What the QR code holds. The text form carries a secret: don't log it.
#[derive(Clone, PartialEq, Eq)]
pub struct PairingCode {
    key: PublicKey,
    secret: [u8; 32],
    addrs: Vec<SocketAddr>,
}

impl PairingCode {
    pub(crate) fn new(key: PublicKey, secret: [u8; 32], addrs: Vec<SocketAddr>) -> Self {
        Self { key, secret, addrs }
    }
}

impl fmt::Debug for PairingCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PairingCode(..)")
    }
}

/// `lastgig-pair:1:<PC key>:<secret>:<address>,<address>`, keys in hex.
impl fmt::Display for PairingCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(SCHEME)?;
        for bytes in [&self.key, &self.secret] {
            for b in bytes {
                write!(f, "{b:02x}")?;
            }
            f.write_char(':')?;
        }
        for (i, addr) in self.addrs.iter().enumerate() {
            if i > 0 {
                f.write_char(',')?;
            }
            write!(f, "{addr}")?;
        }
        Ok(())
    }
}

impl FromStr for PairingCode {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self, Error> {
        if text.len() > 1024 {
            return Err(Error::TooBig);
        }
        let rest = text.strip_prefix(SCHEME).ok_or(Error::Malformed)?;
        let mut parts = rest.splitn(3, ':');
        let mut next = || parts.next().ok_or(Error::Malformed);
        let key = unhex(next()?)?;
        let secret = unhex(next()?)?;
        let addrs = next()?
            .split(',')
            .map(|a| a.parse().map_err(|_| Error::Malformed))
            .collect::<Result<Vec<SocketAddr>, _>>()?;
        if addrs.len() > MAX_ADDRS {
            return Err(Error::Malformed);
        }
        Ok(Self { key, secret, addrs })
    }
}

fn unhex(text: &str) -> Result<[u8; 32], Error> {
    if text.len() != 64 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::Malformed);
    }
    let mut out = [0; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).map_err(|_| Error::Malformed)?;
    }
    Ok(out)
}

/// The paired PC, as the phone remembers it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pc {
    pub key: PublicKey,
    pub addrs: Vec<SocketAddr>,
}

/// Pairs with the PC that showed `code`. `name` is what the PC will list this
/// phone as.
pub fn pair(identity: &Identity, code: &PairingCode, name: &str) -> Result<Pc, Error> {
    let name: String = name.chars().take(64).collect();
    try_each(&code.addrs, wire::PAIR, |mut conn| {
        let mut noise = wire::builder(wire::PAIR)?
            .local_private_key(identity.private_key())?
            .remote_public_key(&code.key)?
            .psk(0, &code.secret)?
            .build_initiator()?;
        conn.write_handshake(&mut noise, &[])?;
        conn.read_handshake(&mut noise)?;
        conn.write_handshake(&mut noise, name.as_bytes())?;
        let mut noise = noise.into_transport_mode()?;
        if conn.read_message(&mut noise)? != b"paired" {
            return Err(Error::Malformed);
        }
        Ok(())
    })?;
    Ok(Pc {
        key: code.key,
        addrs: code.addrs.clone(),
    })
}

/// Sends this phone's totals to the paired PC and returns the PC's.
pub fn sync(identity: &Identity, pc: &Pc, ours: &Snapshot) -> Result<Snapshot, Error> {
    let ours = ours.encode()?;
    try_each(&pc.addrs, wire::SYNC, |mut conn| {
        let mut noise = wire::builder(wire::SYNC)?
            .local_private_key(identity.private_key())?
            .remote_public_key(&pc.key)?
            .build_initiator()?;
        conn.write_handshake(&mut noise, &[])?;
        conn.read_handshake(&mut noise)?;
        let mut noise = noise.into_transport_mode()?;
        conn.write_message(&mut noise, &ours)?;
        Snapshot::decode(&conn.read_message(&mut noise)?)
    })
}

/// Runs `talk` against the first address where it works. Addresses outside the
/// home network are never dialled.
fn try_each<T>(
    addrs: &[SocketAddr],
    kind: u8,
    talk: impl Fn(Conn) -> Result<T, Error>,
) -> Result<T, Error> {
    let mut last = Error::NotHome;
    for addr in addrs.iter().filter(|a| is_home_addr(a.ip())) {
        let attempt = || {
            let stream = TcpStream::connect_timeout(addr, CONNECT_TIMEOUT)?;
            let mut conn = Conn::new(stream, wire::DEADLINE)?;
            conn.write_all(&[kind])?;
            talk(conn).map_err(closed_means_refused)
        };
        match attempt() {
            Ok(done) => return Ok(done),
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn closed_means_refused(error: Error) -> Error {
    use io::ErrorKind::{BrokenPipe, ConnectionAborted, ConnectionReset, UnexpectedEof};
    match error {
        Error::Io(e)
            if matches!(
                e.kind(),
                BrokenPipe | ConnectionAborted | ConnectionReset | UnexpectedEof
            ) =>
        {
            Error::Refused
        }
        other => other,
    }
}
