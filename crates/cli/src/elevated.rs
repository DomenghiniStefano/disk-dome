//! `diskdome-cli elevated-scan C: [--export FILE.csv]`: scan mode 1 end to end, as the interface runs it
//! (`docs/architecture.md` › Administrator rights): run from a normal prompt, it starts `diskdome-scanner` with a UAC
//! prompt and reads the tree back through shared memory. The memory printed is this process's: the interface's side.

use std::time::{Duration, Instant};

use diskdome_core::{ScanProgress, flag};
use diskdome_platform::elevated::scan_volume;

use super::{Args, drive_letter, export, mb, print_memory, secs};

/// How often the live counters are read: the resolution of the «from the first counts» time.
const POLL: Duration = Duration::from_millis(100);
/// Polls between two printed lines of counters.
const PRINT_EVERY: u32 = 10;

pub fn run(args: &Args) -> Result<(), String> {
    let letter = args
        .positional
        .get(1)
        .and_then(|s| drive_letter(s))
        .ok_or("which drive? e.g. C:")?;
    let progress = ScanProgress::default();
    let launch = Instant::now();
    let mut first_counts = None;
    let (result, wall) = std::thread::scope(|scope| {
        let worker = scope.spawn(|| {
            let result = scan_volume(letter, None, &progress);
            (result, launch.elapsed())
        });
        let mut polls = 0u32;
        while !worker.is_finished() {
            std::thread::sleep(POLL);
            if first_counts.is_none() && progress.files() > 0 {
                first_counts = Some(launch.elapsed());
            }
            polls += 1;
            if polls.is_multiple_of(PRINT_EVERY) {
                println!(
                    "counted {} files, {} folders, {:.3} GB",
                    progress.files(),
                    progress.folders(),
                    progress.bytes() as f64 / 1e9
                );
            }
        }
        worker.join()
    })
    .map_err(|_| "the scan's thread panicked".to_owned())?;
    let tree = result.map_err(|e| format!("elevated scan: {e:?}"))?;
    let (mut files, mut folders) = (0u64, 0u64);
    for i in (0..tree.len() as u32).filter(|&i| tree.flags[i as usize] & flag::LINKED != 0) {
        if tree.is_dir(i) {
            folders += 1;
        } else {
            files += 1;
        }
    }
    println!(
        "entries {} = {files} files + {folders} folders",
        files + folders
    );
    match first_counts {
        Some(first) => println!(
            "time {:.2} s from the launch (the UAC prompt included), {:.2} s from the first counts",
            secs(wall),
            secs(wall.saturating_sub(first))
        ),
        None => println!(
            "time {:.2} s from the launch (the UAC prompt included)",
            secs(wall)
        ),
    }
    println!(
        "model {:.0} MB; root: size {:.3} GB, allocated {:.3} GB",
        mb(tree.heap_bytes() as u64),
        tree.size[tree.root as usize] as f64 / 1e9,
        tree.alloc_bytes(tree.root) as f64 / 1e9
    );
    print_memory("memory of this process (the interface's side)");
    if let Some(path) = &args.export {
        let start = Instant::now();
        let count = export::folders_csv(&tree, letter, path).map_err(|e| e.to_string())?;
        println!(
            "exported {count} folders to {} in {:.2} s",
            path.display(),
            secs(start.elapsed())
        );
    }
    Ok(())
}
