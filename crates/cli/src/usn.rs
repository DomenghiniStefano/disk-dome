//! `diskdome-cli usn C: [SECONDS]`: whether this user can read drive C:'s USN journal without elevation
//! (`docs/architecture.md` › Keeping the model current), then the changes it reports for SECONDS (30 by default), as
//! live updates would apply them. Run it from a normal prompt: an elevated one answers for the administrator.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use diskdome_core::changes::FileChange;
use diskdome_platform::usn::Journal;

use super::{Args, drive_letter, secs};

const DEFAULT_SECONDS: u64 = 30;
/// How often the timer looks whether the reading ended on its own (an error).
const TIMER_STEP: Duration = Duration::from_millis(100);
/// Changes printed per batch; the others are only counted.
const PRINT_MAX: usize = 20;

/// What the reading saw, printed at the end.
#[derive(Default)]
struct Seen {
    batches: u64,
    records: u64,
    changes: u64,
    /// Records without a name: the unprivileged read withholds them all.
    nameless: u64,
    /// Changes still without a name once their file is opened by reference: gone since, or not this user's to open.
    unnamed: u64,
    /// Changed files whose sizes this user could not read.
    sizeless: u64,
    /// Time spent folding the records and asking the names and sizes.
    folding: Duration,
}

pub fn run(args: &Args) -> Result<(), String> {
    let letter = args
        .positional
        .get(1)
        .and_then(|s| drive_letter(s))
        .ok_or("which drive? e.g. C:")?;
    let seconds = match args.positional.get(2) {
        Some(s) => s
            .parse::<u64>()
            .map_err(|_| format!("seconds: not a number: {s}"))?,
        None => DEFAULT_SECONDS,
    };
    let mut journal = Journal::open(letter)
        .map_err(|e| format!("the journal of {letter}: cannot be opened as this user: {e:?}"))?;
    println!(
        "the journal of {letter}: opened as this user; reading for {seconds} s (create, write, rename and delete some files)"
    );
    let stop = AtomicBool::new(false);
    let start = Instant::now();
    let mut seen = Seen::default();
    let result = std::thread::scope(|scope| {
        scope.spawn(|| {
            while !stop.load(Ordering::Relaxed) && start.elapsed() < Duration::from_secs(seconds) {
                std::thread::sleep(TIMER_STEP);
            }
            stop.store(true, Ordering::Relaxed);
        });
        let result = read(&mut journal, &stop, &mut seen);
        stop.store(true, Ordering::Relaxed);
        result
    });
    println!(
        "{:.1} s: {} batches, {} records, {} changes; {} records without a name, {} changes without a name, {} without sizes; \
         folding, names and sizes {:.3} s",
        secs(start.elapsed()),
        seen.batches,
        seen.records,
        seen.changes,
        seen.nameless,
        seen.unnamed,
        seen.sizeless,
        secs(seen.folding)
    );
    result.map_err(|e| format!("the journal of {letter}: cannot be read as this user: {e:?}"))
}

/// Reads batches until `stop`, printing each one's changes.
fn read(
    journal: &mut Journal,
    stop: &AtomicBool,
    seen: &mut Seen,
) -> Result<(), diskdome_platform::usn::UsnFailure> {
    while !stop.load(Ordering::Relaxed) {
        let batch = journal.read(stop)?;
        if batch.is_empty() {
            continue;
        }
        let folding = Instant::now();
        let changes = journal.changes(&batch);
        seen.folding += folding.elapsed();
        seen.batches += 1;
        seen.records += batch.len() as u64;
        seen.changes += changes.len() as u64;
        seen.nameless += batch.iter().filter(|r| r.name.is_empty()).count() as u64;
        for (k, change) in changes.iter().enumerate() {
            let line = match change {
                FileChange::Gone { record } => format!("  gone    record {record}"),
                FileChange::Now {
                    record,
                    parent,
                    name,
                    dir,
                    stat,
                    ..
                } => {
                    if name.is_empty() {
                        seen.unnamed += 1;
                    }
                    let what = if *dir {
                        "folder".to_string()
                    } else if let Some(s) = stat {
                        format!("{} B, {} B on disk", s.size, s.alloc)
                    } else {
                        seen.sizeless += 1;
                        "no sizes".to_string()
                    };
                    format!("  now     record {record} in {parent}: «{name}» ({what})")
                }
            };
            if k < PRINT_MAX {
                println!("{line}");
            }
        }
        if changes.len() > PRINT_MAX {
            println!("  … and {} more", changes.len() - PRINT_MAX);
        }
    }
    Ok(())
}
