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
mod name_query;
mod names;
mod parallel;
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
pub use calendar::civil_from_days;
pub use category::{FileCategory, category_of};
pub use derived::Derived;
pub use filter::{AttrState, Attribute, Filter, Inherited};
pub use filter_parse::{
    DAY, FilterError, FilterErrorKind, FilterKey, ParsedSearch, key_named as filter_key,
    parse_search, words as search_words,
};
pub use filter_suggest::{Suggestion, SuggestionKind, suggest};
pub use filter_written::amount as written_amount;
pub use filtered::{FilteredTotals, Passed};
pub use finish::FinishStats;
pub use name_query::{MatchMode, NameQuery, NameQueryError, NameQueryErrorKind};
pub use names::Names;
pub use progress::ScanProgress;
pub use side::{Keyed, LinkKind, LinkTarget, OwnerId, Packed, Side, VolumeFacts, is_sid, sid_len};
pub use stats::{Extension, ExtensionRow, Stats, Totals, stats};
pub use summary::{Summary, SummaryFolder};
pub use summary_compare::{Change, Comparison, MatchedBy, MovedFolder, compare};
pub use summary_file::SummaryError;
pub use summary_prune::{KEPT_LAST, to_prune};
pub use tree::{Entry, NONE, SECURITY_OTHER, SharedTree, Tree};

/// Builds small trees for the tests of every module.
#[cfg(test)]
pub(crate) mod testing {
    use super::{Entry, Tree, flag};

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
}
