//! Splitting a pass over an array between the cores: the filter recompute's passes over every entry (card #55, at
//! most 150 ms on 14 million entries) are bound by memory reads, which one core alone cannot keep in flight.

use std::num::NonZero;

/// Below this many items a chunk is not worth a thread: a small tree runs on the caller's thread alone.
const MIN_CHUNK: usize = 1 << 16;

/// Runs `work` on `items` split into one contiguous chunk per core, each with the index of its first item, and returns
/// when every chunk is done.
pub(crate) fn in_chunks<T: Send>(items: &mut [T], work: impl Fn(usize, &mut [T]) + Sync) {
    let cores = std::thread::available_parallelism().map_or(1, NonZero::get);
    let chunk = items.len().div_ceil(cores).max(MIN_CHUNK);
    if items.len() <= chunk {
        work(0, items);
        return;
    }
    std::thread::scope(|scope| {
        for (k, part) in items.chunks_mut(chunk).enumerate() {
            let work = &work;
            scope.spawn(move || work(k * chunk, part));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{MIN_CHUNK, in_chunks};

    #[test]
    fn every_item_is_worked_once_with_its_own_index() {
        for len in [0, 3, MIN_CHUNK, 5 * MIN_CHUNK + 7] {
            let mut items = vec![usize::MAX; len];
            in_chunks(&mut items, |start, part| {
                for (k, item) in part.iter_mut().enumerate() {
                    *item = start + k;
                }
            });
            assert!(
                items.iter().enumerate().all(|(i, &item)| item == i),
                "{len} items"
            );
        }
    }
}
