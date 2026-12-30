//! The control block the interface and the elevated scanner share while a scan runs, and the scanner's arguments
//! (`docs/architecture.md` › Administrator rights). Pure Rust: the block is atomics laid out in C order, so the same
//! code reads it in shared memory and, in the tests, in an ordinary allocation.

use std::sync::atomic::{AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use diskdome_core::ScanProgress;

const MAGIC: u32 = u32::from_le_bytes(*b"DDsc");
const VERSION: u32 = 4;
/// A hand-over object's name: this prefix and 128 random bits in hexadecimal, in the session's own namespace.
const NAME_PREFIX: &str = r"Local\DiskDome-";
/// How long the scanner keeps going while the interface's heartbeat stands still: the interface beats every 50 ms,
/// so this many seconds mean it is gone (closed or crashed), and the scanner stops and exits.
pub const HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(5);
const NAME_RANDOM_BYTES: usize = 16;
/// The tree's mapping is named after the control block's.
const TREE_SUFFIX: &str = "-tree";

/// The scanner's exit codes. Anything else (a crash) reads as a failure too.
pub const EXIT_OK: u8 = 0;
/// The arguments are not exactly a drive letter and a hand-over name.
pub const EXIT_BAD_ARGUMENTS: u8 = 2;
/// The control block cannot be opened or is not one of ours.
pub const EXIT_NO_CONTROL: u8 = 3;
/// The control block belongs to another user.
pub const EXIT_CALLER_REJECTED: u8 = 4;

/// Where the scan stands, written by the scanner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Status {
    Running = 0,
    /// The tree is in its mapping, waiting for the interface to take it.
    Done = 1,
    Stopped = 2,
    NotNtfs = 3,
    NotAdmin = 4,
    /// An OS call failed, its error code in [`Control::os_error`]; or the tree could not be handed over (code 0).
    Failed = 5,
    /// The `$MFT` layout is not what was expected.
    BadMft = 6,
    /// Memory for the scan's buffers could not be allocated.
    OutOfMemory = 7,
    /// Reading a volume's `$MFT` is not available on this platform.
    Unsupported = 8,
}

impl Status {
    fn from_code(code: u32) -> Option<Self> {
        match code {
            0 => Some(Status::Running),
            1 => Some(Status::Done),
            2 => Some(Status::Stopped),
            3 => Some(Status::NotNtfs),
            4 => Some(Status::NotAdmin),
            5 => Some(Status::Failed),
            6 => Some(Status::BadMft),
            7 => Some(Status::OutOfMemory),
            8 => Some(Status::Unsupported),
            _ => None,
        }
    }
}

/// How a scan ended without a tree, as the scanner tells the interface: codes only, never the OS message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScanEnd {
    pub status: Status,
    /// The failed OS call's error code with [`Status::Failed`], 0 otherwise.
    pub os_error: i32,
}

/// The shared block. The interface creates it and calls [`Control::start`]; the scanner checks
/// [`Control::is_ours`], publishes its counters and ends with [`Control::finish`].
#[repr(C)]
#[derive(Debug, Default)]
pub struct Control {
    magic: AtomicU32,
    version: AtomicU32,
    status: AtomicU32,
    /// Scanner → interface: see [`ScanEnd::os_error`].
    os_error: AtomicI32,
    /// Interface → scanner: non-zero asks the scan to stop.
    stop: AtomicU32,
    /// Interface → scanner: non-zero once the interface holds the tree's mapping, so the scanner may exit.
    taken: AtomicU32,
    /// Interface → scanner: moves while the interface waits; see [`HEARTBEAT_TIMEOUT`].
    heartbeat: AtomicU64,
    files: AtomicU64,
    folders: AtomicU64,
    bytes: AtomicU64,
    records_read: AtomicU64,
    records_total: AtomicU64,
}

/// What the interface already mirrored into its [`ScanProgress`], which only adds.
#[derive(Debug, Default)]
pub struct Seen {
    files: u64,
    folders: u64,
    bytes: u64,
    records_read: u64,
}

impl Control {
    /// Interface: marks a fresh block as ours, before the scanner starts.
    pub fn start(&self) {
        self.version.store(VERSION, Ordering::Relaxed);
        self.status.store(Status::Running as u32, Ordering::Relaxed);
        self.magic.store(MAGIC, Ordering::Release);
    }

    /// Scanner: the block was started by DiskDome's interface of this version.
    pub fn is_ours(&self) -> bool {
        self.magic.load(Ordering::Acquire) == MAGIC
            && self.version.load(Ordering::Relaxed) == VERSION
    }

    /// Scanner: copies the counters into the block and passes the interface's stop request to the scan.
    pub fn publish(&self, progress: &ScanProgress) {
        self.files.store(progress.files(), Ordering::Relaxed);
        self.folders.store(progress.folders(), Ordering::Relaxed);
        self.bytes.store(progress.bytes(), Ordering::Relaxed);
        self.records_read
            .store(progress.records_read(), Ordering::Relaxed);
        self.records_total
            .store(progress.records_total(), Ordering::Relaxed);
        if self.stop.load(Ordering::Relaxed) != 0 {
            progress.request_stop();
        }
    }

    /// Interface: adds to `progress` what the scanner counted since the last call.
    pub fn mirror(&self, progress: &ScanProgress, seen: &mut Seen) {
        let now = Seen {
            files: self.files.load(Ordering::Relaxed),
            folders: self.folders.load(Ordering::Relaxed),
            bytes: self.bytes.load(Ordering::Relaxed),
            records_read: self.records_read.load(Ordering::Relaxed),
        };
        progress.add(
            now.files.saturating_sub(seen.files),
            now.folders.saturating_sub(seen.folders),
            now.bytes.saturating_sub(seen.bytes),
        );
        progress.read_records(now.records_read.saturating_sub(seen.records_read));
        progress.expect_records(self.records_total.load(Ordering::Relaxed));
        *seen = now;
    }

    /// Interface: asks the scan to stop at its next chunk.
    pub fn request_stop(&self) {
        self.stop.store(1, Ordering::Relaxed);
    }

    /// Scanner: the scan's end; with [`Status::Done`] the tree's mapping is complete.
    pub fn finish(&self, status: Status) {
        self.status.store(status as u32, Ordering::Release);
    }

    /// Scanner: the scan ended without a tree; the error code is stored before the status that publishes it.
    pub fn end(&self, end: ScanEnd) {
        self.os_error.store(end.os_error, Ordering::Relaxed);
        self.finish(end.status);
    }

    /// Interface: where the scan stands; `None` for a code no scanner writes.
    pub fn status(&self) -> Option<Status> {
        Status::from_code(self.status.load(Ordering::Acquire))
    }

    /// Interface: the OS error code of a scan that ended [`Status::Failed`], 0 when it has none. Read after
    /// [`Control::status`], which makes it visible.
    pub fn os_error(&self) -> i32 {
        self.os_error.load(Ordering::Relaxed)
    }

    /// Interface: it holds the tree's mapping.
    pub fn mark_taken(&self) {
        self.taken.store(1, Ordering::Release);
    }

    /// Scanner: the interface holds the tree's mapping.
    pub fn is_taken(&self) -> bool {
        self.taken.load(Ordering::Acquire) != 0
    }

    /// Interface: says it is still there, at each poll.
    pub fn beat(&self) {
        self.heartbeat.fetch_add(1, Ordering::Relaxed);
    }

    /// Scanner: the heartbeat's current value.
    pub fn heartbeat(&self) -> u64 {
        self.heartbeat.load(Ordering::Relaxed)
    }
}

/// The scanner's watch on the interface's heartbeat.
#[derive(Debug)]
pub struct Pulse {
    last: u64,
    since: Instant,
}

impl Pulse {
    /// Starts watching from the heartbeat's value `beat` at `now`.
    pub fn new(beat: u64, now: Instant) -> Self {
        Self {
            last: beat,
            since: now,
        }
    }

    /// The interface is there: its heartbeat moved less than [`HEARTBEAT_TIMEOUT`] before `now`.
    pub fn alive(&mut self, beat: u64, now: Instant) -> bool {
        if beat != self.last {
            self.last = beat;
            self.since = now;
        }
        now.saturating_duration_since(self.since) < HEARTBEAT_TIMEOUT
    }
}

/// What the scanner was asked to do.
#[derive(Debug, PartialEq, Eq)]
pub struct ScannerArgs {
    /// `A`–`Z`.
    pub letter: char,
    /// The control block's name.
    pub name: String,
}

/// A hand-over name from 128 random bits.
pub fn handover_name(random: [u8; NAME_RANDOM_BYTES]) -> String {
    random
        .iter()
        .fold(NAME_PREFIX.to_owned(), |name, b| format!("{name}{b:02x}"))
}

/// The name of the mapping that holds the tree of the scan controlled by `name`.
pub fn tree_name(name: &str) -> String {
    format!("{name}{TREE_SUFFIX}")
}

/// The scanner's command line: the letter and the name, separated by a space (neither holds one).
pub fn scanner_parameters(letter: char, name: &str) -> String {
    format!("{letter} {name}")
}

/// The scanner's arguments: exactly an upper-case drive letter and a name made by [`handover_name`]. Anything else,
/// a path above all, is refused.
pub fn parse_args(args: &[String]) -> Option<ScannerArgs> {
    let [letter, name] = args else {
        return None;
    };
    let letter = match letter.as_bytes() {
        [b] if b.is_ascii_uppercase() => char::from(*b),
        _ => return None,
    };
    let random = name.strip_prefix(NAME_PREFIX)?;
    let hex = |c: char| c.is_ascii_digit() || ('a'..='f').contains(&c);
    (random.len() == NAME_RANDOM_BYTES * 2 && random.chars().all(hex)).then(|| ScannerArgs {
        letter,
        name: name.clone(),
    })
}

#[cfg(test)]
mod tests {
    use diskdome_core::ScanProgress;

    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};

    use super::{
        Control, HEARTBEAT_TIMEOUT, Pulse, ScanEnd, ScannerArgs, Seen, Status, VERSION,
        handover_name, parse_args, scanner_parameters, tree_name,
    };

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    const NAME: &str = r"Local\DiskDome-000102030405060708090a0b0c0d0e0f";

    #[test]
    fn a_name_holds_its_random_bits_in_hex() {
        let random: [u8; 16] = std::array::from_fn(|i| i as u8);
        assert_eq!(handover_name(random), NAME);
        assert_eq!(tree_name(NAME), format!("{NAME}-tree"));
    }

    #[test]
    fn the_scanner_accepts_a_letter_and_a_name_only() {
        let line = scanner_parameters('C', NAME);
        let parts: Vec<&str> = line.split(' ').collect();
        assert_eq!(
            parse_args(&args(&parts)),
            Some(ScannerArgs {
                letter: 'C',
                name: NAME.to_owned()
            }),
            "the interface's own command line"
        );
        let refused: [&[&str]; 9] = [
            &[],
            &["C"],
            &["C", NAME, "extra"],
            &["c", NAME],
            &["C:", NAME],
            &["1", NAME],
            &[r"C:\Windows", NAME],
            &["C", r"Local\DiskDome-..\..\file"],
            &["C", r"Local\DiskDome-000102030405060708090A0B0C0D0E0F"],
        ];
        for list in refused {
            assert_eq!(parse_args(&args(list)), None, "{list:?}");
        }
        let short = &NAME[..NAME.len() - 1];
        assert_eq!(parse_args(&args(&["C", short])), None, "a name too short");
    }

    #[test]
    fn a_block_is_ours_only_once_started() {
        let block = Control::default();
        assert!(!block.is_ours());
        block.version.store(VERSION, Ordering::Relaxed);
        assert!(!block.is_ours(), "the version alone does not make it ours");
        block.start();
        assert!(block.is_ours());
        assert_eq!(block.status(), Some(Status::Running));
    }

    #[test]
    fn the_counters_reach_the_interface_as_they_grow() {
        let block = Control::default();
        block.start();
        let scanner = ScanProgress::default();
        let interface = ScanProgress::default();
        let mut seen = Seen::default();
        scanner.add(10, 2, 1000);
        scanner.expect_records(100);
        scanner.read_records(40);
        block.publish(&scanner);
        block.mirror(&interface, &mut seen);
        scanner.add(5, 1, 500);
        scanner.read_records(20);
        block.publish(&scanner);
        block.mirror(&interface, &mut seen);
        block.mirror(&interface, &mut seen);
        assert_eq!(
            (interface.files(), interface.folders(), interface.bytes()),
            (15, 3, 1500),
            "each count added once"
        );
        assert_eq!(
            (interface.records_read(), interface.records_total()),
            (60, 100),
            "the index read as far as the scanner has, of all its records"
        );
    }

    #[test]
    fn a_stop_request_reaches_the_scan() {
        let block = Control::default();
        block.start();
        let scanner = ScanProgress::default();
        block.publish(&scanner);
        assert!(!scanner.stop_requested());
        block.request_stop();
        block.publish(&scanner);
        assert!(scanner.stop_requested());
    }

    #[test]
    fn the_end_and_the_hand_over_are_seen_by_the_other_side() {
        let block = Control::default();
        block.start();
        block.finish(Status::Done);
        assert_eq!(block.status(), Some(Status::Done));
        assert!(!block.is_taken());
        block.mark_taken();
        assert!(block.is_taken());
        block.status.store(99, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(block.status(), None, "a code no scanner writes");
    }

    /// A failed scan tells the interface why, so the interface can log it: the kind, and an OS call's error code.
    #[test]
    fn a_failure_reaches_the_interface_with_its_code() {
        let block = Control::default();
        block.start();
        block.end(ScanEnd {
            status: Status::Failed,
            os_error: 5,
        });
        assert_eq!(block.status(), Some(Status::Failed));
        assert_eq!(block.os_error(), 5, "the OS call's error code");
        for status in [Status::BadMft, Status::OutOfMemory, Status::Unsupported] {
            block.finish(status);
            assert_eq!(block.status(), Some(status), "each failure is told apart");
        }
    }

    #[test]
    fn a_heartbeat_that_stands_still_is_given_up() {
        let block = Control::default();
        block.start();
        let start = Instant::now();
        let mut pulse = Pulse::new(block.heartbeat(), start);
        let almost = HEARTBEAT_TIMEOUT - Duration::from_millis(1);
        assert!(
            pulse.alive(block.heartbeat(), start + almost),
            "still within the timeout"
        );
        block.beat();
        let later = start + HEARTBEAT_TIMEOUT;
        assert!(
            pulse.alive(block.heartbeat(), later),
            "a beat starts the timeout again"
        );
        assert!(pulse.alive(block.heartbeat(), later + almost));
        assert!(
            !pulse.alive(block.heartbeat(), later + HEARTBEAT_TIMEOUT),
            "no beat for the whole timeout"
        );
    }
}
