use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{wire, Error};

/// A device's public key, which is how it is recognised.
pub type PublicKey = [u8; 32];

/// This device's long-term key pair.
#[derive(Clone)]
pub struct Identity {
    private: [u8; 32],
    public: PublicKey,
}

impl Identity {
    /// Makes a new key pair. Do this once and keep [`Self::private_bytes`].
    pub fn generate() -> Result<Self, Error> {
        let pair = wire::builder(wire::SYNC)?.generate_keypair()?;
        Ok(Self {
            private: pair.private.try_into().map_err(|_| Error::Malformed)?,
            public: pair.public.try_into().map_err(|_| Error::Malformed)?,
        })
    }

    /// Restores a stored identity: the 32 private bytes followed by the 32
    /// public bytes, as returned by [`Self::private_bytes`].
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() != 64 {
            return Err(Error::Malformed);
        }
        let mut id = Self {
            private: [0; 32],
            public: [0; 32],
        };
        id.private.copy_from_slice(&bytes[..32]);
        id.public.copy_from_slice(&bytes[32..]);
        Ok(id)
    }

    /// Secret. Store it where only this user can read it.
    pub fn private_bytes(&self) -> [u8; 64] {
        let mut out = [0; 64];
        out[..32].copy_from_slice(&self.private);
        out[32..].copy_from_slice(&self.public);
        out
    }

    pub fn public_key(&self) -> PublicKey {
        self.public
    }

    pub(crate) fn private_key(&self) -> &[u8; 32] {
        &self.private
    }
}

impl fmt::Debug for Identity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Identity(..)")
    }
}

/// A paired device, as the PC remembers it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Peer {
    /// Chosen by that device, so only a label.
    pub name: String,
    pub key: PublicKey,
}
