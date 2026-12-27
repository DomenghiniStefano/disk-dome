//! `diskdome-scanner`: the small elevated component of scan mode 1 (`docs/architecture.md` › Administrator rights).
//! The interface starts it with a UAC prompt; it takes exactly a drive letter and the name of the interface's control
//! block, reads that volume's `$MFT` read-only and hands the finished tree back through shared memory. It accepts no
//! path and never writes, deletes or moves a file (rule 4). The protocol lives in `diskdome_platform::elevated`.

// No console window: it is started hidden and prints nothing.
#![windows_subsystem = "windows"]

use std::process::ExitCode;

use diskdome_platform::elevated::control::{EXIT_BAD_ARGUMENTS, Status};
use diskdome_platform::elevated::serve;
use diskdome_scan_ntfs::{Options, ScanError, Volume, scan_with_progress};

fn main() -> ExitCode {
    let Ok(args) = std::env::args_os()
        .skip(1)
        .map(std::ffi::OsString::into_string)
        .collect::<Result<Vec<String>, _>>()
    else {
        return ExitCode::from(EXIT_BAD_ARGUMENTS);
    };
    ExitCode::from(serve(&args, |letter, progress| {
        let volume = Volume::open(letter).map_err(|e| status_of(&e))?;
        scan_with_progress(&volume, &Options::default(), progress)
            .map(|(tree, _)| tree)
            .map_err(|e| status_of(&e))
    }))
}

/// What the interface reads for a scan error: a code, never the OS message.
fn status_of(error: &ScanError) -> Status {
    match error {
        ScanError::NotAdmin => Status::NotAdmin,
        ScanError::NotNtfs => Status::NotNtfs,
        ScanError::Stopped => Status::Stopped,
        ScanError::Io { .. }
        | ScanError::BadMft(_)
        | ScanError::OutOfMemory
        | ScanError::Unsupported => Status::Failed,
    }
}
