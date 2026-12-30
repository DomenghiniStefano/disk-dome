//! Totals per extension and per category over a scanned tree (`docs/slint.md` › Colour, the side panel
//! `crates/ui/ui/file-types-panel.slint`, § 4.8 the saved summaries). One pass over the arrays in order (the cache
//! follows it), adding each file to its extension's row by the number the tree gave it once (`Tree::extension_ids`):
//! no name is read again, and no hash map is needed but for the rare extensions beyond the numbers' room.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use crate::category::{FileCategory, category_of_extension, is_system_name};
use crate::{Tree, flag};

/// How many file categories there are: the length of every array indexed by `FileCategory as usize`.
pub const CATEGORIES: usize = FileCategory::ALL.len();

/// The longest extension kept as its own row; a longer one counts as no extension.
pub const MAX_EXTENSION: usize = 16;

/// A lower-case extension, without the dot; empty for a file without one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Extension {
    bytes: [u8; MAX_EXTENSION],
    len: u8,
}

impl Extension {
    /// The extension of a file called `name`, lower-cased (empty: none, or longer than [`MAX_EXTENSION`]).
    pub fn of(name: &str) -> Self {
        Self::of_bytes(name.as_bytes())
    }

    /// As [`Extension::of`], on the name's bytes.
    pub fn of_bytes(name: &[u8]) -> Self {
        let mut out = Self::default();
        let Some(dot) = name.iter().rposition(|&b| b == b'.') else {
            return out;
        };
        let ext = &name[dot + 1..];
        if ext.len() > MAX_EXTENSION {
            return out;
        }
        for (to, from) in out.bytes.iter_mut().zip(ext) {
            *to = from.to_ascii_lowercase();
        }
        out.len = ext.len() as u8;
        out
    }

    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..usize::from(self.len)]).unwrap_or("")
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

/// What a group of files adds up to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Totals {
    pub files: u64,
    /// Logical size, bytes.
    pub size: u64,
    /// Size on disk, bytes.
    pub alloc: u64,
}

impl Totals {
    pub(crate) fn add(&mut self, size: u64, alloc: u64) {
        self.files += 1;
        self.size += size;
        self.alloc += alloc;
    }

    pub(crate) fn merge(&mut self, other: Totals) {
        self.files += other.files;
        self.size += other.size;
        self.alloc += other.alloc;
    }
}

/// One extension's row: its totals and its category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtensionRow {
    pub extension: Extension,
    pub category: FileCategory,
    pub totals: Totals,
}

/// The totals of a tree.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Stats {
    /// One row per extension, the largest on disk first (ties by name).
    pub extensions: Vec<ExtensionRow>,
    /// Indexed by `FileCategory as usize`, in [`FileCategory::ALL`]'s order.
    pub categories: [Totals; CATEGORIES],
}

impl Stats {
    pub fn category(&self, category: FileCategory) -> Totals {
        self.categories[category as usize]
    }
}

/// FNV-1a: the keys are a few bytes, and SipHash's defence against crafted keys is not needed for extensions.
#[derive(Default)]
pub(crate) struct Fnv(u64);

impl Hasher for Fnv {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        const PRIME: u64 = 0x0100_0000_01b3;
        const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
        let mut hash = if self.0 == 0 { OFFSET } else { self.0 };
        for &b in bytes {
            hash = (hash ^ u64::from(b)).wrapping_mul(PRIME);
        }
        self.0 = hash;
    }
}

/// What a file is counted by: its extension and its category.
pub(crate) type Key = (Extension, FileCategory);

/// A file's extension and category from its name's bytes: the names that win over their extension first.
pub(crate) fn classify(name: &[u8]) -> Key {
    let extension = Extension::of_bytes(name);
    let category = if is_system_name(name) {
        FileCategory::System
    } else {
        category_of_extension(&extension.bytes[..usize::from(extension.len)])
    };
    (extension, category)
}

/// Sums every linked file of `tree` (after [`Tree::finish`]) by extension and by category. A folder counts nothing:
/// its colour is its files'. An extra hard link counts as a file with no size on disk, as in the tree.
pub fn stats(tree: &Tree) -> Stats {
    stats_where(tree, |_| true)
}

/// As [`stats`], over the files `keep` accepts by index (the files a filter lets through, `FilteredTotals::stats`).
pub(crate) fn stats_where(tree: &Tree, keep: impl Fn(usize) -> bool) -> Stats {
    let numbers = tree.extension_ids();
    let mut by_number = vec![Totals::default(); numbers.keys.len()];
    let mut beyond: HashMap<Key, Totals, BuildHasherDefault<Fnv>> = HashMap::default();
    let cluster = u64::from(tree.cluster_size);
    for (i, &flags) in tree.flags.iter().enumerate() {
        if flags & flag::LINKED == 0 || flags & flag::DIR != 0 || !keep(i) {
            continue;
        }
        let totals = match by_number.get_mut(usize::from(numbers.ids[i])) {
            Some(totals) => totals,
            None => beyond.entry(numbers.of(tree, i)).or_default(),
        };
        totals.add(tree.size[i], u64::from(tree.alloc[i]) * cluster);
    }
    let mut rows: Vec<ExtensionRow> = numbers
        .keys
        .iter()
        .copied()
        .zip(by_number)
        .chain(beyond)
        .filter(|(_, totals)| totals.files != 0)
        .map(|((extension, category), totals)| ExtensionRow {
            extension,
            category,
            totals,
        })
        .collect();
    let mut categories = [Totals::default(); CATEGORIES];
    for row in &rows {
        categories[row.category as usize].merge(row.totals);
    }
    rows.sort_by(|a, b| {
        b.totals
            .alloc
            .cmp(&a.totals.alloc)
            .then_with(|| a.extension.as_str().cmp(b.extension.as_str()))
            .then_with(|| a.category.cmp(&b.category))
    });
    Stats {
        extensions: rows,
        categories,
    }
}

#[cfg(test)]
mod tests {
    use super::{Extension, MAX_EXTENSION, stats};
    use crate::category::FileCategory;
    use crate::testing::{add, every_file_its_own_extension};
    use crate::{Tree, flag};

    /// A cluster as NTFS usually has it: sizes on disk are the clusters times this.
    const CLUSTER: u32 = 4096;

    #[test]
    fn extensions_are_lower_case_and_bounded() {
        assert_eq!(Extension::of("Movie.MKV").as_str(), "mkv");
        assert_eq!(Extension::of("a.tar.gz").as_str(), "gz");
        assert!(Extension::of("README").is_empty());
        assert!(Extension::of("x.").is_empty());
        let long = format!("x.{}", "e".repeat(MAX_EXTENSION + 1));
        assert!(Extension::of(&long).is_empty(), "longer than the key");
    }

    #[test]
    fn files_add_up_by_extension_and_category() {
        let mut t = Tree {
            cluster_size: CLUSTER,
            ..Tree::default()
        };
        let root = add(&mut t, ".", 0, 0, true);
        let videos = add(&mut t, "Videos", root, 0, true);
        add(&mut t, "a.mp4", videos, 100, false);
        add(&mut t, "B.MP4", videos, 50, false);
        add(&mut t, "c.mkv", videos, 30, false);
        add(&mut t, "notes.txt", root, 5, false);
        add(&mut t, "pagefile.sys", root, 400, false);
        add(&mut t, "driver.sys", root, 2, false);
        add(&mut t, "orphan.mp4", 99, 1000, false);
        t.finish(root);

        let s = stats(&t);
        let rows: Vec<(&str, FileCategory, u64, u64)> = s
            .extensions
            .iter()
            .map(|r| {
                (
                    r.extension.as_str(),
                    r.category,
                    r.totals.files,
                    r.totals.size,
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("sys", FileCategory::System, 1, 400),
                ("mp4", FileCategory::Video, 2, 150),
                ("mkv", FileCategory::Video, 1, 30),
                ("txt", FileCategory::Document, 1, 5),
                ("sys", FileCategory::App, 1, 2),
            ],
            "largest first; the page file is System, another .sys a program; the orphan is not counted"
        );
        assert_eq!(s.category(FileCategory::Video).size, 180);
        assert_eq!(s.category(FileCategory::Video).files, 3);
        assert_eq!(
            s.category(FileCategory::Other).files,
            0,
            "folders count nothing"
        );
        let total: u64 = s.categories.iter().map(|c| c.size).sum();
        assert_eq!(
            total, t.size[root as usize],
            "the categories add up to the drive"
        );
    }

    #[test]
    fn an_extra_hard_link_has_no_size_on_disk() {
        let mut t = Tree {
            cluster_size: CLUSTER,
            ..Tree::default()
        };
        let root = add(&mut t, ".", 0, 0, true);
        add(&mut t, "a.dll", root, 8, false);
        let link = add(&mut t, "b.dll", root, 8, false);
        t.flags[link as usize] |= flag::EXTRA_LINK;
        t.alloc[link as usize] = 0;
        t.finish(root);
        let app = stats(&t).category(FileCategory::App);
        assert_eq!((app.files, app.size), (2, 16));
        assert_eq!(
            app.alloc,
            8 * u64::from(t.cluster_size),
            "the clusters counted once"
        );
    }

    #[test]
    fn extensions_beyond_the_numbers_keep_their_own_row() {
        let (t, _) = every_file_its_own_extension();
        let s = stats(&t);
        let distinct = t.len() - 1;
        assert_eq!(s.extensions.len(), distinct, "one row per extension");
        assert!(s.extensions.iter().any(|r| r.extension.as_str() == "effff"));
        assert_eq!(s.category(FileCategory::Other).files, distinct as u64);
    }
}
