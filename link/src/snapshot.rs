use serde::{Deserialize, Serialize};

use crate::Error;

const MAX_ENTRIES: usize = 20_000;
const MAX_APP_BYTES: usize = 256;

/// What one app used on one day, on the device that sends it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    /// Days since 1970-01-01.
    pub day: u32,
    pub app: String,
    /// Bytes that stayed on the home network.
    pub home: u64,
    /// Bytes that came off the quota.
    pub internet: u64,
}

/// A device's own totals. Each one replaces the last from that device, so
/// syncing twice never counts twice. Which device it is comes from the key
/// that sent it, never from the contents.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    /// Unix seconds up to which the sender was measuring. An old value means
    /// the totals are old and must not be shown as live.
    pub measured_until: u64,
    pub entries: Vec<Usage>,
}

impl Snapshot {
    pub(crate) fn encode(&self) -> Result<Vec<u8>, Error> {
        self.check()?;
        serde_json::to_vec(self).map_err(|_| Error::Malformed)
    }

    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, Error> {
        let snapshot: Self = serde_json::from_slice(bytes).map_err(|_| Error::Malformed)?;
        snapshot.check()?;
        Ok(snapshot)
    }

    fn check(&self) -> Result<(), Error> {
        if self.entries.len() > MAX_ENTRIES
            || self.entries.iter().any(|e| e.app.len() > MAX_APP_BYTES)
        {
            return Err(Error::TooBig);
        }
        Ok(())
    }
}
