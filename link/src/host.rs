//! The PC's side.

use std::net::{IpAddr, SocketAddr, TcpStream};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use crate::wire::{self, Conn};
use crate::{is_home_addr, Error, Identity, PairingCode, Peer, PublicKey, Snapshot};

const MAX_PEERS: usize = 16;
/// Time a connection has to prove who it is. A paired phone on the home network
/// needs a fraction of it.
pub const HANDSHAKE: Duration = Duration::from_secs(5);
const MAX_NAME_CHARS: usize = 64;
/// Most addresses a pairing code carries.
pub(crate) const MAX_ADDRS: usize = 8;

/// What a connection did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A new phone was paired. Save [`Host::peers`] and show its name.
    Paired(Peer),
    /// A paired phone sent its totals and got ours.
    Synced { peer: Peer, theirs: Snapshot },
}

#[derive(Clone)]
struct Offer {
    secret: [u8; 32],
    // Both clocks: the monotonic one stops while the computer sleeps, and the
    // wall clock can be set back.
    until: Instant,
    until_wall: SystemTime,
}

impl Offer {
    fn expired(&self) -> bool {
        Instant::now() >= self.until || SystemTime::now() >= self.until_wall
    }
}

#[derive(Default)]
struct State {
    offer: Option<Offer>,
    peers: Vec<Peer>,
}

/// The PC's end of the link. Safe to share between threads.
pub struct Host {
    identity: Identity,
    state: Mutex<State>,
}

impl Host {
    pub fn new(identity: Identity, peers: Vec<Peer>) -> Self {
        Self {
            identity,
            state: Mutex::new(State { offer: None, peers }),
        }
    }

    pub fn peers(&self) -> Vec<Peer> {
        self.state().peers.clone()
    }

    /// Unpairs a device. Returns whether it was paired.
    pub fn forget(&self, key: &PublicKey) -> bool {
        let mut state = self.state();
        let before = state.peers.len();
        state.peers.retain(|p| p.key != *key);
        before != state.peers.len()
    }

    /// Makes a one-time pairing code, replacing any earlier one. `addrs` are
    /// where the phone can reach this computer on the home network.
    pub fn offer_pairing(
        &self,
        addrs: Vec<SocketAddr>,
        valid_for: Duration,
    ) -> Result<PairingCode, Error> {
        if addrs.is_empty() || addrs.len() > MAX_ADDRS {
            return Err(Error::Malformed);
        }
        if !addrs.iter().all(|a| is_home_addr(a.ip())) {
            return Err(Error::NotHome);
        }
        let mut secret = [0; 32];
        getrandom::fill(&mut secret).map_err(|_| Error::Random)?;
        let now = Instant::now();
        let wall = SystemTime::now();
        self.state().offer = Some(Offer {
            secret,
            until: now.checked_add(valid_for).ok_or(Error::Malformed)?,
            until_wall: wall.checked_add(valid_for).ok_or(Error::Malformed)?,
        });
        Ok(PairingCode::new(self.identity.public_key(), secret, addrs))
    }

    /// Whether a pairing code is waiting to be used.
    pub fn offering(&self) -> bool {
        self.live_offer().is_ok()
    }

    /// Withdraws the pairing code, for when the QR code is closed.
    pub fn cancel_pairing(&self) {
        self.state().offer = None;
    }

    /// Serves one accepted connection, pairing or syncing as it asks. A source
    /// outside the home network is dropped before a byte is read.
    ///
    /// `ours` is called only for a paired phone that has proved it is one, so
    /// nothing is read for a stranger. The connection gets [`HANDSHAKE`] to get
    /// that far.
    pub fn handle(
        &self,
        stream: TcpStream,
        ours: impl FnOnce() -> Result<Snapshot, Error>,
    ) -> Result<Event, Error> {
        let from = stream.peer_addr()?.ip();
        self.handle_from(stream, from, ours)
    }

    fn handle_from(
        &self,
        stream: TcpStream,
        from: IpAddr,
        ours: impl FnOnce() -> Result<Snapshot, Error>,
    ) -> Result<Event, Error> {
        if !is_home_addr(from) {
            return Err(Error::NotHome);
        }
        let mut conn = Conn::new(stream, HANDSHAKE)?;
        match conn.read_byte()? {
            wire::PAIR => self.pair(conn),
            wire::SYNC => self.sync(conn, ours),
            _ => Err(Error::Malformed),
        }
    }

    fn pair(&self, mut conn: Conn) -> Result<Event, Error> {
        let offer = self.live_offer()?;
        let mut noise = wire::builder(wire::PAIR)?
            .local_private_key(self.identity.private_key())?
            .psk(0, &offer.secret)?
            .build_responder()?;
        // Fails here for anyone who has not seen the code.
        conn.read_handshake(&mut noise)?;
        conn.write_handshake(&mut noise, &[])?;
        let name = conn.read_handshake(&mut noise)?;
        let key: PublicKey = noise
            .get_remote_static()
            .and_then(|k| k.try_into().ok())
            .ok_or(Error::Malformed)?;
        let peer = Peer {
            name: String::from_utf8_lossy(&name)
                .chars()
                .filter(|c| !c.is_control())
                .take(MAX_NAME_CHARS)
                .collect(),
            key,
        };
        let mut noise = noise.into_transport_mode()?;

        {
            // Checked and used up under one lock, so a code pairs one phone.
            let mut state = self.state();
            if !matches!(&state.offer, Some(o) if o.secret == offer.secret && !o.expired()) {
                return Err(Error::NoPairingCode);
            }
            state.offer = None;
            state.peers.retain(|p| p.key != key);
            if state.peers.len() >= MAX_PEERS {
                return Err(Error::TooManyPeers);
            }
            state.peers.push(peer.clone());
        }
        // The phone counts itself paired only once this arrives. If it is
        // lost, pairing again replaces the entry.
        let _ = conn.write_message(&mut noise, b"paired");
        Ok(Event::Paired(peer))
    }

    fn sync(
        &self,
        mut conn: Conn,
        ours: impl FnOnce() -> Result<Snapshot, Error>,
    ) -> Result<Event, Error> {
        let mut noise = wire::builder(wire::SYNC)?
            .local_private_key(self.identity.private_key())?
            .build_responder()?;
        conn.read_handshake(&mut noise)?;
        let key = noise.get_remote_static().ok_or(Error::Malformed)?;
        // Strangers get no reply at all.
        let peer = self.find(key).ok_or(Error::UnknownPeer)?;
        conn.write_handshake(&mut noise, &[])?;
        let mut noise = noise.into_transport_mode()?;
        // The first message can be a replay of an old one; this cannot, so
        // nothing of ours is sent before it.
        let first = conn.read_message(&mut noise)?;
        conn.allow(wire::DEADLINE);
        let theirs = Snapshot::decode(&first)?;
        // It may have been unpaired while sending.
        self.find(&peer.key).ok_or(Error::UnknownPeer)?;
        conn.write_message(&mut noise, &ours()?.encode()?)?;
        Ok(Event::Synced { peer, theirs })
    }

    fn live_offer(&self) -> Result<Offer, Error> {
        let mut state = self.state();
        if state.offer.as_ref().is_some_and(Offer::expired) {
            state.offer = None;
        }
        state.offer.clone().ok_or(Error::NoPairingCode)
    }

    fn find(&self, key: &[u8]) -> Option<Peer> {
        self.state().peers.iter().find(|p| p.key == key).cloned()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        // Every change to the state is complete in itself.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;

    #[test]
    fn a_source_outside_the_home_network_is_dropped_unread() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        client.write_all(&[wire::SYNC]).unwrap();
        let (stream, _) = listener.accept().unwrap();
        let host = Host::new(Identity::generate().unwrap(), Vec::new());
        let result = host.handle_from(stream, "8.8.8.8".parse().unwrap(), || {
            panic!("read for a stranger")
        });
        assert!(matches!(result, Err(Error::NotHome)));
    }

    #[test]
    fn a_code_only_carries_home_addresses() {
        let host = Host::new(Identity::generate().unwrap(), Vec::new());
        let public = vec!["8.8.8.8:4000".parse().unwrap()];
        assert!(matches!(
            host.offer_pairing(public, Duration::from_secs(60)),
            Err(Error::NotHome)
        ));
    }
}
