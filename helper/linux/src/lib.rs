//! The Linux helper: the service with admin rights that measures and pauses.
//!
//! Code that only builds on Linux goes behind `#[cfg(target_os = "linux")]`,
//! because the workspace is also tested on Windows.
