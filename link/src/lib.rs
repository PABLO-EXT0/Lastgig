//! Pairing and sync between PC and phone, over the home network only.
//!
//! The PC is the [`Host`]: it shows a [`PairingCode`] as a QR code and answers
//! connections. The phone calls [`pair`] once and [`sync`] afterwards.
//! There is no server and no account.
//!
//! All cryptography is the Noise protocol as implemented by `snow`:
//!
//! - Pairing is `XKpsk0`. The phone learns the PC's key from the QR code, and
//!   the code's one-time secret is needed for the very first message.
//! - Sync is `IK`. Both sides already hold each other's key.
//!
//! What the app has to do:
//!
//! - Store [`Identity::private_bytes`] and [`Host::peers`] (or the phone's
//!   [`Pc`]) where other users can't read them.
//! - Listen for TCP, call [`Host::handle`] per connection, and cap how many
//!   run at once.
//! - Show the name of a newly paired phone and offer to remove it: whoever
//!   photographs the QR code first can use it.

mod home;
mod host;
mod identity;
mod phone;
mod snapshot;
mod wire;

pub use home::is_home_addr;
pub use host::{Event, Host, HANDSHAKE};
pub use identity::{Identity, Peer, PublicKey};
pub use phone::{pair, sync, PairingCode, Pc};
pub use snapshot::{Plan, Snapshot, Usage};
pub use wire::MAX_MESSAGE;

/// Why a pairing or sync did not happen.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("network error: {0}")]
    Io(#[from] std::io::Error),
    #[error("encryption or authentication failed: {0}")]
    Noise(#[from] snow::Error),
    #[error("the address is not on the home network")]
    NotHome,
    #[error("the other device refused the connection")]
    Refused,
    #[error("this device is not paired")]
    UnknownPeer,
    #[error("there is no valid pairing code; it was used or has expired")]
    NoPairingCode,
    #[error("too many paired devices")]
    TooManyPeers,
    #[error("a message is larger than allowed")]
    TooBig,
    #[error("a message could not be understood")]
    Malformed,
    #[error("no random numbers available")]
    Random,
}
