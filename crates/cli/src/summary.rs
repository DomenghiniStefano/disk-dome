//! `diskdome-cli summary` and `summary-compare` (`docs/screens.md` § 4.8, § 12 test 14: at most 3 MB, written in under
//! 200 ms after the scan, read in under 100 ms): a scanned tree's summary written to a file, timed and read back; two
//! summary files compared.

use std::fs::File;
use std::path::Path;
use std::time::{Duration, Instant};

use diskdome_core::{Change, MatchedBy, Summary, Tree, compare};

const MB: f64 = 1e6;

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

/// Writes the summary of `tree` (its volume's capacity and free space when known) to `out`, then reads it back.
pub fn run(tree: &Tree, capacity_free: Option<(u64, u64)>, out: &Path) -> Result<(), String> {
    let start = Instant::now();
    let stats = diskdome_core::stats(tree);
    let counted = start.elapsed();
    let start = Instant::now();
    let summary = Summary::of(tree, &stats, now(), capacity_free);
    let built = start.elapsed();
    let start = Instant::now();
    let file = File::create(out).map_err(|e| format!("{}: {e}", out.display()))?;
    summary.write_to(file).map_err(|e| format!("{e:?}"))?;
    let written = start.elapsed();
    let bytes = std::fs::metadata(out).map_err(|e| e.to_string())?.len();
    let start = Instant::now();
    let read = read(out)?;
    let read_time = start.elapsed();
    if read != summary {
        return Err("the summary read back differs from the one written".to_owned());
    }
    println!(
        "summary {}: {} folders, {} extensions, {:.2} MB",
        out.display(),
        summary.folders.len(),
        summary.stats.extensions.len(),
        bytes as f64 / MB
    );
    println!(
        "after the scan: built {:.1} ms + written {:.1} ms = {:.1} ms (statistics {:.1} ms, already done in the app); read {:.1} ms",
        ms(built),
        ms(written),
        ms(built + written),
        ms(counted),
        ms(read_time)
    );
    crate::print_memory("memory after the summary");
    Ok(())
}

/// `summary-compare A B`: what changed from A to B, the `top` largest changes of each list.
pub fn run_compare(paths: &[String], top: usize) -> Result<(), String> {
    let [before, after] = paths else {
        return Err("summary-compare needs two summary files: OLDER NEWER".to_owned());
    };
    let (before, after) = (read(Path::new(before))?, read(Path::new(after))?);
    let changes = compare(&before, &after);
    println!(
        "used {:.3} -> {:.3} GB, free {:.3} -> {:.3} GB",
        before.used as f64 / 1e9,
        after.used as f64 / 1e9,
        before.free as f64 / 1e9,
        after.free as f64 / 1e9
    );
    let matched = match changes.matched_by {
        MatchedBy::Reference => "MFT reference",
        MatchedBy::Path => "path",
    };
    println!("folders matched by {matched}");
    print_changes("folders", &changes.folders, top, |key| key.clone());
    println!("moved: {}", changes.moved.len());
    for moved in changes.moved.iter().take(top) {
        println!(
            "  {:10.3} MB  {} -> {}",
            moved.totals.alloc as f64 / MB,
            moved.from,
            moved.to
        );
    }
    print_changes(
        "extensions",
        &changes.extensions,
        top,
        |(extension, category)| format!("{} ({category:?})", extension.as_str()),
    );
    print_changes("categories", &changes.categories, top, |category| {
        format!("{category:?}")
    });
    Ok(())
}

fn print_changes<K>(title: &str, changes: &[Change<K>], top: usize, name: impl Fn(&K) -> String) {
    println!("{title}: {} changed", changes.len());
    for change in changes.iter().take(top) {
        println!(
            "  {:+10.3} MB  {}",
            change.alloc_change() as f64 / MB,
            name(&change.key)
        );
    }
}

fn read(path: &Path) -> Result<Summary, String> {
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Summary::read_from(file).map_err(|e| format!("{}: {e:?}", path.display()))
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}
