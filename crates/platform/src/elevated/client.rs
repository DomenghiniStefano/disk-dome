//! The interface's side of the elevated scan (`docs/architecture.md` › Administrator rights): set up the control
//! block, start the scanner with a UAC prompt, mirror its counters and pass a stop request on while it runs, then take
//! its tree and read it back, checking every byte.

use std::time::{Duration, Instant};

use diskdome_core::{ScanProgress, Tree};
use raw_window_handle::RawWindowHandle;

use super::control::{self, Control, EXIT_CALLER_REJECTED, EXIT_OK, Seen, Status};
use super::handover;
use super::launch::{Scanner, random_name_bits};
use super::mapping::{Access, Label, MapError, Mapping};

/// How often the interface mirrors the counters and passes a stop request on while the scanner runs.
const POLL: Duration = Duration::from_millis(50);
/// How long a scanner asked to stop may take to end on its own before it is ended: a chunk read on a slow drive takes
/// well under this, a read stuck on a failing or sleeping drive never ends.
const STOP_GRACE: Duration = Duration::from_secs(5);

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
    /// The tree handed over is malformed, or its mapping was not made by an elevated process.
    BadHandOver,
    /// Not a drive letter `A`–`Z`.
    BadDrive,
    /// No elevated scan on this platform.
    Unsupported,
}

/// The window the UAC prompt belongs to: Windows shows the prompt in front of it. A plain number, so a worker thread
/// can hold it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Owner(pub(crate) isize);

impl Owner {
    /// The owner from the app window's handle; `None` for a window that is not Windows' (another platform, off screen).
    pub fn of(handle: RawWindowHandle) -> Option<Self> {
        let RawWindowHandle::Win32(win32) = handle else {
            return None;
        };
        Some(Self(win32.hwnd.get()))
    }
}

/// Scans drive `letter`'s `$MFT` in the elevated scanner and returns its finished tree, mirroring the scanner's
/// counters into `progress` and passing on its stop request; the UAC prompt belongs to `owner`'s window. Blocking (a
/// UAC prompt, then the scan): call it on a worker thread.
pub fn scan_volume(
    letter: char,
    owner: Option<Owner>,
    progress: &ScanProgress,
) -> Result<Tree, ElevatedError> {
    let letter = letter.to_ascii_uppercase();
    if !letter.is_ascii_uppercase() {
        return Err(ElevatedError::BadDrive);
    }
    let name = control::handover_name(random_name_bits()?);
    let control_mapping =
        Mapping::create(&name, size_of::<Control>(), Label::Unlabelled).map_err(setup_error)?;
    let block = control_mapping
        .control()
        .ok_or(ElevatedError::LaunchFailed)?;
    block.start();
    let scanner = Scanner::start(
        &control::scanner_parameters(letter, &name),
        owner.map(|owner| owner.0),
    )?;
    let mut seen = Seen::default();
    let mut tree_mapping = None;
    let mut grace = StopGrace::default();
    loop {
        let exited = scanner.wait(POLL);
        block.beat();
        block.mirror(progress, &mut seen);
        if progress.stop_requested() {
            block.request_stop();
        }
        if !exited && grace.over(progress.stop_requested(), Instant::now()) {
            // Our own child, ended through the handle Windows gave us: never by name or number.
            scanner.terminate();
            return Err(ElevatedError::Stopped);
        }
        // Taken before the scanner exits: the tree's mapping lives as long as one of the two holds it. The control
        // block is writable at the user's level, so `Done` proves nothing: only the high label shows the scanner made
        // the mapping, not another process of the user that took its name first.
        if tree_mapping.is_none() && block.status() == Some(Status::Done) {
            tree_mapping = Some(Mapping::open_owned(
                &control::tree_name(&name),
                Access::Read,
                Label::ReadOnlyBelowHigh,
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
        status @ (Some(
            Status::Running
            | Status::NotAdmin
            | Status::Failed
            | Status::BadMft
            | Status::OutOfMemory
            | Status::Unsupported,
        )
        | None) => {
            // The scanner has no log of its own: its reason is logged here, never shown as a sentence.
            eprintln!(
                "elevated scan: the scanner ended with {status:?}, OS error {}",
                block.os_error()
            );
            Err(ElevatedError::ScannerFailed)
        }
    }
}

/// When the interface first asked the scan to stop, and whether [`STOP_GRACE`] has passed since.
#[derive(Debug, Default)]
struct StopGrace {
    since: Option<Instant>,
}

impl StopGrace {
    fn over(&mut self, stop_requested: bool, now: Instant) -> bool {
        if !stop_requested {
            return false;
        }
        let since = *self.since.get_or_insert(now);
        now.saturating_duration_since(since) >= STOP_GRACE
    }
}

fn setup_error(error: MapError) -> ElevatedError {
    match error {
        MapError::Unsupported => ElevatedError::Unsupported,
        MapError::NotFound
        | MapError::Exists
        | MapError::NotOwner
        | MapError::NotElevated
        | MapError::Os => ElevatedError::LaunchFailed,
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroIsize;
    use std::time::{Duration, Instant};

    use diskdome_core::ScanProgress;
    use raw_window_handle::{RawWindowHandle, WebWindowHandle, Win32WindowHandle};

    use super::{ElevatedError, Owner, STOP_GRACE, StopGrace, scan_volume};

    #[test]
    fn a_stuck_scanner_is_ended_once_the_grace_has_passed() {
        let mut grace = StopGrace::default();
        let start = Instant::now();
        assert!(
            !grace.over(false, start + STOP_GRACE * 2),
            "no stop asked: never ended"
        );
        assert!(
            !grace.over(true, start),
            "the grace starts at the first request"
        );
        let almost = STOP_GRACE - Duration::from_millis(1);
        assert!(!grace.over(true, start + almost));
        assert!(grace.over(true, start + STOP_GRACE), "the grace has passed");
    }

    #[test]
    fn the_prompts_owner_is_the_windows_handle_of_the_app_window() {
        let hwnd = NonZeroIsize::new(0x1234).expect("not zero");
        assert_eq!(
            Owner::of(RawWindowHandle::Win32(Win32WindowHandle::new(hwnd))),
            Some(Owner(0x1234))
        );
        assert_eq!(
            Owner::of(RawWindowHandle::Web(WebWindowHandle::new(1))),
            None,
            "not a Windows window: no owner"
        );
    }

    #[test]
    fn only_a_drive_letter_starts_a_scan() {
        // Refused before any shared memory or prompt: never a UAC prompt in a test.
        for letter in ['1', ':', '\\', 'é'] {
            assert_eq!(
                scan_volume(letter, None, &ScanProgress::default()).err(),
                Some(ElevatedError::BadDrive),
                "{letter:?}"
            );
        }
    }
}
