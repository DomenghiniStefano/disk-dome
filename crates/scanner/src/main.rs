//! `diskdome-scanner`: the small elevated component of scan mode 1 (`docs/architecture.md` › Administrator rights).
//! The interface starts it with a UAC prompt; it takes exactly a drive letter and the name of the interface's control
//! block, reads that volume's `$MFT` read-only and hands the finished tree back through shared memory. It accepts no
//! path and never writes, deletes or moves a file (rule 4). The protocol lives in `diskdome_platform::elevated`.

// No console window: it is started hidden and prints nothing.
#![windows_subsystem = "windows"]

use std::process::ExitCode;

use diskdome_platform::elevated::control::{EXIT_BAD_ARGUMENTS, ScanEnd, Status};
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
        let volume = Volume::open(letter).map_err(|e| end_of(&e))?;
        scan_with_progress(&volume, &Options::default(), progress)
            .map(|(tree, _)| tree)
            .map_err(|e| end_of(&e))
    }))
}

/// What the interface reads for a scan error: codes, never the OS message. The scanner has no window and no log, so
/// the failed OS call's error code goes to the interface, which logs it.
fn end_of(error: &ScanError) -> ScanEnd {
    let (status, os_error) = match error {
        ScanError::NotAdmin => (Status::NotAdmin, 0),
        ScanError::NotNtfs => (Status::NotNtfs, 0),
        ScanError::Stopped => (Status::Stopped, 0),
        ScanError::Io { code, .. } => (Status::Failed, *code),
        ScanError::BadMft(_) => (Status::BadMft, 0),
        ScanError::OutOfMemory => (Status::OutOfMemory, 0),
        ScanError::Unsupported => (Status::Unsupported, 0),
    };
    ScanEnd { status, os_error }
}

#[cfg(test)]
mod tests {
    use diskdome_platform::elevated::control::{ScanEnd, Status};
    use diskdome_scan_ntfs::ScanError;

    use super::end_of;

    /// `ERROR_ACCESS_DENIED`, as a failed `DeviceIoControl` would report it.
    const ACCESS_DENIED: i32 = 5;

    /// The failed OS call's code reaches the interface; before, every failure read as one bare `Failed`.
    #[test]
    fn a_failed_os_call_keeps_its_error_code() {
        let io = ScanError::Io {
            op: "DeviceIoControl",
            code: ACCESS_DENIED,
        };
        assert_eq!(
            end_of(&io),
            ScanEnd {
                status: Status::Failed,
                os_error: ACCESS_DENIED
            }
        );
    }

    #[test]
    fn each_scan_error_has_its_own_status() {
        let cases = [
            (ScanError::NotAdmin, Status::NotAdmin),
            (ScanError::NotNtfs, Status::NotNtfs),
            (ScanError::Stopped, Status::Stopped),
            (ScanError::BadMft("no $DATA"), Status::BadMft),
            (ScanError::OutOfMemory, Status::OutOfMemory),
            (ScanError::Unsupported, Status::Unsupported),
        ];
        for (error, status) in cases {
            assert_eq!(
                end_of(&error),
                ScanEnd {
                    status,
                    os_error: 0
                },
                "{error}"
            );
        }
    }
}
