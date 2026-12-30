//! The Statistics' sizes (`docs/screens.md` § 4.6 Sizes, § 4.7 «Concentration»): a histogram of every file size, the
//! Concentration curve and the key point drawn from it, and the exact median.

use super::share;
use crate::views::Scope;

/// Each pass refining the median splits its range in 2^16 parts.
const PART_BITS: u32 = 16;
/// Buckets below 1 KiB, one per size, then per doubling (11 to 64 significant bits).
const STEPS: usize = 1024;
const BUCKETS: usize = STEPS * 55;

/// Every file size counted in a bucket: exact below 1 KiB, then 1 024 buckets per doubling, so a bucket spans under
/// 0.1 % of its sizes. The files and their bytes per bucket, 56 320 of each.
pub(super) struct SizeHistogram {
    files: Vec<u64>,
    bytes: Vec<u64>,
    /// The files at least as large as the mean, and their bytes: the key point.
    pub(super) from_mean: (u64, u64),
}

impl SizeHistogram {
    fn new() -> Self {
        Self {
            files: vec![0; BUCKETS],
            bytes: vec![0; BUCKETS],
            from_mean: (0, 0),
        }
    }

    /// Every file of the scope, with `mean` the files' mean size.
    pub(super) fn count(scope: &Scope, mean: u64) -> Self {
        scope
            .in_parts(|part| {
                let mut sizes = Self::new();
                part.files(|i| sizes.add(part.tree.size[i], mean));
                sizes
            })
            .into_iter()
            .reduce(Self::merge)
            .unwrap_or_else(Self::new)
    }

    fn add(&mut self, size: u64, mean: u64) {
        let key = size_key(size);
        self.files[key] += 1;
        self.bytes[key] += size;
        if size >= mean {
            self.from_mean.0 += 1;
            self.from_mean.1 += size;
        }
    }

    fn merge(mut self, other: Self) -> Self {
        for (files, other) in self.files.iter_mut().zip(other.files) {
            *files += other;
        }
        for (bytes, other) in self.bytes.iter_mut().zip(other.bytes) {
            *bytes += other;
        }
        self.from_mean.0 += other.from_mean.0;
        self.from_mean.1 += other.from_mean.1;
        self
    }

    pub(super) fn concentration(&self, files: u64, bytes: u64) -> Vec<(f32, f32)> {
        let mut points = Vec::new();
        let (mut so_far, mut held, mut drawn) = (0, 0, 0);
        for key in (0..BUCKETS).rev() {
            so_far += self.files[key];
            held += self.bytes[key];
            let doubling_ends = key == 0 || doubling(key) != doubling(key - 1);
            if doubling_ends && so_far != drawn {
                points.push((share(so_far, files), share(held, bytes)));
                drawn = so_far;
            }
        }
        points
    }
}

/// The bucket of a size.
fn size_key(size: u64) -> usize {
    if size < STEPS as u64 {
        return size as usize;
    }
    let bits = 64 - size.leading_zeros();
    (bits as usize - 10) * STEPS + (size >> (bits - 11)) as usize % STEPS
}

/// The smallest size of bucket `key` and the log2 of how many sizes it spans.
fn bucket_range(key: usize) -> (u64, u32) {
    if key < STEPS {
        return (key as u64, 0);
    }
    let shift = (key / STEPS) as u32 - 1;
    (((STEPS + key % STEPS) as u64) << shift, shift)
}

/// The doubling of size bucket `key` falls in: its sizes' significant bits.
fn doubling(key: usize) -> u32 {
    if key < STEPS {
        64 - (key as u64).leading_zeros()
    } else {
        (key / STEPS) as u32 + 10
    }
}

/// The slot of `counts` holding item number `rank` (from 0) of what they count, and how many come before it.
fn find(counts: &[u64], rank: u64) -> (usize, u64) {
    let mut before = 0;
    for (slot, &count) in counts.iter().enumerate() {
        if before + count > rank {
            return (slot, before);
        }
        before += count;
    }
    (counts.len().saturating_sub(1), before)
}

/// The lower median, exact: its bucket from the histogram, then passes over the files of that bucket's range, each
/// splitting it in 2^16 parts, until one size is left (one pass for a median under 128 MiB, four at most).
pub(super) fn median(scope: &Scope, sizes: &SizeHistogram, files: u64) -> u64 {
    let Some(mut rank) = files.checked_sub(1).map(|n| n / 2) else {
        return 0;
    };
    let (key, before) = find(&sizes.files, rank);
    rank -= before;
    let (mut low, mut width_bits) = bucket_range(key);
    let mut parts = Vec::new();
    while width_bits > 0 {
        let shift = width_bits.saturating_sub(PART_BITS);
        parts.clear();
        parts.resize(1 << (width_bits - shift), 0u64);
        let high = low + ((1u64 << width_bits) - 1);
        scope.files(|i| {
            let size = scope.tree.size[i];
            if (low..=high).contains(&size) {
                parts[((size - low) >> shift) as usize] += 1;
            }
        });
        let (part, before) = find(&parts, rank);
        rank -= before;
        low += (part as u64) << shift;
        width_bits = shift;
    }
    low
}

#[cfg(test)]
mod tests {
    use super::{BUCKETS, bucket_range, size_key};

    #[test]
    fn the_size_buckets_cover_every_size_once() {
        for size in [0, 1, 1023, 1024, 2047, 2048, 4095, (5 << 30) + 3, u64::MAX] {
            let (low, bits) = bucket_range(size_key(size));
            assert!(low <= size && size - low < (1u64 << bits).max(1), "{size}");
        }
        assert!(size_key(u64::MAX) < BUCKETS);
    }
}
