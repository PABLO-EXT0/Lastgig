//! Lastgig's counting, plan and rules.
//!
//! No system code belongs here, so all of it can be tested anywhere. The caller
//! reads the clock and the time zone and passes them in as [`Now`].
//!
//! - A PC helper feeds [`Core::record`].
//! - The phone feeds [`Core::set_phone_day`], a whole day at a time, so totals
//!   that arrive late simply replace earlier ones.
//! - PC and phone trade days with [`Core::day_usage`] and [`Core::set_day`].
//! - Screens read [`Core::overview`] and [`Core::history`].
//! - Call [`Core::check`] after new data for warnings, then apply
//!   [`Core::paused`].

mod date;
mod net;
mod rules;
mod store;
mod types;

pub use date::{Date, Now};
pub use net::{classify, Network, Place};
pub use types::*;

use rules::State;
use std::collections::VecDeque;
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("database: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("saved settings: {0}")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Invalid(&'static str),
}

pub type Result<T> = std::result::Result<T, Error>;

/// The counting core and its SQLite file.
pub struct Core {
    db: rusqlite::Connection,
    state: State,
    /// The last hour of PC records, for live rates and the big download rule.
    recent: VecDeque<Recent>,
}

struct Recent {
    unix_ms: i64,
    app_id: String,
    place: Place,
    up: u64,
    down: u64,
}
