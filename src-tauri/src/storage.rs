//! The files the app keeps: its key pair and who it is paired with.

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use lastgig_link::{Identity, Pc, Peer};
use serde::{Deserialize, Serialize};

use crate::check::Check;
use crate::engine::Notice;

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    /// PC: the paired phone.
    pub peers: Vec<Peer>,
    /// Phone: the paired PC.
    pub pc: Option<Pc>,
    /// PC: the port the phone was told about.
    pub port: u16,
    /// Unix seconds up to which the other device had measured.
    pub other_measured_until: u64,
    /// Unix seconds of the last sync, 0 for never.
    pub synced_at: u64,
    /// Warnings not dismissed yet.
    pub notices: Vec<Notice>,
    pub next_notice: u64,
    pub check: Option<Check>,
}

pub fn prepare_dir(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Replaces a file in one step, readable by this user only. On Windows and
/// Android the app's data folder is already private to the user.
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temporary = path.with_extension("new");
    let _ = fs::remove_file(&temporary);
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temporary, path)
}

/// This device's key pair, made on first use. A damaged one is an error, since
/// replacing it would silently break the pairing.
pub fn identity(dir: &Path) -> Result<Identity, String> {
    let path = dir.join("identity.key");
    match fs::read(&path) {
        Ok(bytes) => Identity::from_bytes(&bytes).map_err(|e| e.to_string()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let identity = Identity::generate().map_err(|e| e.to_string())?;
            write_private(&path, &identity.private_bytes()).map_err(|e| e.to_string())?;
            Ok(identity)
        }
        Err(e) => Err(e.to_string()),
    }
}

pub fn load(dir: &Path) -> Result<Saved, String> {
    match fs::read(dir.join("link.json")) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Saved::default()),
        Err(e) => Err(e.to_string()),
    }
}

pub fn save(dir: &Path, saved: &Saved) -> Result<(), String> {
    let bytes = serde_json::to_vec(saved).map_err(|e| e.to_string())?;
    write_private(&dir.join("link.json"), &bytes).map_err(|e| e.to_string())
}
