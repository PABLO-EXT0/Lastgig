use serde::{Deserialize, Serialize};

use crate::{Error, MAX_MESSAGE};

const MAX_ENTRIES: usize = 20_000;
const MAX_APP_BYTES: usize = 256;

/// What one app used on one day, on the device that sends it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    /// Days since 1970-01-01.
    pub day: u32,
    pub app: String,
    /// What to call the app. Only a label.
    #[serde(default)]
    pub name: String,
    /// Bytes that stayed on the home network.
    pub home: u64,
    /// Bytes that came off the quota.
    pub internet: u64,
}

/// The plan as last chosen on the sending device. The later choice wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub size_bytes: u64,
    pub reset_day: u8,
    /// Unix milliseconds.
    pub changed_ms: i64,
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
    /// From the PC only: `(day, bytes)` it moved to or from the phone at home,
    /// which the phone takes off its own totals.
    #[serde(default)]
    pub with_phone: Vec<(u32, u64)>,
    /// Missing from a device with no plan, or an older Lastgig.
    #[serde(default)]
    pub plan: Option<Plan>,
}

impl Snapshot {
    /// The limits on a snapshot, checked in both directions. Whatever passes
    /// fits in one message.
    pub(crate) fn encode(&self) -> Result<Vec<u8>, Error> {
        if self.entries.len() > MAX_ENTRIES
            || self.with_phone.len() > MAX_ENTRIES
            || self
                .entries
                .iter()
                .any(|e| e.app.len() > MAX_APP_BYTES || e.name.len() > MAX_APP_BYTES)
        {
            return Err(Error::TooBig);
        }
        let bytes = serde_json::to_vec(self).map_err(|_| Error::Malformed)?;
        // The entry limits alone allow more than this.
        if bytes.len() > MAX_MESSAGE {
            return Err(Error::TooBig);
        }
        Ok(bytes)
    }

    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, Error> {
        let snapshot: Self = serde_json::from_slice(bytes).map_err(|_| Error::Malformed)?;
        snapshot.encode()?;
        Ok(snapshot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(entries: usize, app: &str) -> Snapshot {
        let entry = Usage {
            day: u32::MAX,
            app: app.into(),
            name: String::new(),
            home: u64::MAX,
            internet: u64::MAX,
        };
        Snapshot {
            measured_until: u64::MAX,
            entries: vec![entry; entries],
            with_phone: Vec::new(),
            plan: None,
        }
    }

    #[test]
    fn what_encodes_fits_in_a_message() {
        // Control characters take six bytes each once encoded.
        for app in ["a".repeat(MAX_APP_BYTES), "\u{1}".repeat(MAX_APP_BYTES)] {
            let one = snapshot(1, &app).encode().unwrap().len();
            let two = snapshot(2, &app).encode().unwrap().len();
            let most = 1 + (MAX_MESSAGE - one) / (two - one);
            assert!(most < MAX_ENTRIES);

            let largest = snapshot(most, &app);
            let bytes = largest.encode().unwrap();
            assert!(bytes.len() <= MAX_MESSAGE);
            assert_eq!(Snapshot::decode(&bytes).unwrap(), largest);

            let over = snapshot(most + 1, &app);
            assert!(matches!(over.encode(), Err(Error::TooBig)));
        }
    }

    #[test]
    fn entry_limits_hold() {
        let long = snapshot(1, &"a".repeat(MAX_APP_BYTES + 1));
        assert!(matches!(long.encode(), Err(Error::TooBig)));
        let many = snapshot(MAX_ENTRIES + 1, "");
        assert!(matches!(many.encode(), Err(Error::TooBig)));
    }
}
