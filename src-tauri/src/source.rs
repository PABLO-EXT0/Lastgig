//! Where this PC's own traffic numbers come from.

use lastgig_core::Record;

/// The PC measuring helper, seen from the app.
pub trait PcSource: Send {
    /// What was moved since the last call. `None` means nothing is measuring,
    /// which is never the same as measuring and finding no traffic.
    fn take(&mut self) -> Option<Vec<Record>>;
}

/// Used until the helper is connected.
pub struct NoHelper;

impl PcSource for NoHelper {
    fn take(&mut self) -> Option<Vec<Record>> {
        None
    }
}
