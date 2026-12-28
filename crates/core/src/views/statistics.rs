//! The Statistics section's numbers (`docs/screens.md` § 4.6: Content, Sizes with the Concentration curve of § 4.7,
//! Space on disk, Attributes, Links, Names and paths), from the tree's own arrays: one pass for the counts, one for the
//! sizes and the key point, one or more for the exact median, two over the names. Over the whole drive the passes but
//! the median's are split between the cores ([`Scope::in_parts`]), each part's numbers merged in index order, so the
//! first entry found stays the one kept. The sizes are never copied: a histogram of 56 320 buckets stands for them.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::derived::ExtensionIds;
use crate::filter::own_name;
use crate::stats::Fnv;
use crate::views::Scope;
use crate::{Attribute, Extension, Filter, FilteredTotals, Inherited, Totals, Tree, attr, flag};

/// Where the six size bands end (under 4 KB, 4–64 KB, 64 KB–1 MB, 1–100 MB, 100 MB–1 GB, over 1 GB), in bytes as File
/// Explorer counts them (by 1024); a size on an edge is in the upper band.
pub const BAND_EDGES: [u64; 5] = [4 << 10, 64 << 10, 1 << 20, 100 << 20, 1 << 30];
/// A path of this many UTF-16 units or more is past Windows' `MAX_PATH` (260 with its closing NUL): File Explorer may
/// fail on it, as `diskdome_platform::file_ops` says for the Recycle Bin.
pub const LONG_PATH: u32 = 260;

/// The drive's `C:` in a path, for a root scanned from the `$MFT` (named `.`).
const DRIVE_PREFIX: u16 = 2;
/// The name hash's buckets for the most common name: 2^20 counters, 4 MB.
const NAME_BUCKET_BITS: u32 = 20;
/// The fullest name buckets whose names are counted exactly.
const NAME_CANDIDATES: usize = 64;
/// Each pass refining the median splits its range in 2^16 parts.
const PART_BITS: u32 = 16;
/// Every letter of these blocks is Latin: Basic Latin to Latin Extended-B, Latin Extended Additional, C, D, E, and the
/// full-width Latin letters.
const LATIN: [(char, char); 6] = [
    ('\u{0000}', '\u{024F}'),
    ('\u{1E00}', '\u{1EFF}'),
    ('\u{2C60}', '\u{2C7F}'),
    ('\u{A720}', '\u{A7FF}'),
    ('\u{AB30}', '\u{AB6F}'),
    ('\u{FF21}', '\u{FF5A}'),
];

/// Every number of the Statistics section.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Statistics {
    pub content: Content,
    /// Per size band ([`BAND_EDGES`]): how many files, and their logical bytes.
    pub bands: [(u64, u64); 6],
    /// The Concentration curve: from the largest files down, at the end of each doubling of size, the share of the
    /// files so far and the share of the bytes they hold, both 0 to 1.
    pub concentration: Vec<(f32, f32)>,
    /// The files at least as large as the mean, as shares of the files and of the bytes: where the curve is farthest
    /// above the diagonal, the card's «4 % of the files hold 78 % of the space».
    pub key_point: (f32, f32),
    pub space: Space,
    pub attributes: Attributes,
    pub links: Links,
    pub names: NamesAndPaths,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Content {
    pub files: u64,
    pub folders: u64,
    pub mean_size: u64,
    /// The lower median, exact: the size of file number (files − 1) / 2 from the smallest.
    pub median_size: u64,
    pub empty_files: u64,
    /// Folders with nothing inside.
    pub empty_folders: u64,
    /// The folder holding the most files of its own (its folders' not counted), and how many.
    pub most_files: Option<(u32, u64)>,
    /// Distinct extensions, case ignored.
    pub extensions: u64,
    pub without_extension: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Space {
    /// Logical bytes of the files.
    pub size: u64,
    /// Bytes really allocated.
    pub allocated: u64,
    /// Allocated minus size, over the files that take more than their size (every file takes whole clusters).
    pub lost_to_rounding: u64,
    /// Size minus allocated, over the files compressed by NTFS.
    pub saved_by_compression: u64,
    /// Sparse files: what they declare (size) and what they take (alloc).
    pub sparse: Totals,
    /// The second and later names of hard-linked files: what they show, taking no space (their clusters are counted on
    /// the first name), so what a tool counting every name would add.
    pub extra_links: Totals,
    /// OneDrive online-only files: what they declare, taking no space here.
    pub online_only: Totals,
}

/// The files with each attribute, as the `attr:` filter reads it: hidden, system and compressed also from a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Attributes {
    pub hidden: Totals,
    pub system: Totals,
    pub compressed: Totals,
    pub encrypted: Totals,
    pub read_only: Totals,
    pub temporary: Totals,
}

/// What the attributes say of links. Telling symbolic links, junctions and app aliases apart, and the alternate data
/// streams, need the reparse tags and the named streams, which the tree does not keep.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Links {
    /// Files and folders that are reparse points (`attr:link`).
    pub reparse_points: u64,
    /// Of them, OneDrive's (cloud files, pinned, unpinned or online only).
    pub cloud: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NamesAndPaths {
    /// The entry with the longest path, and its length in UTF-16 units as Windows counts it (`C:\…`).
    pub longest_path: Option<(u32, u32)>,
    /// Files whose path is [`LONG_PATH`] units or longer.
    pub long_paths: u64,
    /// One of the deepest folders, and its depth (a folder of the drive's root is 1).
    pub deepest_folder: Option<(u32, u32)>,
    /// Files whose name holds a letter of a script other than Latin.
    pub non_latin: u64,
    /// A file with the most common file name (case ignored), and how many files have it.
    pub most_common_name: Option<(u32, u64)>,
}

/// Every number of the Statistics section for the entries below `root` that pass `filtered`.
pub fn statistics(tree: &Tree, root: u32, filtered: Option<&FilteredTotals>) -> Statistics {
    let scope = Scope::new(tree, root, filtered);
    let mut tally = Tally::count(&scope);
    let (files, bytes) = (tally.content.files, tally.space.size);
    tally.content.mean_size = bytes.checked_div(files).unwrap_or(0);
    let sizes = SizeHistogram::count(&scope, tally.content.mean_size);
    tally.content.median_size = median(&scope, &sizes, files);
    let (big, big_bytes) = sizes.from_mean;
    Statistics {
        content: tally.content,
        bands: tally.bands,
        concentration: sizes.concentration(files, bytes),
        key_point: (share(big, files), share(big_bytes, bytes)),
        space: tally.space,
        attributes: tally.attributes,
        links: tally.links,
        names: names_and_paths(&scope),
    }
}

/// What the first pass adds up.
struct Tally {
    content: Content,
    bands: [(u64, u64); 6],
    space: Space,
    attributes: Attributes,
    links: Links,
    /// Per row of the extension table, whether a file counted has it.
    seen: Vec<bool>,
    /// The extensions of the files counted beyond the table.
    beyond: HashSet<Extension>,
}

impl Tally {
    fn new(rows: usize) -> Self {
        Tally {
            content: Content::default(),
            bands: [(0, 0); 6],
            space: Space::default(),
            attributes: Attributes::default(),
            links: Links::default(),
            seen: vec![false; rows],
            beyond: HashSet::new(),
        }
    }

    fn count(scope: &Scope) -> Self {
        let tree = scope.tree;
        let numbers = tree.extension_ids();
        // What each folder passes down, as the filters read it: 1 byte per entry, dropped before the names' pass.
        let mut inherited = Inherited::default();
        inherited.compute(tree, &Filter::default());
        let mut t = scope
            .in_parts(|part| Tally::count_part(part, &inherited, numbers))
            .into_iter()
            .reduce(Tally::merge)
            .unwrap_or_else(|| Tally::new(numbers.keys.len()));
        let distinct: HashSet<Extension> = numbers
            .keys
            .iter()
            .zip(&t.seen)
            .filter(|&(_, &seen)| seen)
            .map(|(&(extension, _), _)| extension)
            .chain(t.beyond.iter().copied())
            .filter(|extension| !extension.is_empty())
            .collect();
        t.content.extensions = distinct.len() as u64;
        t
    }

    fn count_part(scope: &Scope, inherited: &Inherited, numbers: &ExtensionIds) -> Self {
        let tree = scope.tree;
        let cluster = u64::from(tree.cluster_size);
        let mut t = Tally::new(numbers.keys.len());
        let cloud = attr::PINNED | attr::UNPINNED | attr::RECALL_ON_DATA_ACCESS;
        scope.entries(|i| {
            let held = |a: Attribute| inherited.holds(tree, i, a);
            if held(Attribute::Link) {
                t.links.reparse_points += 1;
                t.links.cloud += u64::from(tree.attrs[i] & cloud != 0);
            }
            if tree.is_dir(i as u32) {
                t.folder(scope, i as u32);
                return;
            }
            let (size, alloc) = (tree.size[i], u64::from(tree.alloc[i]) * cluster);
            let c = &mut t.content;
            c.files += 1;
            c.empty_files += u64::from(size == 0);
            let extension = match t.seen.get_mut(usize::from(numbers.ids[i])) {
                Some(seen) => {
                    *seen = true;
                    numbers.keys[usize::from(numbers.ids[i])].0
                }
                None => {
                    let (extension, _) = numbers.of(tree, i);
                    t.beyond.insert(extension);
                    extension
                }
            };
            c.without_extension += u64::from(extension.is_empty());
            let band = &mut t.bands[BAND_EDGES.partition_point(|&edge| edge <= size)];
            band.0 += 1;
            band.1 += size;
            let s = &mut t.space;
            s.size += size;
            s.allocated += alloc;
            s.lost_to_rounding += alloc.saturating_sub(size);
            if tree.attrs[i] & attr::COMPRESSED != 0 {
                s.saved_by_compression += size.saturating_sub(alloc);
            }
            for (attribute, totals) in [
                (Attribute::Sparse, &mut s.sparse),
                (Attribute::Online, &mut s.online_only),
                (Attribute::Hidden, &mut t.attributes.hidden),
                (Attribute::System, &mut t.attributes.system),
                (Attribute::Compressed, &mut t.attributes.compressed),
                (Attribute::Encrypted, &mut t.attributes.encrypted),
                (Attribute::ReadOnly, &mut t.attributes.read_only),
                (Attribute::Temporary, &mut t.attributes.temporary),
            ] {
                if held(attribute) {
                    totals.add(size, alloc);
                }
            }
            if tree.flags[i] & flag::EXTRA_LINK != 0 {
                s.extra_links.add(size, alloc);
            }
        });
        t
    }

    /// Adds the numbers of `later`, a part of the scope that comes after this one.
    fn merge(mut self, later: Tally) -> Self {
        let (c, l) = (&mut self.content, later.content);
        c.files += l.files;
        c.folders += l.folders;
        c.empty_files += l.empty_files;
        c.empty_folders += l.empty_folders;
        c.without_extension += l.without_extension;
        keep_first_largest(&mut c.most_files, l.most_files);
        for (band, l) in self.bands.iter_mut().zip(later.bands) {
            band.0 += l.0;
            band.1 += l.1;
        }
        let (s, l) = (&mut self.space, later.space);
        s.size += l.size;
        s.allocated += l.allocated;
        s.lost_to_rounding += l.lost_to_rounding;
        s.saved_by_compression += l.saved_by_compression;
        s.sparse.merge(l.sparse);
        s.extra_links.merge(l.extra_links);
        s.online_only.merge(l.online_only);
        let (a, l) = (&mut self.attributes, later.attributes);
        a.hidden.merge(l.hidden);
        a.system.merge(l.system);
        a.compressed.merge(l.compressed);
        a.encrypted.merge(l.encrypted);
        a.read_only.merge(l.read_only);
        a.temporary.merge(l.temporary);
        self.links.reparse_points += later.links.reparse_points;
        self.links.cloud += later.links.cloud;
        for (seen, l) in self.seen.iter_mut().zip(later.seen) {
            *seen |= l;
        }
        self.beyond.extend(later.beyond);
        self
    }

    fn folder(&mut self, scope: &Scope, folder: u32) {
        let tree = scope.tree;
        let c = &mut self.content;
        c.folders += 1;
        let children = tree.children(folder);
        c.empty_folders += u64::from(children.is_empty());
        let own = children
            .iter()
            .filter(|&&child| !tree.is_dir(child) && scope.passes(child as usize))
            .count() as u64;
        if own > 0 {
            keep_first_largest(&mut c.most_files, Some((folder, own)));
        }
    }
}

/// Keeps in `kept` the entry with the largest value, the first found on a tie: `found` comes after it.
fn keep_first_largest<T: PartialOrd>(kept: &mut Option<(u32, T)>, found: Option<(u32, T)>) {
    if let Some((_, value)) = &found
        && kept.as_ref().is_none_or(|(_, largest)| value > largest)
    {
        *kept = found;
    }
}

/// Every file size counted in a bucket: exact below 1 KiB, then 1 024 buckets per doubling, so a bucket spans under
/// 0.1 % of its sizes. The files and their bytes per bucket, 56 320 of each.
struct SizeHistogram {
    files: Vec<u64>,
    bytes: Vec<u64>,
    /// The files at least as large as the mean, and their bytes: the key point.
    from_mean: (u64, u64),
}

/// Buckets below 1 KiB, one per size, then per doubling (11 to 64 significant bits).
const STEPS: usize = 1024;
const BUCKETS: usize = STEPS * 55;

impl SizeHistogram {
    fn new() -> Self {
        Self {
            files: vec![0; BUCKETS],
            bytes: vec![0; BUCKETS],
            from_mean: (0, 0),
        }
    }

    /// Every file of the scope, with `mean` the files' mean size.
    fn count(scope: &Scope, mean: u64) -> Self {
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

    fn concentration(&self, files: u64, bytes: u64) -> Vec<(f32, f32)> {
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

fn share(part: u64, whole: u64) -> f32 {
    if whole == 0 {
        0.0
    } else {
        (part as f64 / whole as f64) as f32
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
fn median(scope: &Scope, sizes: &SizeHistogram, files: u64) -> u64 {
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

fn names_and_paths(scope: &Scope) -> NamesAndPaths {
    let tree = scope.tree;
    let folder_lengths = FolderLengths::new(tree);
    // Shared by the parts; a bucket cannot overflow, as it counts fewer files than the tree's `u32` indices.
    let counts: Vec<AtomicU32> = (0..1 << NAME_BUCKET_BITS)
        .map(|_| AtomicU32::new(0))
        .collect();
    let mut out = scope
        .in_parts(|part| {
            let mut out = NamesAndPaths::default();
            part.entries(|i| {
                let name = own_name(tree, i);
                let length =
                    u32::from(folder_lengths.of(tree.parent[i] as usize)) + 1 + utf16_len(name);
                keep_first_largest(&mut out.longest_path, Some((i as u32, length)));
                if tree.is_dir(i as u32) {
                    return;
                }
                out.long_paths += u64::from(length >= LONG_PATH);
                out.non_latin += u64::from(non_latin(name));
                counts[name_bucket(name_hash(name))].fetch_add(1, Ordering::Relaxed);
            });
            out
        })
        .into_iter()
        .reduce(|mut out, later| {
            keep_first_largest(&mut out.longest_path, later.longest_path);
            out.long_paths += later.long_paths;
            out.non_latin += later.non_latin;
            out
        })
        .unwrap_or_default();
    drop(folder_lengths);
    out.deepest_folder = deepest_folder(scope);
    out.most_common_name = most_common_name(scope, &counts);
    out
}

/// Each folder's path length in UTF-16 units (`C:\Users\stefa` is 14), saturating, kept for the folders only: a
/// folder's slot is how many folders come before it, counted on a bitmap of the folders. 1.5 bits per entry and 2
/// bytes per folder, where 2 bytes per entry were 28 MB on 14 million entries, more than the views' memory allows.
struct FolderLengths {
    /// Bit `i % 64` of word `i / 64`: entry `i` is in the folders' order.
    folders: Vec<u64>,
    /// Per word, the folders in the words before it.
    before: Vec<u32>,
    lengths: Vec<u16>,
}

impl FolderLengths {
    /// The folders' own names first, read in index order, then each added to its parent's path down their
    /// breadth-first order.
    fn new(tree: &Tree) -> Self {
        let order = tree.folder_order();
        let mut folders = vec![0u64; tree.len().div_ceil(64)];
        for &folder in order {
            folders[folder as usize / 64] |= 1 << (folder % 64);
        }
        let mut before = Vec::with_capacity(folders.len());
        let mut lengths = Vec::with_capacity(order.len());
        for (word, &bits) in folders.iter().enumerate() {
            before.push(lengths.len() as u32);
            let mut rest = bits;
            while rest != 0 {
                let f = word * 64 + rest.trailing_zeros() as usize;
                rest &= rest - 1;
                lengths.push(u16::try_from(1 + utf16_len(own_name(tree, f))).unwrap_or(u16::MAX));
            }
        }
        let mut out = Self {
            folders,
            before,
            lengths,
        };
        let root = tree.root as usize;
        let Some(slot) = out.slot(root) else {
            return out;
        };
        let name = own_name(tree, root);
        // A folder scanned by the walk is named by its path (`C:\`, `D:\Games`), its closing separator dropped.
        let end = name
            .iter()
            .rposition(|&b| b != b'\\' && b != b'/')
            .map_or(0, |last| last + 1);
        out.lengths[slot] = if name == b"." {
            DRIVE_PREFIX
        } else {
            u16::try_from(utf16_len(&name[..end])).unwrap_or(u16::MAX)
        };
        for &folder in order.iter().filter(|&&folder| folder != tree.root) {
            let f = folder as usize;
            if let Some(slot) = out.slot(f) {
                out.lengths[slot] = out
                    .of(tree.parent[f] as usize)
                    .saturating_add(out.lengths[slot]);
            }
        }
        out
    }

    /// Entry `i`'s slot, if it is a folder of the order.
    fn slot(&self, i: usize) -> Option<usize> {
        let (word, bit) = (i / 64, i % 64);
        let bits = *self.folders.get(word)?;
        (bits >> bit & 1 != 0)
            .then(|| self.before[word] as usize + (bits & ((1 << bit) - 1)).count_ones() as usize)
    }

    /// The path length of folder `i`; 0 for any other entry.
    fn of(&self, i: usize) -> u16 {
        self.slot(i).map_or(0, |slot| self.lengths[slot])
    }
}

fn utf16_len(name: &[u8]) -> u32 {
    if name.is_ascii() {
        return name.len() as u32;
    }
    std::str::from_utf8(name).map_or(name.len() as u32, |s| {
        s.chars().map(|c| c.len_utf16() as u32).sum()
    })
}

fn non_latin(name: &[u8]) -> bool {
    !name.is_ascii()
        && std::str::from_utf8(name).is_ok_and(|s| {
            s.chars().any(|c| {
                c.is_alphabetic() && !LATIN.iter().any(|&(from, to)| (from..=to).contains(&c))
            })
        })
}

/// The deepest folder the scope counts: the folders' order is breadth-first, so the last one counted is one of the
/// deepest. shortcut: a folder an edit added since the order was built sits last whatever its depth; exact again after
/// the next scan.
fn deepest_folder(scope: &Scope) -> Option<(u32, u32)> {
    let tree = scope.tree;
    let folder = tree.folder_order().iter().rev().copied().find(|&f| {
        f != scope.root
            && tree.flags[f as usize] & flag::LINKED != 0
            && scope.passes(f as usize)
            && scope.holds(f)
    })?;
    let mut depth = 0;
    let mut node = folder;
    while node != tree.root && depth < tree.len() as u32 {
        depth += 1;
        node = tree.parent[node as usize];
    }
    Some((folder, depth))
}

/// The most common file name, from the buckets the first pass counted: the names of the [`NAME_CANDIDATES`] fullest
/// buckets are counted exactly in a second pass, by their whole 64-bit hash. shortcut: exact unless the fullest buckets
/// all hold more files than the most common name has, which needs millions of distinct names sharing buckets.
fn most_common_name(scope: &Scope, counts: &[AtomicU32]) -> Option<(u32, u64)> {
    let mut fullest = BinaryHeap::new();
    for (bucket, count) in counts
        .iter()
        .map(|count| count.load(Ordering::Relaxed))
        .enumerate()
    {
        if count > 0 {
            fullest.push(Reverse((count, bucket)));
            if fullest.len() > NAME_CANDIDATES {
                fullest.pop();
            }
        }
    }
    // The counts become the marks of the candidate buckets.
    for count in counts {
        count.store(0, Ordering::Relaxed);
    }
    for Reverse((_, bucket)) in fullest {
        counts[bucket].store(1, Ordering::Relaxed);
    }
    let tree = scope.tree;
    scope
        .in_parts(|part| {
            let mut exact: NameCounts = HashMap::default();
            part.files(|i| {
                let hash = name_hash(own_name(tree, i));
                if counts[name_bucket(hash)].load(Ordering::Relaxed) != 0 {
                    exact.entry(hash).or_insert((i as u32, 0)).1 += 1;
                }
            });
            exact
        })
        .into_iter()
        .reduce(|mut exact, later| {
            // The entry first found keeps its name's place: the earlier part's.
            for (hash, (entry, count)) in later {
                exact.entry(hash).or_insert((entry, 0)).1 += count;
            }
            exact
        })?
        .into_values()
        .max_by_key(|&(entry, count)| (count, Reverse(entry)))
}

/// Per name hash, the first file found with it and how many have it.
type NameCounts = HashMap<u64, (u32, u64), BuildHasherDefault<Fnv>>;

/// FNV-1a of the name with ASCII lower-cased: Windows ignores case.
fn name_hash(name: &[u8]) -> u64 {
    let mut hasher = Fnv::default();
    for &b in name {
        hasher.write_u8(b.to_ascii_lowercase());
    }
    hasher.finish()
}

fn name_bucket(hash: u64) -> usize {
    (hash >> (64 - NAME_BUCKET_BITS)) as usize
}

#[cfg(test)]
mod tests {
    use super::{BAND_EDGES, LONG_PATH, bucket_range, size_key, statistics};
    use crate::testing::add;
    use crate::{Filter, FilteredTotals, Tree, attr, flag};

    const GIB: u64 = 1 << 30;

    fn tree() -> (Tree, u32) {
        let mut t = Tree {
            cluster_size: 1,
            ..Tree::default()
        };
        let root = add(&mut t, ".", 0, 0, true);
        (t, root)
    }

    #[test]
    fn content_counts_files_folders_and_extensions() {
        let (mut t, root) = tree();
        let docs = add(&mut t, "Docs", root, 0, true);
        for (name, size) in [("a.TXT", 10), ("b.txt", 30), ("c", 0), ("d.pdf", 20)] {
            add(&mut t, name, docs, size, false);
        }
        add(&mut t, "Empty", root, 0, true);
        add(&mut t, "pagefile.sys", root, 50, false);
        add(&mut t, "driver.sys", root, 40, false);
        t.finish(root);
        let c = statistics(&t, root, None).content;
        assert_eq!((c.files, c.folders), (6, 2));
        assert_eq!(c.mean_size, 150 / 6);
        assert_eq!(
            c.median_size, 20,
            "sizes 0 10 20 30 40 50: the lower median"
        );
        assert_eq!((c.empty_files, c.empty_folders), (1, 1));
        assert_eq!(c.most_files, Some((docs, 4)));
        assert_eq!(
            c.extensions, 3,
            "txt, pdf, sys: case ignored, sys counted once though two categories"
        );
        assert_eq!(c.without_extension, 1);
    }

    #[test]
    fn the_median_is_exact_at_any_size() {
        // Pseudo-random sizes over 50 doublings (their sum stays in 64 bits), then medians that need one, two and three
        // passes past the histogram, then the same with every pass but the last picking a part other than the first, so
        // each pass's part counts at its own scale; each compared with a sort.
        let random: Vec<u64> = (1..=2001u64)
            .map(|i| {
                let hash = i.wrapping_mul(0x9E37_79B9_7F4A_7C15);
                hash >> (14 + hash % 50)
            })
            .collect();
        let cases: [&[u64]; 9] = [
            &random,
            &random[1..],
            &[3_000, 3_001, 2_999],
            &[5 * GIB + 3, 5 * GIB + 1, 5 * GIB + 2],
            &[(1 << 50) | 7, (1 << 50) | 5],
            &[42],
            &[(1 << 27) + 12_345, (1 << 27) + 12_344, (1 << 27) + 12_346],
            &[
                5 * GIB + 1_234_567,
                5 * GIB + 1_234_565,
                5 * GIB + 1_234_566,
            ],
            &[(1 << 50) + 0x12_3456_789A, (1 << 50) + 0x12_3456_7899],
        ];
        for sizes in cases {
            let (mut t, root) = tree();
            for &size in sizes {
                add(&mut t, "f", root, size, false);
            }
            t.finish(root);
            let mut sorted = sizes.to_vec();
            sorted.sort_unstable();
            assert_eq!(
                statistics(&t, root, None).content.median_size,
                sorted[(sizes.len() - 1) / 2],
                "{} files",
                sizes.len()
            );
        }
    }

    #[test]
    fn the_size_buckets_cover_every_size_once() {
        for size in [0, 1, 1023, 1024, 2047, 2048, 4095, 5 * GIB + 3, u64::MAX] {
            let (low, bits) = bucket_range(size_key(size));
            assert!(low <= size && size - low < (1u64 << bits).max(1), "{size}");
        }
        assert!(size_key(u64::MAX) < super::BUCKETS);
    }

    #[test]
    fn a_size_on_a_band_edge_is_in_the_upper_band() {
        let (mut t, root) = tree();
        let mut expected = [(0u64, 0u64); 6];
        for (band, &edge) in BAND_EDGES.iter().enumerate() {
            add(&mut t, "below", root, edge - 1, false);
            add(&mut t, "on", root, edge, false);
            expected[band].0 += 1;
            expected[band].1 += edge - 1;
            expected[band + 1].0 += 1;
            expected[band + 1].1 += edge;
        }
        t.finish(root);
        assert_eq!(statistics(&t, root, None).bands, expected);
    }

    /// The key point is the files at least as large as the mean; the curve has one point per doubling of size, so
    /// `big` and `large`, two buckets of one doubling (512 to 1 023 bytes), make a single point.
    #[test]
    fn the_key_point_is_the_files_above_the_mean() {
        let (mut t, root) = tree();
        add(&mut t, "big", root, 1000, false);
        add(&mut t, "large", root, 600, false);
        for _ in 0..9 {
            add(&mut t, "small", root, 10, false);
        }
        t.finish(root);
        let s = statistics(&t, root, None);
        let close = |(x, y): (f32, f32), (ex, ey): (f32, f32)| {
            (x - ex).abs() < 1e-6 && (y - ey).abs() < 1e-6
        };
        // 11 files, 1 690 bytes, mean 153: `big` and `large` are at least as large.
        let big = (2.0 / 11.0, 1600.0 / 1690.0);
        assert!(close(s.key_point, big), "{:?}", s.key_point);
        assert_eq!(s.concentration.len(), 2, "{:?}", s.concentration);
        assert!(close(s.concentration[0], big));
        assert!(close(s.concentration[1], (1.0, 1.0)));
    }

    #[test]
    fn space_on_disk_counts_rounding_compression_links_and_the_cloud() {
        let (mut t, root) = tree();
        let rounded = add(&mut t, "a", root, 100, false);
        t.alloc[rounded as usize] = 4096;
        let compressed = add(&mut t, "b", root, 9000, false);
        t.alloc[compressed as usize] = 3000;
        t.attrs[compressed as usize] = attr::COMPRESSED;
        let sparse = add(&mut t, "c", root, 1 << 20, false);
        t.alloc[sparse as usize] = 4096;
        t.attrs[sparse as usize] = attr::SPARSE;
        let link = add(&mut t, "d", root, 500, false);
        t.alloc[link as usize] = 0;
        t.flags[link as usize] |= flag::EXTRA_LINK;
        let online = add(&mut t, "e", root, 700, false);
        t.alloc[online as usize] = 0;
        t.attrs[online as usize] = attr::RECALL_ON_DATA_ACCESS | attr::REPARSE_POINT;
        t.finish(root);
        let s = statistics(&t, root, None);
        let space = s.space;
        assert_eq!(space.size, 100 + 9000 + (1 << 20) + 500 + 700);
        assert_eq!(space.allocated, 4096 + 3000 + 4096);
        assert_eq!(space.lost_to_rounding, 3996);
        assert_eq!(space.saved_by_compression, 6000);
        assert_eq!(
            (space.sparse.files, space.sparse.size, space.sparse.alloc),
            (1, 1 << 20, 4096)
        );
        assert_eq!((space.extra_links.files, space.extra_links.size), (1, 500));
        assert_eq!((space.online_only.files, space.online_only.size), (1, 700));
        assert_eq!((s.links.reparse_points, s.links.cloud), (1, 1));
        assert_eq!(s.attributes.compressed.files, 1);
    }

    #[test]
    fn hidden_and_system_hold_for_a_folders_content() {
        let (mut t, root) = tree();
        t.attrs[root as usize] = attr::HIDDEN | attr::SYSTEM;
        let app_data = add(&mut t, "AppData", root, 0, true);
        t.attrs[app_data as usize] = attr::HIDDEN;
        add(&mut t, "cache.bin", app_data, 30, false);
        let own = add(&mut t, "secret.txt", root, 5, false);
        t.attrs[own as usize] = attr::HIDDEN | attr::READONLY;
        add(&mut t, "plain.txt", root, 7, false);
        let junction = add(&mut t, "Link", root, 0, true);
        t.attrs[junction as usize] = attr::REPARSE_POINT;
        t.finish(root);
        let s = statistics(&t, root, None);
        assert_eq!(
            (s.attributes.hidden.files, s.attributes.hidden.size),
            (2, 35),
            "the drive's own folder passes nothing down"
        );
        assert_eq!(s.attributes.system.files, 0);
        assert_eq!(s.attributes.read_only.files, 1);
        assert_eq!(
            (s.links.reparse_points, s.links.cloud),
            (1, 0),
            "a junction"
        );
    }

    #[test]
    fn paths_and_names() {
        let (mut t, root) = tree();
        let a = add(&mut t, "a", root, 0, true);
        add(&mut t, "b.txt", a, 1, false); // C:\a\b.txt: 10 units
        let long = add(&mut t, &"L".repeat(200), root, 0, true);
        add(&mut t, &format!("{}.txt", "x".repeat(56)), long, 1, false); // 2 + 1 + 200 + 1 + 60 = 264
        add(&mut t, &format!("{}.txt", "y".repeat(51)), long, 1, false); // 259
        add(&mut t, "файл.txt", a, 1, false);
        add(&mut t, "日本.txt", a, 1, false);
        add(&mut t, "café.txt", a, 1, false);
        let deep = add(&mut t, "c", a, 0, true);
        let deeper = add(&mut t, "d", deep, 0, true);
        for folder in [root, a, deep, deeper] {
            add(&mut t, "index.js", folder, 1, false);
        }
        add(&mut t, "INDEX.JS", long, 1, false);
        add(&mut t, "a.txt", deeper, 1, false);
        add(&mut t, "a.txt", deep, 1, false);
        t.finish(root);
        let n = statistics(&t, root, None).names;
        assert_eq!(n.longest_path.map(|(_, length)| length), Some(264));
        assert_eq!(n.long_paths, 1, "259 units is still short");
        assert_eq!(LONG_PATH, 260);
        assert_eq!(n.non_latin, 2, "café is Latin");
        assert_eq!(n.deepest_folder, Some((deeper, 3)));
        let (entry, count) = n.most_common_name.expect("names");
        assert_eq!(count, 5, "case ignored");
        assert!(t.name(entry).eq_ignore_ascii_case("index.js"));
    }

    #[test]
    fn a_zoom_root_and_a_filter_count_only_their_files() {
        let (mut t, root) = tree();
        let a = add(&mut t, "A", root, 0, true);
        add(&mut t, "x.txt", a, 100, false);
        add(&mut t, "y.txt", a, 5, false);
        add(&mut t, "z.txt", root, 1000, false);
        t.finish(root);
        let zoomed = statistics(&t, a, None).content;
        assert_eq!((zoomed.files, zoomed.folders), (2, 0));
        let mut totals = FilteredTotals::default();
        totals.compute(
            &t,
            &Filter {
                size: 50..=u64::MAX,
                ..Filter::default()
            },
        );
        let filtered = statistics(&t, root, Some(&totals));
        assert_eq!((filtered.content.files, filtered.space.size), (2, 1100));
        assert_eq!(
            filtered.content.most_files,
            Some((a, 1)),
            "y.txt is filtered out"
        );
    }

    /// A drive large enough to be split between the cores (a part holds 65 536 entries or more, so these 200 007 make
    /// two parts or more wherever there are two cores): the parts' numbers add up, and on a tie the entry found first
    /// is kept, as one pass in index order keeps it, however the parts fall.
    #[test]
    fn a_drive_split_between_the_cores_counts_as_one_pass() {
        const FILES: u64 = 50_000;
        let (mut t, root) = tree();
        let (mut folders, mut longest, mut common, mut sizes) = (vec![], vec![], vec![], vec![]);
        for f in 0..4u64 {
            let folder = add(&mut t, &format!("F{f}"), root, 0, true);
            folders.push(folder);
            // F2 and F3 hold one file more, and one path each of 271 units (C:\F2\ and a name of 265); F0 and F1 one of
            // 256: F2's are the first of the largest, past the first part.
            for k in 0..FILES + u64::from(f >= 2) {
                let name = match k {
                    _ if k % 1000 == 0 => {
                        ["common.txt", "COMMON.TXT"][(k % 2000 / 1000) as usize].to_owned()
                    }
                    1 => format!("{f}{}.txt", "x".repeat(if f >= 2 { 260 } else { 245 })),
                    _ => format!("{f}-{k}.e{}", k % 7 + f),
                };
                let file = add(&mut t, &name, folder, k, false);
                sizes.push(k);
                match k {
                    0 => common.push(file),
                    1 => longest.push(file),
                    _ => {}
                }
            }
        }
        t.finish(root);
        let s = statistics(&t, root, None);
        sizes.sort_unstable();
        let (files, bytes) = (sizes.len() as u64, sizes.iter().sum::<u64>());
        assert_eq!((s.content.files, s.content.folders), (files, 4));
        assert_eq!(s.space.size, bytes);
        assert_eq!(s.content.median_size, sizes[(sizes.len() - 1) / 2]);
        let below_4k = sizes.iter().filter(|&&size| size < BAND_EDGES[0]).count() as u64;
        assert_eq!(s.bands[0].0, below_4k);
        let mean = bytes / files;
        let from_mean = sizes.iter().filter(|&&size| size >= mean).count();
        assert!((s.key_point.0 - from_mean as f32 / files as f32).abs() < 1e-6);
        assert_eq!(
            s.content.extensions, 11,
            "txt and e0 to e9, e7 to e9 only in F3"
        );
        assert_eq!(s.content.most_files, Some((folders[2], FILES + 1)));
        assert_eq!(s.names.longest_path, Some((longest[2], 271)));
        assert_eq!(s.names.long_paths, 2);
        assert_eq!(
            s.names.most_common_name,
            Some((common[0], 202)),
            "every thousandth file, F2 and F3 to their 50 000th: case ignored, counted in every part"
        );
    }
}
