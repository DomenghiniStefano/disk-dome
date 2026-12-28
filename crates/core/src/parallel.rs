//! Splitting a pass over an array between the cores: the filter recompute's passes over every entry (card #55, at
//! most 150 ms on 14 million entries) are bound by memory reads, which one core alone cannot keep in flight.

use std::num::NonZero;
use std::ops::Range;

/// Below this many items a chunk is not worth a thread: a small tree runs on the caller's thread alone.
const MIN_CHUNK: usize = 1 << 16;

/// How many of `len` items each core gets.
fn chunk_len(len: usize) -> usize {
    let cores = std::thread::available_parallelism().map_or(1, NonZero::get);
    len.div_ceil(cores).max(MIN_CHUNK)
}

/// Runs `work` on `items` split into one contiguous chunk per core, each with the index of its first item, and returns
/// when every chunk is done.
pub(crate) fn in_chunks<T: Send>(items: &mut [T], work: impl Fn(usize, &mut [T]) + Sync) {
    let chunk = chunk_len(items.len());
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

/// Runs `work` on `0..len` split into one contiguous range per core, and returns what each range gave, in order.
pub(crate) fn in_ranges<R: Send>(len: usize, work: impl Fn(Range<usize>) -> R + Sync) -> Vec<R> {
    let chunk = chunk_len(len);
    if len <= chunk {
        return vec![work(0..len)];
    }
    std::thread::scope(|scope| {
        let parts: Vec<_> = (0..len)
            .step_by(chunk)
            .map(|start| {
                let work = &work;
                scope.spawn(move || work(start..len.min(start + chunk)))
            })
            .collect();
        parts
            .into_iter()
            .map(|part| {
                part.join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::{MIN_CHUNK, in_chunks, in_ranges};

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

    #[test]
    fn the_ranges_cover_every_index_once_in_order() {
        for len in [0, 3, MIN_CHUNK, 5 * MIN_CHUNK + 7] {
            let ranges = in_ranges(len, |range| range);
            let mut next = 0;
            for range in ranges {
                assert_eq!(range.start, next, "{len} items");
                next = range.end;
            }
            assert_eq!(next, len);
        }
    }
}
