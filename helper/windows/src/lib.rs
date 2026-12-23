//! The Windows helper: the service with admin rights that measures and pauses.
//!
//! Code that only builds on Windows goes behind `#[cfg(target_os = "windows")]`,
//! because the workspace is also tested on Linux.
