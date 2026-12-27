//! The elevated `$MFT` scan of mode 1 (`docs/architecture.md` › Administrator rights): the interface starts the
//! small scanner `diskdome-scanner` with a UAC prompt ([`scan_volume`]) and gets the finished tree back through
//! shared memory; the scanner's side is [`serve`].

mod client;
pub mod control;
pub mod handover;
mod launch;
mod mapping;
mod serve;

pub use client::{ElevatedError, Owner, scan_volume};
pub use serve::serve;
