//! Benchmark of live updates (`docs/screens.md` § 12 test 3): bursts of journal changes applied to a finished tree, each
//! timed against the 1 s target: an `npm install` (one folder, packages of 48 files: N changes), every one of those
//! files growing, then all of them deleted. Opens no window.
//!
//! ```text
//! cargo run -p diskdome-core --release --example changes_bench -- [--entries N] [--changes N]
//! ```

use std::time::Instant;

use diskdome_core::changes::{FileChange, Records, Stat, apply};
use diskdome_core::{Entry, Tree, flag};

const DEFAULT_ENTRIES: u64 = 1_000_000;
/// Test 3's burst.
const DEFAULT_CHANGES: u64 = 100_000;
/// The drive's folders, each this many files.
const FILES_PER_FOLDER: u64 = 100;
/// An installed package: a folder and its files.
const FILES_PER_PACKAGE: u64 = 48;
const FILE_SIZE: u64 = 4096;
/// Test 3: a burst applied within this time.
const TARGET_SECONDS: f64 = 1.0;
const ROOT: u32 = 0;
/// The folder the packages are installed in: the drive's first folder.
const PROJECT: u64 = 1;

fn arg(name: &str, default: u64) -> u64 {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|a| a == name)
        .and_then(|k| args.get(k + 1))
        .and_then(|v| v.replace('_', "").parse().ok())
        .unwrap_or(default)
}

fn push(t: &mut Tree, name: &str, parent: u32, dir: bool) -> u32 {
    let name_off = t.names.push(name.as_bytes());
    t.push(Entry {
        name_off,
        name_len: name.len() as u16,
        parent,
        size: if dir { 0 } else { FILE_SIZE },
        alloc: u32::from(!dir),
        flags: flag::PRESENT | if dir { flag::DIR } else { 0 },
        ..Entry::default()
    })
}

/// A finished drive of `entries`: the root and folders of [`FILES_PER_FOLDER`] files under it.
fn drive(entries: u64) -> Tree {
    let mut t = Tree::with_slots(0);
    push(&mut t, ".", ROOT, true);
    let mut folder = ROOT;
    for n in 0..entries.saturating_sub(1) {
        if n % (FILES_PER_FOLDER + 1) == 0 {
            folder = push(&mut t, &format!("d{n}"), ROOT, true);
        } else {
            push(&mut t, &format!("f{n}.dat"), folder, false);
        }
    }
    t.finish(ROOT);
    t
}

fn file(record: u64, parent: u64, size: u64) -> FileChange {
    FileChange::Now {
        record,
        parent,
        name: format!("f{record}.js"),
        dir: false,
        attrs: 0,
        stat: Some(Stat {
            size,
            alloc: size.next_multiple_of(FILE_SIZE),
            ..Stat::default()
        }),
    }
}

/// `changes` new records from `first`: the install folder, then each package's folder followed by its files.
fn install(first: u64, changes: u64) -> Vec<FileChange> {
    let modules = first;
    let mut batch = vec![FileChange::Now {
        record: modules,
        parent: PROJECT,
        name: "node_modules".to_string(),
        dir: true,
        attrs: 0,
        stat: None,
    }];
    let mut package = modules;
    for record in first + 1..first + changes {
        if (record - first - 1).is_multiple_of(FILES_PER_PACKAGE + 1) {
            package = record;
            batch.push(FileChange::Now {
                record,
                parent: modules,
                name: format!("p{record}"),
                dir: true,
                attrs: 0,
                stat: None,
            });
        } else {
            batch.push(file(record, package, FILE_SIZE));
        }
    }
    batch
}

fn timed(label: &str, t: &mut Tree, records: &mut Records, batch: &[FileChange]) {
    let start = Instant::now();
    let applied = apply(t, records, batch);
    let seconds = start.elapsed().as_secs_f64();
    println!(
        "{label}: {} changes in {seconds:.3} s ({} added, {} removed, {} changed, {} missed){}",
        batch.len(),
        applied.added.len(),
        applied.removed.len(),
        applied.changed.len(),
        applied.missed,
        if seconds > TARGET_SECONDS {
            " — over the 1 s target"
        } else {
            ""
        }
    );
}

fn main() {
    let entries = arg("--entries", DEFAULT_ENTRIES);
    let changes = arg("--changes", DEFAULT_CHANGES);
    let start = Instant::now();
    let mut t = drive(entries);
    let before = (
        t.size[ROOT as usize],
        t.alloc[ROOT as usize],
        t.files[ROOT as usize],
    );
    println!(
        "drive of {} entries built in {:.2} s",
        t.len(),
        start.elapsed().as_secs_f64()
    );
    let first = t.len() as u64;
    let mut records = Records::new(first);

    let installed = install(first, changes);
    timed("install", &mut t, &mut records, &installed);

    let grown: Vec<FileChange> = installed
        .iter()
        .filter_map(|change| match change {
            FileChange::Now {
                record,
                parent,
                dir: false,
                ..
            } => Some(file(*record, *parent, 2 * FILE_SIZE)),
            FileChange::Now { .. } | FileChange::Gone { .. } => None,
        })
        .collect();
    timed("grow", &mut t, &mut records, &grown);

    // Files first, each folder after what it holds, as Windows deletes them.
    let deleted: Vec<FileChange> = installed
        .iter()
        .rev()
        .filter_map(|change| match change {
            FileChange::Now { record, .. } => Some(FileChange::Gone { record: *record }),
            FileChange::Gone { .. } => None,
        })
        .collect();
    timed("delete", &mut t, &mut records, &deleted);

    let after = (
        t.size[ROOT as usize],
        t.alloc[ROOT as usize],
        t.files[ROOT as usize],
    );
    println!(
        "root totals back to the drive's: {}",
        if after == before { "yes" } else { "NO" }
    );
}
