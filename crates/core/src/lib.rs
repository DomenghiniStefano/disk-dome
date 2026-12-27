//! DiskDome's data model.
//!
//! The scanned tree is stored as one array per field (struct of arrays) with `u32` indices:
//! names in UTF-8 pages addressed by one global offset, children in one CSR array, no full paths
//! stored.
//! Scanners write into it; the interface, the treemap and the CLI read from it without copying.
//! See `docs/architecture.md` for the layout and the memory budget (~65 bytes per entry).
//!
//! A scanner fills the per-entry arrays (an entry's index is the scanner's own dense number, the
//! MFT record number for NTFS), then calls [`Tree::finish`], which links the children of every
//! folder and sums the folder totals bottom-up.

pub mod attr;
pub mod category;
mod filter;
mod filter_parse;
mod filtered;
mod finish;
pub mod flag;
mod names;
mod progress;
pub mod stats;
mod tree;

pub use category::{FileCategory, category_of};
pub use filter::{AttrState, Attribute, Filter, Inherited};
pub use filter_parse::{FilterError, FilterErrorKind, FilterKey, ParsedSearch, parse_search};
pub use filtered::FilteredTotals;
pub use finish::FinishStats;
pub use names::Names;
pub use progress::ScanProgress;
pub use stats::{Extension, ExtensionRow, Stats, Totals, stats};
pub use tree::{Entry, NONE, SECURITY_OTHER, Tree};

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
}
