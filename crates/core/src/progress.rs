//! A scan's live counters, shared by the scanner's threads and the interface without a lock, and the interface's
//! request to stop (`docs/architecture.md`, Interface).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// What a running scan has counted so far, and whether the interface asked it to stop.
#[derive(Debug, Default)]
pub struct ScanProgress {
    files: AtomicU64,
    folders: AtomicU64,
    bytes: AtomicU64,
    /// The `$MFT` scan only: records read of the index, and how many it holds (0 until known), so the interface can
    /// tell how far the read is and the time left (`docs/screens.md` § 2.2). A folder walk leaves both at 0.
    records_read: AtomicU64,
    records_total: AtomicU64,
    stop: AtomicBool,
}

impl ScanProgress {
    /// Counts what a scanner thread just read: called once per batch, not per entry.
    pub fn add(&self, files: u64, folders: u64, bytes: u64) {
        saturating_add(&self.files, files);
        saturating_add(&self.folders, folders);
        saturating_add(&self.bytes, bytes);
    }

    pub fn files(&self) -> u64 {
        self.files.load(Ordering::Relaxed)
    }

    pub fn folders(&self) -> u64 {
        self.folders.load(Ordering::Relaxed)
    }

    /// Logical bytes counted so far.
    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed)
    }

    /// The index holds `total` records: said once, before the first is read.
    pub fn expect_records(&self, total: u64) {
        self.records_total.store(total, Ordering::Relaxed);
    }

    /// Counts records of the index just read: once per chunk.
    pub fn read_records(&self, records: u64) {
        saturating_add(&self.records_read, records);
    }

    pub fn records_read(&self) -> u64 {
        self.records_read.load(Ordering::Relaxed)
    }

    /// The records the index holds; 0 while not known (a folder walk never knows).
    pub fn records_total(&self) -> u64 {
        self.records_total.load(Ordering::Relaxed)
    }

    /// Asks the scan to stop at its next check.
    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn stop_requested(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

/// Adds `n` to `counter`, stopping at `u64::MAX`: a corrupt size read from disk must not wrap a counter to a small
/// number (`fetch_add` wraps).
fn saturating_add(counter: &AtomicU64, n: u64) {
    // The closure always answers `Some`, so the update cannot fail.
    let _ = counter.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |now| {
        Some(now.saturating_add(n))
    });
}

#[cfg(test)]
mod tests {
    use super::ScanProgress;

    #[test]
    fn a_count_past_the_largest_number_stays_at_it() {
        let progress = ScanProgress::default();
        progress.add(0, 0, u64::MAX - 1);
        progress.add(1, 1, 10);
        assert_eq!(progress.bytes(), u64::MAX, "saturated, not wrapped");
        assert_eq!(progress.files(), 1);
    }

    #[test]
    fn counts_from_many_threads_add_up() {
        let progress = ScanProgress::default();
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    for _ in 0..1000 {
                        progress.add(2, 1, 10);
                    }
                });
            }
        });
        assert_eq!(progress.files(), 8000);
        assert_eq!(progress.folders(), 4000);
        assert_eq!(progress.bytes(), 40_000);
    }

    #[test]
    fn a_stop_request_is_seen() {
        let progress = ScanProgress::default();
        assert!(!progress.stop_requested());
        progress.request_stop();
        assert!(progress.stop_requested());
    }
}
