//! A scan's live counters, shared by the scanner's threads and the interface without a lock, and the interface's
//! request to stop (`docs/architecture.md`, Interface).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// What a running scan has counted so far, and whether the interface asked it to stop.
#[derive(Debug, Default)]
pub struct ScanProgress {
    files: AtomicU64,
    folders: AtomicU64,
    bytes: AtomicU64,
    stop: AtomicBool,
}

impl ScanProgress {
    /// Counts what a scanner thread just read: called once per batch, not per entry.
    pub fn add(&self, files: u64, folders: u64, bytes: u64) {
        self.files.fetch_add(files, Ordering::Relaxed);
        self.folders.fetch_add(folders, Ordering::Relaxed);
        self.bytes.fetch_add(bytes, Ordering::Relaxed);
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

    /// Asks the scan to stop at its next check.
    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn stop_requested(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::ScanProgress;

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
