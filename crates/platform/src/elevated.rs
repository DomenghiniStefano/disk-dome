//! The elevated `$MFT` scan of mode 1 (`docs/architecture.md` › Administrator rights): the interface starts the
//! small scanner `diskdome-scanner` with a UAC prompt and gets the finished tree back through shared memory.

pub mod control;
pub mod handover;
mod mapping;
mod serve;

pub use serve::serve;
