//! DiskDome's data model.
//!
//! The scanned tree is stored as one array per field (struct of arrays) with `u32` indices:
//! names in UTF-8 pages addressed by one global offset, children in one CSR array, no full paths
//! stored.
//! Scanners write into it; the interface, the treemap and the CLI read from it without copying.
//! See `docs/architecture.md` for the layout and the memory budget (~70 bytes per entry).
//!
//! A scanner fills the per-entry arrays (an entry's index is the scanner's own dense number, the
//! MFT record number for NTFS), then calls [`Tree::finish`], which links the children of every
//! folder and sums the folder totals bottom-up.

mod age;
pub mod attr;
mod calendar;
pub mod category;
pub mod changes;
pub mod cleanup;
mod derived;
mod edit;
mod filter;
mod filter_parse;
mod filter_suggest;
mod filter_written;
mod filtered;
mod finish;
pub mod flag;
mod local_day;
mod name_query;
mod names;
mod parallel;
pub mod paths;
mod progress;
pub mod protected;
mod side;
pub mod stats;
mod summary;
mod summary_compare;
mod summary_file;
mod summary_prune;
mod tree;
pub mod views;

pub use age::{AGE_EDGES_DAYS, AGES, age_bucket};
pub use calendar::{DAY, civil_from_days};
pub use category::{FileCategory, category_of};
pub use derived::Derived;
pub use edit::{Arrived, Clusters, Replaced, Returning, file_name};
pub use filter::{AttrState, Attribute, Filter, Inherited};
pub use filter_parse::{
    FilterError, FilterErrorKind, FilterKey, ParsedSearch, key_named as filter_key, parse_search,
    words as search_words,
};
pub use filter_suggest::{Suggestion, SuggestionKind, suggest};
pub use filter_written::amount as written_amount;
pub use filtered::{FilteredTotals, Passed};
pub use finish::FinishStats;
pub use local_day::{LocalDays, OffsetAt, day_start, local_day};
pub use name_query::{Case, MatchMode, NameQuery, NameQueryError, NameQueryErrorKind};
pub use names::Names;
pub use progress::ScanProgress;
pub use side::{Keyed, LinkKind, LinkTarget, OwnerId, Packed, Side, VolumeFacts, is_sid, sid_len};
pub use stats::{Extension, ExtensionRow, Stats, Totals, stats};
pub use summary::{Summary, SummaryFolder};
pub use summary_compare::{Change, Comparison, MatchedBy, MovedFolder, compare};
pub use summary_file::SummaryError;
pub use summary_prune::{KEPT_LAST, to_prune};
pub use tree::{
    DEFAULT_CLUSTER_SIZE, Entry, EntrySlots, NONE, SECURITY_OTHER, SharedTree, Tree, clusters,
};

/// The binary size units in bytes, the steps of 1024 File Explorer labels KB, MB and GB.
pub const KIB: u64 = 1 << 10;
pub const MIB: u64 = KIB << 10;
pub const GIB: u64 = MIB << 10;

/// Builds small trees for the tests of every module.
#[cfg(test)]
pub(crate) mod testing {
    use super::{Case, DAY, Entry, Filter, MatchMode, NameQuery, Tree, flag};

    /// Days since 1970-01-01: 2026-03-29 and 2026-10-25, when Rome moves to summer time and back at 01:00 UTC, and
    /// 2026-11-24.
    pub const MAR_29_2026: i64 = 20_541;
    pub const OCT_25_2026: i64 = 20_751;
    pub const NOV_24_2026: i64 = 20_781;

    /// 2026-12-27 00:00 UTC, the «now» of the tests.
    pub const NOW: u32 = 1_798_329_600;

    /// UTC: no offset.
    pub fn utc(_: i64) -> i32 {
        0
    }

    /// Rome in 2026: +2 h from 29 March, 01:00 UTC, to 25 October, 01:00 UTC; +1 h before and after.
    pub fn rome(moment: i64) -> i32 {
        let change = |day: i64| day * i64::from(DAY) + 3600;
        if (change(MAR_29_2026)..change(OCT_25_2026)).contains(&moment) {
            7200
        } else {
            3600
        }
    }

    /// Adds an entry named `name` under `parent`, `size` bytes and as many clusters.
    pub fn add(tree: &mut Tree, name: &str, parent: u32, size: u64, dir: bool) -> u32 {
        let off = tree.names.push(name.as_bytes());
        let flags = flag::PRESENT | if dir { flag::DIR } else { 0 };
        tree.push(Entry {
            name_off: off,
            name_len: name.len() as u16,
            parent,
            size,
            alloc: size as u32,
            flags,
            ..Entry::default()
        })
    }

    /// A finished root holding one file more than the extension numbers have room for, each with its own extension
    /// (`f.e0`, `f.e1`… in hex), 1 byte each; returns the files in order.
    pub fn every_file_its_own_extension() -> (Tree, Vec<u32>) {
        let mut tree = Tree::default();
        let root = add(&mut tree, ".", 0, 0, true);
        let files = (0..=u32::from(crate::derived::OVERFLOW))
            .map(|n| add(&mut tree, &format!("f.e{n:x}"), root, 1, false))
            .collect();
        tree.finish(root);
        (tree, files)
    }

    /// The search field's words, case ignored.
    pub fn words(text: &str) -> NameQuery {
        NameQuery::new(text, MatchMode::Words, Case::Ignore).expect("words always compile")
    }

    /// A filter that only searches the names for [`words`].
    pub fn named(text: &str) -> Filter {
        Filter {
            name: Some(words(text)),
            ..Filter::default()
        }
    }

    /// A small seeded generator (xorshift64*): the same sequence on every run, no dependency.
    pub struct Rng(pub u64);

    impl Rng {
        pub fn next(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }

        pub fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }

        pub fn chance(&mut self) -> bool {
            self.next() & 1 == 0
        }

        /// Up to three items of `from`, repeats allowed.
        pub fn some<T: Clone>(&mut self, from: &[T]) -> Vec<T> {
            (0..self.below(4))
                .map(|_| from[self.below(from.len())].clone())
                .collect()
        }
    }
}
