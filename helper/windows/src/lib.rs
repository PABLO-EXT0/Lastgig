//! The Windows helper: the service with admin rights that measures and pauses.
//!
//! Measuring reads the kernel's TCP/IP events (ETW). Reading events and sorting
//! addresses is plain code, tested on every system; the parts that call Windows
//! are behind `#[cfg(target_os = "windows")]`.
//!
//! Byte counts are TCP and UDP payload. Packet headers and retransmissions,
//! which a provider may count, are not included.

pub mod addr;
pub mod events;
pub mod filters;
pub mod record;
pub mod verdict;

#[cfg(target_os = "windows")]
pub mod etw;
#[cfg(target_os = "windows")]
pub mod service;
#[cfg(target_os = "windows")]
mod sys;
#[cfg(target_os = "windows")]
mod wfp;

pub use record::Record;
