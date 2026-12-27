//! The elevated `$MFT` scan of mode 1 (`docs/architecture.md` › Administrator rights): the interface starts the
//! small scanner `diskdome-scanner` with a UAC prompt ([`scan_volume`]) and gets the finished tree back through
//! shared memory; the scanner's side is [`serve`]. Offered only when the app runs from a protected folder
//! ([`runs_from_protected_folder`]).

mod client;
pub mod control;
pub mod handover;
mod launch;
pub(crate) mod mapping;
mod protected;
mod serve;

pub use client::{ElevatedError, Owner, scan_volume};
pub use protected::runs_from_protected_folder;
pub use serve::serve;
