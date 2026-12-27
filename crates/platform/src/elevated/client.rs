//! The interface's side of the elevated scan (`docs/architecture.md` › Administrator rights): set up the control
//! block, start the scanner with a UAC prompt, mirror its counters and pass a stop request on while it runs, then take
//! its tree and read it back, checking every byte.

use std::time::Duration;

use diskdome_core::{ScanProgress, Tree};

use super::control::{self, Control, EXIT_CALLER_REJECTED, EXIT_OK, Seen, Status};
use super::handover;
use super::launch::{Scanner, random_name_bits};
use super::mapping::{Access, MapError, Mapping};

/// How often the interface mirrors the counters and passes a stop request on while the scanner runs.
const POLL: Duration = Duration::from_millis(50);

/// Why an elevated scan gave no tree. Codes only: the interface words them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElevatedError {
    /// The user said no to the UAC prompt.
    Declined,
    /// `diskdome-scanner` is not next to the app.
    ScannerMissing,
    /// The scanner could not be started, or the shared memory could not be set up.
    LaunchFailed,
    /// The scanner ended without a tree: a read error, a crash, a control block it could not use.
    ScannerFailed,
    /// The scanner runs as another user (another administrator's account typed in the UAC prompt) and refused the
    /// control block.
    CallerRejected,
    /// The drive is not NTFS: its `$MFT` cannot be read.
    NotNtfs,
    /// `ScanProgress::request_stop` ended the scan.
    Stopped,
    /// The tree handed over is malformed.
    BadHandOver,
    /// Not a drive letter `A`–`Z`.
    BadDrive,
    /// No elevated scan on this platform.
    Unsupported,
}

/// Scans drive `letter`'s `$MFT` in the elevated scanner and returns its finished tree, mirroring the scanner's
/// counters into `progress` and passing on its stop request. Blocking (a UAC prompt, then the scan): call it on a
/// worker thread.
pub fn scan_volume(letter: char, progress: &ScanProgress) -> Result<Tree, ElevatedError> {
    let letter = letter.to_ascii_uppercase();
    if !letter.is_ascii_uppercase() {
        return Err(ElevatedError::BadDrive);
    }
    let name = control::handover_name(random_name_bits()?);
    let control_mapping = Mapping::create(&name, size_of::<Control>()).map_err(setup_error)?;
    let block = control_mapping
        .control()
        .ok_or(ElevatedError::LaunchFailed)?;
    block.start();
    let scanner = Scanner::start(&control::scanner_parameters(letter, &name))?;
    let mut seen = Seen::default();
    let mut tree_mapping = None;
    loop {
        let exited = scanner.wait(POLL);
        block.mirror(progress, &mut seen);
        if progress.stop_requested() {
            block.request_stop();
        }
        // Taken before the scanner exits: the tree's mapping lives as long as one of the two holds it.
        if tree_mapping.is_none() && block.status() == Some(Status::Done) {
            tree_mapping = Some(Mapping::open_owned(
                &control::tree_name(&name),
                Access::Read,
            ));
            block.mark_taken();
        }
        if exited {
            break;
        }
    }
    match scanner.exit_code().and_then(|code| u8::try_from(code).ok()) {
        Some(EXIT_OK) => {}
        Some(EXIT_CALLER_REJECTED) => return Err(ElevatedError::CallerRejected),
        Some(_) | None => return Err(ElevatedError::ScannerFailed),
    }
    match block.status() {
        Some(Status::Done) => {
            let mapping = tree_mapping
                .ok_or(ElevatedError::ScannerFailed)?
                .map_err(|_| ElevatedError::BadHandOver)?;
            handover::read_tree(mapping.bytes()).map_err(|_| ElevatedError::BadHandOver)
        }
        Some(Status::Stopped) => Err(ElevatedError::Stopped),
        Some(Status::NotNtfs) => Err(ElevatedError::NotNtfs),
        Some(Status::Running | Status::NotAdmin | Status::Failed) | None => {
            Err(ElevatedError::ScannerFailed)
        }
    }
}

fn setup_error(error: MapError) -> ElevatedError {
    match error {
        MapError::Unsupported => ElevatedError::Unsupported,
        MapError::NotFound | MapError::Exists | MapError::NotOwner | MapError::Os => {
            ElevatedError::LaunchFailed
        }
    }
}

#[cfg(test)]
mod tests {
    use diskdome_core::ScanProgress;

    use super::{ElevatedError, scan_volume};

    #[test]
    fn only_a_drive_letter_starts_a_scan() {
        // Refused before any shared memory or prompt: never a UAC prompt in a test.
        for letter in ['1', ':', '\\', 'é'] {
            assert_eq!(
                scan_volume(letter, &ScanProgress::default()).err(),
                Some(ElevatedError::BadDrive),
                "{letter:?}"
            );
        }
    }
}
