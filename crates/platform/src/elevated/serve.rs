//! The elevated scanner's side of the hand-over (`docs/architecture.md` › Administrator rights): check the arguments
//! and the caller's control block, run the scan while publishing its counters, write the tree into a mapping of its
//! own and wait for the interface to take it. Reads nothing but the volume the scan opens; writes no file.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use diskdome_core::{ScanProgress, Tree};

use super::control::{
    self, Control, EXIT_BAD_ARGUMENTS, EXIT_CALLER_REJECTED, EXIT_NO_CONTROL, EXIT_OK, Pulse,
    ScanEnd, Status,
};
use super::handover;
use super::mapping::{Access, Label, MapError, Mapping};

/// How often the counters reach the interface: smooth enough for a progress line.
const PUBLISH_EVERY: Duration = Duration::from_millis(50);
/// How often the scanner looks whether the interface took the tree.
const TAKEN_POLL: Duration = Duration::from_millis(10);

/// Runs the scanner: `args` are its command-line arguments, `scan` reads drive `letter` into a finished tree,
/// counting into the progress it is given and ending with [`Status::Stopped`] when that progress asks to stop.
/// Returns the process's exit code ([`control`]'s `EXIT_*`).
pub fn serve(
    args: &[String],
    scan: impl FnOnce(char, &ScanProgress) -> Result<Tree, ScanEnd>,
) -> u8 {
    let Some(args) = control::parse_args(args) else {
        return EXIT_BAD_ARGUMENTS;
    };
    // The interface (medium) creates the control block: it carries no label to ask for.
    let mapping = match Mapping::open_owned(&args.name, Access::ReadWrite, Label::Unlabelled) {
        Ok(mapping) => mapping,
        Err(MapError::NotOwner) => return EXIT_CALLER_REJECTED,
        Err(
            MapError::NotFound
            | MapError::Exists
            | MapError::NotElevated
            | MapError::Os
            | MapError::Unsupported,
        ) => {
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
        // Stopped at the very end, or the interface is gone: the tree is not written out.
        Ok(_) if progress.stop_requested() => block.finish(Status::Stopped),
        Ok(tree) => match write_tree(&args.name, &tree) {
            // The mapping stays bound until the interface has taken the tree, the end of this arm.
            Ok(_tree_mapping) => {
                drop(tree);
                block.finish(Status::Done);
                wait_until_taken(block);
            }
            Err(_) => block.finish(Status::Failed),
        },
        Err(end) => block.end(end),
    }
    EXIT_OK
}

/// Runs `scan` while a second thread publishes the counters into `block`, passes its stop request on, and stops the
/// scan when the interface's heartbeat stands still (the interface is gone).
fn scan_publishing<T>(block: &Control, progress: &ScanProgress, scan: impl FnOnce() -> T) -> T {
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let mut pulse = Pulse::new(block.heartbeat(), Instant::now());
            while !done.load(Ordering::Relaxed) {
                block.publish(progress);
                if !pulse.alive(block.heartbeat(), Instant::now()) {
                    progress.request_stop();
                }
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
    // Read-only for the interface: it only needs to read, and nothing below high integrity can change the bytes it reads.
    let mut mapping = Mapping::create(&control::tree_name(name), len, Label::ReadOnlyBelowHigh)?;
    handover::write_tree(tree, mapping.bytes_mut()).map_err(|_| MapError::Os)?;
    Ok(mapping)
}

/// Keeps the tree's mapping alive until the interface holds it too, or its heartbeat stands still (it is gone).
fn wait_until_taken(block: &Control) {
    let mut pulse = Pulse::new(block.heartbeat(), Instant::now());
    while !block.is_taken() && pulse.alive(block.heartbeat(), Instant::now()) {
        std::thread::sleep(TAKEN_POLL);
    }
}
