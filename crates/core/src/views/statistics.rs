//! The Statistics section's numbers (`docs/screens.md` § 4.6: Content, Sizes with the Concentration curve of § 4.7,
//! Space on disk, Attributes, Links, Names and paths), from the tree's own arrays: one pass for the counts, one or two
//! more for the exact median, one for the key point, two over the names. The sizes are never copied: a histogram of
//! 56 320 buckets stands for them.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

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
    tally.content.median_size = median(&scope, &tally.sizes, files);
    Statistics {
        content: tally.content,
        bands: tally.bands,
        concentration: tally.sizes.concentration(files, bytes),
        key_point: key_point(&scope, tally.content.mean_size, files, bytes),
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
    sizes: SizeHistogram,
}

impl Tally {
    fn count(scope: &Scope) -> Self {
        let tree = scope.tree;
        let numbers = tree.extension_ids();
        // What each folder passes down, as the filters read it: 1 byte per entry, dropped before the names' pass.
        let mut inherited = Inherited::default();
        inherited.compute(tree, &Filter::default());
        let cluster = u64::from(tree.cluster_size);
        let mut seen = vec![false; numbers.keys.len()];
        let mut beyond: HashSet<Extension> = HashSet::new();
        let mut t = Tally {
            content: Content::default(),
            bands: [(0, 0); 6],
            space: Space::default(),
            attributes: Attributes::default(),
            links: Links::default(),
            sizes: SizeHistogram::new(),
        };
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
            let extension = match seen.get_mut(usize::from(numbers.ids[i])) {
                Some(seen) => {
                    *seen = true;
                    numbers.keys[usize::from(numbers.ids[i])].0
                }
                None => {
                    let (extension, _) = numbers.of(tree, i);
                    beyond.insert(extension);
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
            t.sizes.add(size);
        });
        let distinct: HashSet<Extension> = numbers
            .keys
            .iter()
            .zip(&seen)
            .filter(|&(_, &seen)| seen)
            .map(|(&(extension, _), _)| extension)
            .chain(beyond)
            .filter(|extension| !extension.is_empty())
            .collect();
        t.content.extensions = distinct.len() as u64;
        t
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
        if own > 0 && c.most_files.is_none_or(|(_, most)| own > most) {
            c.most_files = Some((folder, own));
        }
    }
}

/// Every file size counted in a bucket: exact below 1 KiB, then 1 024 buckets per doubling, so a bucket spans under
/// 0.1 % of its sizes. The files and their bytes per bucket, 56 320 of each.
struct SizeHistogram {
    files: Vec<u64>,
    bytes: Vec<u64>,
}

/// Buckets below 1 KiB, one per size, then per doubling (11 to 64 significant bits).
const STEPS: usize = 1024;
const BUCKETS: usize = STEPS * 55;

impl SizeHistogram {
    fn new() -> Self {
        Self {
            files: vec![0; BUCKETS],
            bytes: vec![0; BUCKETS],
        }
    }

    fn add(&mut self, size: u64) {
        let key = size_key(size);
        self.files[key] += 1;
        self.bytes[key] += size;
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

fn key_point(scope: &Scope, mean: u64, files: u64, bytes: u64) -> (f32, f32) {
    let (mut count, mut held) = (0, 0);
    scope.files(|i| {
        let size = scope.tree.size[i];
        if size >= mean {
            count += 1;
            held += size;
        }
    });
    (share(count, files), share(held, bytes))
}

fn names_and_paths(scope: &Scope) -> NamesAndPaths {
    let tree = scope.tree;
    let folder_lengths = folder_path_lengths(tree);
    let mut out = NamesAndPaths::default();
    let mut counts = vec![0u32; 1 << NAME_BUCKET_BITS];
    scope.entries(|i| {
        let name = own_name(tree, i);
        let length = u32::from(folder_lengths[tree.parent[i] as usize]) + 1 + utf16_len(name);
        if out.longest_path.is_none_or(|(_, longest)| length > longest) {
            out.longest_path = Some((i as u32, length));
        }
        if tree.is_dir(i as u32) {
            return;
        }
        out.long_paths += u64::from(length >= LONG_PATH);
        out.non_latin += u64::from(non_latin(name));
        let bucket = &mut counts[name_bucket(name_hash(name))];
        *bucket = bucket.saturating_add(1);
    });
    drop(folder_lengths);
    out.deepest_folder = deepest_folder(scope);
    out.most_common_name = most_common_name(scope, counts);
    out
}

/// Per entry, a folder's path length in UTF-16 units (`C:\Users\stefa` is 14), saturating: 2 bytes per entry, written
/// for the folders only, down their breadth-first order.
fn folder_path_lengths(tree: &Tree) -> Vec<u16> {
    let mut lengths = vec![0u16; tree.len()];
    let root = tree.root as usize;
    let Some(slot) = lengths.get_mut(root) else {
        return lengths;
    };
    let name = own_name(tree, root);
    // A folder scanned by the walk is named by its path (`C:\`, `D:\Games`), its closing separator dropped.
    let end = name
        .iter()
        .rposition(|&b| b != b'\\' && b != b'/')
        .map_or(0, |last| last + 1);
    *slot = if name == b"." {
        DRIVE_PREFIX
    } else {
        u16::try_from(utf16_len(&name[..end])).unwrap_or(u16::MAX)
    };
    for &folder in tree.folder_order() {
        if folder != tree.root {
            let f = folder as usize;
            let own = u16::try_from(1 + utf16_len(own_name(tree, f))).unwrap_or(u16::MAX);
            lengths[f] = lengths[tree.parent[f] as usize].saturating_add(own);
        }
    }
    lengths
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
fn most_common_name(scope: &Scope, mut counts: Vec<u32>) -> Option<(u32, u64)> {
    let mut fullest = BinaryHeap::new();
    for (bucket, &count) in counts.iter().enumerate().filter(|&(_, &count)| count > 0) {
        fullest.push(Reverse((count, bucket)));
        if fullest.len() > NAME_CANDIDATES {
            fullest.pop();
        }
    }
    counts.fill(0);
    for Reverse((_, bucket)) in fullest {
        counts[bucket] = 1;
    }
    let mut exact: HashMap<u64, (u32, u64), BuildHasherDefault<Fnv>> = HashMap::default();
    let tree = scope.tree;
    scope.files(|i| {
        let hash = name_hash(own_name(tree, i));
        if counts[name_bucket(hash)] != 0 {
            exact.entry(hash).or_insert((i as u32, 0)).1 += 1;
        }
    });
    exact
        .into_values()
        .max_by_key(|&(entry, count)| (count, Reverse(entry)))
}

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
}
