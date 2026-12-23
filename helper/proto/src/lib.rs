//! What the app and the privileged helper say to each other, and the client the
//! app uses.
//!
//! The helper listens on a Unix socket (Linux) or a named pipe (Windows). Both
//! sides send one JSON object per line. The helper can only do two things for
//! the app: report traffic, and keep a list of programs without internet.

use std::{io, net::IpAddr};

use serde::{Deserialize, Serialize};

pub mod client;
mod home;
mod line;
#[cfg(target_os = "windows")]
pub mod pipe;
pub mod server;
mod system;

pub use client::{Client, Event};
pub use home::home_ranges;
pub use line::Lines;
pub use system::is_system;

pub const VERSION: u32 = 1;

/// Where the Linux helper listens. The directory belongs to root, so nobody
/// else can put a socket there.
pub const SOCKET_PATH: &str = "/run/lastgig/helper.sock";

/// Where the Windows helper listens.
pub const PIPE_NAME: &str = r"\\.\pipe\lastgig-helper";

/// Longest line the helper reads from the app.
pub const MAX_REQUEST: usize = 1 << 20;
/// Longest line the app reads from the helper.
pub const MAX_MESSAGE: usize = 8 << 20;
/// Most programs that can be paused at once.
pub const MAX_PAUSED: usize = 4096;

/// Bytes one app exchanged with one address since the previous record. The
/// fields are those of `lastgig_core::Record`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub unix_ms: i64,
    /// The program's path. Something else (a bare name, `pid:N`) when the
    /// program was gone before its path could be read; that cannot be paused.
    pub app_id: String,
    pub app_name: String,
    pub remote: IpAddr,
    pub bytes_up: u64,
    pub bytes_down: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request {
    /// The whole list of programs that should be without internet, by
    /// `app_id`. It replaces the previous list; an empty one lifts every pause.
    SetPaused { apps: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotPaused {
    pub app_id: String,
    pub reason: String,
}

/// Sent once a second and after every change.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    /// False means the meter must say that measuring has stopped.
    pub measuring: bool,
    pub measure_error: Option<String>,
    /// Why nothing can be paused on this computer, if nothing can.
    pub pause_error: Option<String>,
    /// Programs that are without internet right now.
    pub paused: Vec<String>,
    /// Programs that were asked for and still have internet.
    pub not_paused: Vec<NotPaused>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Message {
    /// First message on every connection.
    Hello {
        version: u32,
    },
    Records {
        records: Vec<Record>,
    },
    Status(Status),
}

/// `message` as one line.
pub fn encode<T: Serialize>(message: &T) -> io::Result<Vec<u8>> {
    let mut line = serde_json::to_vec(message).map_err(io::Error::other)?;
    line.push(b'\n');
    Ok(line)
}
