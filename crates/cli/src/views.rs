//! `diskdome-cli views`: times the numbers of the views on a scanned tree (`diskdome_core::views`; the card's target:
//! the four together at most 1 s on 14.3 million entries, at most 50 MB more memory) and measures what each allocates.
//! The process's own peak is the scan's, so the extra memory is counted by the allocator below. Clean-up's groups
//! (`diskdome_core::cleanup`) are timed the same way, apart from the four.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use diskdome_core::Tree;
use diskdome_core::cleanup::{can_free_total, groups};
use diskdome_core::views::{big_and_old, dates, places, statistics};
use diskdome_platform::places::user_places;

/// The first round also builds the tree's derived data (the folders' order, the extension numbers), which the app's
/// first filter or statistics build anyway; the others show a view computed again.
const ROUNDS: usize = 4;
const SECONDS_PER_DAY: i64 = 86_400;

/// The system allocator, counting the bytes held now and their peak since [`reset_peak`].
struct Counting;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn grew(bytes: usize) {
    let live = LIVE.fetch_add(bytes, Ordering::Relaxed) + bytes;
    PEAK.fetch_max(live, Ordering::Relaxed);
}

// SAFETY: every call goes to `System` with the caller's own arguments; the counters only add and subtract sizes.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller keeps `alloc`'s contract, which is `System`'s.
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            grew(layout.size());
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: as `alloc`; `System` gets zeroed pages from the OS without touching them.
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() {
            grew(layout.size());
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` came from this allocator, that is from `System`, with this layout.
        unsafe { System.dealloc(ptr, layout) };
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: `ptr` came from `System` with `layout`; the caller keeps `realloc`'s contract.
        let moved = unsafe { System.realloc(ptr, layout, new_size) };
        if !moved.is_null() {
            LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
            grew(new_size);
        }
        moved
    }
}

fn reset_peak() -> usize {
    let live = LIVE.load(Ordering::Relaxed);
    PEAK.store(live, Ordering::Relaxed);
    live
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

fn mb(bytes: usize) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

/// Runs `view` [`ROUNDS`] times and prints its first and best time and the most it held above what was live before;
/// returns the best time and that memory.
fn measure<T>(name: &str, mut view: impl FnMut() -> T) -> (Duration, usize) {
    let mut times = Vec::with_capacity(ROUNDS);
    let mut extra = 0;
    for _ in 0..ROUNDS {
        let before = reset_peak();
        let start = Instant::now();
        std::hint::black_box(view());
        times.push(start.elapsed());
        extra = extra.max(PEAK.load(Ordering::Relaxed).saturating_sub(before));
    }
    let best = times.iter().skip(1).min().copied().unwrap_or_default();
    println!(
        "{name}: first {:.0} ms, then best {:.0} ms of {}; extra memory {:.1} MB",
        ms(times[0]),
        ms(best),
        ROUNDS - 1,
        mb(extra)
    );
    (best, extra)
}

/// `scanned` is the drive the tree stands for (`C:\`), where Clean-up looks for this user's Temp and Downloads.
pub fn run(tree: &Tree, entries: u32, scanned: &str) -> Result<(), String> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u32::try_from(d.as_secs()).unwrap_or(u32::MAX));
    // Today's offset for every date: the app gives each moment its own daylight saving; the time is the same.
    let offset = i64::from(diskdome_platform::clock::local_offset_seconds());
    let local_day = move |t: u32| (i64::from(t) + offset).div_euclid(SECONDS_PER_DAY) as i32;
    let root = tree.root;
    println!("views on {entries} entries, the whole drive, no filter");
    let all = [
        measure("places", || places(tree, root, None)),
        measure("dates", || dates(tree, root, None, now, &local_day)),
        measure("statistics", || statistics(tree, root, None)),
        measure("big and old", || big_and_old(tree, root, None, now)),
    ];
    let total: Duration = all.iter().map(|&(time, _)| time).sum();
    let peak = all.iter().map(|&(_, extra)| extra).max().unwrap_or(0);
    println!(
        "all four: {:.0} ms (target ≤ 1000), the largest extra memory {:.1} MB (target ≤ 50)",
        ms(total),
        mb(peak)
    );
    let user = user_places(scanned);
    measure("clean-up groups", || groups(tree, root, &user, now, None));

    let p = places(tree, root, None);
    for &folder in &p.where_space_goes {
        println!(
            "  where the space goes: {} ({:.2} GB)",
            tree.path(folder, '\\'),
            tree.size[folder as usize] as f64 / 1e9
        );
    }
    let s = statistics(tree, root, None);
    println!(
        "  {} files, {} folders, mean {} B, median {} B; {:.1} % of the files hold {:.1} % of the space",
        s.content.files,
        s.content.folders,
        s.content.mean_size,
        s.content.median_size,
        s.key_point.0 * 100.0,
        s.key_point.1 * 100.0
    );
    if let Some((entry, count)) = s.names.most_common_name {
        println!("  most common name: {} ({count} files)", tree.name(entry));
    }
    let d = dates(tree, root, None, now, &local_day);
    println!(
        "  bytes by age (7 days … older): {:?}",
        d.ages.map(|a| a.size)
    );
    println!(
        "  big and old: {} places",
        big_and_old(tree, root, None, now).len()
    );
    let g = groups(tree, root, &user, now, None);
    println!(
        "  clean-up on {scanned}: {} rebuildable, {} temporary, {} old downloads; up to {:.2} GB",
        g.rebuildable.len(),
        g.temp.len(),
        g.old_downloads.len(),
        can_free_total(&g, 0) as f64 / 1e9
    );
    for &folder in g.rebuildable.iter().take(5) {
        println!("  rebuildable: {}", tree.path(folder, '\\'));
    }
    Ok(())
}
