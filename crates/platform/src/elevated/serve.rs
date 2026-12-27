//! The elevated scanner's side of the hand-over (`docs/architecture.md` › Administrator rights): check the arguments
//! and the caller's control block, run the scan while publishing its counters, write the tree into a mapping of its
//! own and wait for the interface to take it. Reads nothing but the volume the scan opens; writes no file.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use diskdome_core::{ScanProgress, Tree};

use super::control::{
    self, Control, EXIT_BAD_ARGUMENTS, EXIT_CALLER_REJECTED, EXIT_NO_CONTROL, EXIT_OK, Status,
};
use super::handover;
use super::mapping::{Access, MapError, Mapping};

/// How often the counters reach the interface: smooth enough for a progress line.
const PUBLISH_EVERY: Duration = Duration::from_millis(50);
/// How often the scanner looks whether the interface took the tree.
const TAKEN_POLL: Duration = Duration::from_millis(10);
/// How long the scanner keeps the tree for an interface that never takes it (it crashed): then it exits.
const TAKEN_TIMEOUT: Duration = Duration::from_secs(30);

/// Runs the scanner: `args` are its command-line arguments, `scan` reads drive `letter` into a finished tree,
/// counting into the progress it is given and ending with [`Status::Stopped`] when that progress asks to stop.
/// Returns the process's exit code ([`control`]'s `EXIT_*`).
pub fn serve(
    args: &[String],
    scan: impl FnOnce(char, &ScanProgress) -> Result<Tree, Status>,
) -> u8 {
    let Some(args) = control::parse_args(args) else {
        return EXIT_BAD_ARGUMENTS;
    };
    let mapping = match Mapping::open_owned(&args.name, Access::ReadWrite) {
        Ok(mapping) => mapping,
        Err(MapError::NotOwner) => return EXIT_CALLER_REJECTED,
        Err(MapError::NotFound | MapError::Exists | MapError::Os | MapError::Unsupported) => {
            return EXIT_NO_CONTROL;
        }
    };
    let Some(block) = mapping.control().filter(|block| block.is_ours()) else {
        return EXIT_NO_CONTROL;
    };
    let progress = ScanProgress::default();
    let result = scan_publishing(block, &progress, || scan(args.letter, &progress));
    block.publish(&progress);
    match result {
        Ok(tree) => match write_tree(&args.name, &tree) {
            Ok(tree_mapping) => {
                drop(tree);
                block.finish(Status::Done);
                wait_until_taken(block);
                drop(tree_mapping);
            }
            Err(_) => block.finish(Status::Failed),
        },
        Err(status) => block.finish(status),
    }
    EXIT_OK
}

/// Runs `scan` while a second thread publishes the counters into `block` (and passes its stop request on).
fn scan_publishing<T>(block: &Control, progress: &ScanProgress, scan: impl FnOnce() -> T) -> T {
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !done.load(Ordering::Relaxed) {
                block.publish(progress);
                std::thread::sleep(PUBLISH_EVERY);
            }
        });
        let result = scan();
        done.store(true, Ordering::Relaxed);
        result
    })
}

/// The tree in a new mapping named after the control block's, owned by this user.
fn write_tree(name: &str, tree: &Tree) -> Result<Mapping, MapError> {
    let len = handover::encoded_len(tree).ok_or(MapError::Os)?;
    let mut mapping = Mapping::create(&control::tree_name(name), len)?;
    handover::write_tree(tree, mapping.bytes_mut()).map_err(|_| MapError::Os)?;
    Ok(mapping)
}

/// Keeps the tree's mapping alive until the interface holds it too, or [`TAKEN_TIMEOUT`] has passed.
fn wait_until_taken(block: &Control) {
    let start = Instant::now();
    while !block.is_taken() && start.elapsed() < TAKEN_TIMEOUT {
        std::thread::sleep(TAKEN_POLL);
    }
}
