//! Framing and limits. Every frame is a two-byte length and a Noise message.

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use snow::{Builder, HandshakeState, TransportState};

use crate::Error;

pub(crate) const PAIR: u8 = 1;
pub(crate) const SYNC: u8 = 2;

/// Largest sync message accepted, in bytes.
pub const MAX_MESSAGE: usize = 1 << 20;
/// Largest frame before the other side has proved who it is.
const MAX_HANDSHAKE: usize = 512;
const MAX_FRAME: usize = 65_535;
/// Plaintext per frame, leaving room for the authentication tag.
const CHUNK: usize = 60_000;
/// Time allowed for a whole connection.
pub(crate) const DEADLINE: Duration = Duration::from_secs(20);

/// The Noise setup for a connection kind. The prologue ties the handshake to
/// the protocol version and the kind, so neither can be swapped on the way.
pub(crate) fn builder(kind: u8) -> Result<Builder<'static>, Error> {
    let (params, prologue): (&str, &[u8]) = match kind {
        PAIR => (
            "Noise_XKpsk0_25519_ChaChaPoly_BLAKE2s",
            b"lastgig-link/1/pair",
        ),
        SYNC => ("Noise_IK_25519_ChaChaPoly_BLAKE2s", b"lastgig-link/1/sync"),
        _ => return Err(Error::Malformed),
    };
    Ok(Builder::new(params.parse()?).prologue(prologue)?)
}

/// A TCP stream with one deadline for everything, so a peer that sends a byte
/// now and then cannot hold the connection open.
pub(crate) struct Conn {
    stream: TcpStream,
    until: Instant,
}

impl Conn {
    pub(crate) fn new(stream: TcpStream, limit: Duration) -> Result<Self, Error> {
        // Accepted sockets can inherit non-blocking mode from the listener.
        stream.set_nonblocking(false)?;
        Ok(Self {
            stream,
            until: Instant::now() + limit,
        })
    }

    /// Gives the rest of the connection `limit` from now.
    pub(crate) fn allow(&mut self, limit: Duration) {
        self.until = Instant::now() + limit;
    }

    fn remaining(&self) -> io::Result<Duration> {
        self.until
            .checked_duration_since(Instant::now())
            .filter(|left| !left.is_zero())
            .ok_or_else(|| io::ErrorKind::TimedOut.into())
    }

    fn read_exact(&mut self, mut buf: &mut [u8]) -> io::Result<()> {
        while !buf.is_empty() {
            self.stream.set_read_timeout(Some(self.remaining()?))?;
            match self.stream.read(buf) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(n) => buf = &mut buf[n..],
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// Like `write_all` on the stream, but each partial write gets only the
    /// time still left.
    pub(crate) fn write_all(&mut self, mut bytes: &[u8]) -> Result<(), Error> {
        while !bytes.is_empty() {
            self.stream.set_write_timeout(Some(self.remaining()?))?;
            match self.stream.write(bytes) {
                Ok(0) => return Err(io::Error::from(io::ErrorKind::WriteZero).into()),
                Ok(n) => bytes = &bytes[n..],
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(())
    }

    pub(crate) fn read_byte(&mut self) -> Result<u8, Error> {
        let mut byte = [0];
        self.read_exact(&mut byte)?;
        Ok(byte[0])
    }

    fn read_frame(&mut self, max: usize) -> Result<Vec<u8>, Error> {
        let mut len = [0; 2];
        self.read_exact(&mut len)?;
        let len = usize::from(u16::from_be_bytes(len));
        if len > max {
            return Err(Error::TooBig);
        }
        let mut frame = vec![0; len];
        self.read_exact(&mut frame)?;
        Ok(frame)
    }

    fn write_frame(&mut self, frame: &[u8]) -> Result<(), Error> {
        let len = u16::try_from(frame.len()).map_err(|_| Error::TooBig)?;
        self.write_all(&[&len.to_be_bytes(), frame].concat())
    }

    pub(crate) fn read_handshake(&mut self, noise: &mut HandshakeState) -> Result<Vec<u8>, Error> {
        let frame = self.read_frame(MAX_HANDSHAKE)?;
        let mut payload = vec![0; MAX_HANDSHAKE];
        let n = noise.read_message(&frame, &mut payload)?;
        payload.truncate(n);
        Ok(payload)
    }

    pub(crate) fn write_handshake(
        &mut self,
        noise: &mut HandshakeState,
        payload: &[u8],
    ) -> Result<(), Error> {
        let mut frame = [0; MAX_HANDSHAKE];
        let n = noise.write_message(payload, &mut frame)?;
        self.write_frame(&frame[..n])
    }

    fn read_chunk(&mut self, noise: &mut TransportState) -> Result<Vec<u8>, Error> {
        let frame = self.read_frame(MAX_FRAME)?;
        let mut plain = vec![0; frame.len()];
        let n = noise.read_message(&frame, &mut plain)?;
        plain.truncate(n);
        Ok(plain)
    }

    fn write_chunk(&mut self, noise: &mut TransportState, plain: &[u8]) -> Result<(), Error> {
        let mut frame = vec![0; MAX_FRAME];
        let n = noise.write_message(plain, &mut frame)?;
        self.write_frame(&frame[..n])
    }

    /// A message is its encrypted total length, then that many bytes in chunks.
    pub(crate) fn write_message(
        &mut self,
        noise: &mut TransportState,
        message: &[u8],
    ) -> Result<(), Error> {
        if message.len() > MAX_MESSAGE {
            return Err(Error::TooBig);
        }
        let len = u32::try_from(message.len()).map_err(|_| Error::TooBig)?;
        self.write_chunk(noise, &len.to_be_bytes())?;
        for chunk in message.chunks(CHUNK) {
            self.write_chunk(noise, chunk)?;
        }
        Ok(())
    }

    pub(crate) fn read_message(&mut self, noise: &mut TransportState) -> Result<Vec<u8>, Error> {
        let len = self.read_chunk(noise)?;
        let len = u32::from_be_bytes(len.try_into().map_err(|_| Error::Malformed)?) as usize;
        if len > MAX_MESSAGE {
            return Err(Error::TooBig);
        }
        let mut message = Vec::new();
        while message.len() < len {
            let chunk = self.read_chunk(noise)?;
            if chunk.is_empty() || chunk.len() > len - message.len() {
                return Err(Error::Malformed);
            }
            message.extend_from_slice(&chunk);
        }
        Ok(message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    fn connected() -> (Conn, Conn) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let a = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let b = listener.accept().unwrap().0;
        (
            Conn::new(a, DEADLINE).unwrap(),
            Conn::new(b, DEADLINE).unwrap(),
        )
    }

    fn transports() -> (TransportState, TransportState) {
        let key = builder(SYNC).unwrap().generate_keypair().unwrap();
        let other = builder(SYNC).unwrap().generate_keypair().unwrap();
        let mut a = builder(SYNC)
            .unwrap()
            .local_private_key(&other.private)
            .unwrap()
            .remote_public_key(&key.public)
            .unwrap()
            .build_initiator()
            .unwrap();
        let mut b = builder(SYNC)
            .unwrap()
            .local_private_key(&key.private)
            .unwrap()
            .build_responder()
            .unwrap();
        let (mut m, mut p) = ([0; MAX_HANDSHAKE], [0; MAX_HANDSHAKE]);
        let n = a.write_message(&[], &mut m).unwrap();
        b.read_message(&m[..n], &mut p).unwrap();
        let n = b.write_message(&[], &mut m).unwrap();
        a.read_message(&m[..n], &mut p).unwrap();
        (
            a.into_transport_mode().unwrap(),
            b.into_transport_mode().unwrap(),
        )
    }

    #[test]
    fn large_messages_arrive_whole() {
        let (mut a, mut b) = connected();
        let (mut ta, mut tb) = transports();
        let message: Vec<u8> = (0..MAX_MESSAGE).map(|i| i as u8).collect();
        let sent = message.clone();
        let writer = thread::spawn(move || a.write_message(&mut ta, &sent).unwrap());
        assert_eq!(b.read_message(&mut tb).unwrap(), message);
        writer.join().unwrap();
    }

    #[test]
    fn oversized_messages_are_refused_on_both_ends() {
        let (mut a, mut b) = connected();
        let (mut ta, mut tb) = transports();
        let too_big = vec![0; MAX_MESSAGE + 1];
        assert!(matches!(
            a.write_message(&mut ta, &too_big),
            Err(Error::TooBig)
        ));
        // A peer that announces too much is stopped before anything is stored.
        let len = (MAX_MESSAGE as u32 + 1).to_be_bytes();
        a.write_chunk(&mut ta, &len).unwrap();
        assert!(matches!(b.read_message(&mut tb), Err(Error::TooBig)));
    }

    #[test]
    fn oversized_handshake_frame_is_refused_unread() {
        let (mut a, mut b) = connected();
        a.write_all(&u16::MAX.to_be_bytes()).unwrap();
        assert!(matches!(b.read_frame(MAX_HANDSHAKE), Err(Error::TooBig)));
    }

    #[test]
    fn tampered_data_is_refused() {
        let (mut a, mut b) = connected();
        let (mut ta, mut tb) = transports();
        let mut frame = vec![0; 64];
        let n = ta.write_message(b"totals", &mut frame).unwrap();
        frame[0] ^= 1;
        a.write_frame(&frame[..n]).unwrap();
        assert!(matches!(b.read_chunk(&mut tb), Err(Error::Noise(_))));
    }

    #[test]
    fn a_slow_reader_cannot_stretch_the_deadline() {
        let (a, mut b) = connected();
        let mut a = Conn::new(a.stream, Duration::from_millis(300)).unwrap();
        // Takes a little now and then, so every single write makes progress.
        thread::spawn(move || {
            let mut buf = vec![0; 1 << 18];
            while matches!(b.stream.read(&mut buf), Ok(n) if n > 0) {
                thread::sleep(Duration::from_millis(10));
            }
        });
        let big = vec![0; 1 << 27];
        let start = Instant::now();
        while a.write_all(&big).is_ok() {}
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn a_silent_peer_runs_into_the_deadline() {
        let (a, b) = connected();
        let mut b = Conn::new(b.stream, Duration::from_millis(100)).unwrap();
        assert!(matches!(b.read_byte(), Err(Error::Io(_))));
        drop(a);
    }
}
