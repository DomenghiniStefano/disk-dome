//! The Statistics' Names and paths (`docs/screens.md` § 4.6): the path lengths, the deepest folder, the names in other
//! scripts and the most common name, in two passes over the names.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::atomic::{AtomicU32, Ordering};

use super::{LONG_PATH, NamesAndPaths, keep_first_largest};
use crate::stats::Fnv;
use crate::views::Scope;
use crate::{Tree, flag};

/// The drive's `C:` in a path, for a root scanned from the `$MFT` (named `.`).
const DRIVE_PREFIX: u16 = 2;
/// The name hash's buckets for the most common name: 2^20 counters, 4 MB.
const NAME_BUCKET_BITS: u32 = 20;
/// The fullest name buckets whose names are counted exactly.
const NAME_CANDIDATES: usize = 64;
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

pub(super) fn names_and_paths(scope: &Scope) -> NamesAndPaths {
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
                let name = tree.name_bytes(i as u32);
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
                lengths.push(
                    u16::try_from(1 + utf16_len(tree.name_bytes(f as u32))).unwrap_or(u16::MAX),
                );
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
        let name = tree.name_bytes(tree.root);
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
            && flag::is_linked(tree.flags[f as usize])
            && scope.passes(f as usize)
            && scope.holds(f)
    })?;
    let depth = tree
        .ancestors(folder)
        .take_while(|&n| n != tree.root)
        .count();
    Some((folder, depth as u32))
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
                let hash = name_hash(tree.name_bytes(i as u32));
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
