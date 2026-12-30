//! The Statistics section's numbers (`docs/screens.md` § 4.6: Content, Sizes with the Concentration curve of § 4.7,
//! Space on disk, Attributes, Links, Names and paths), from the tree's own arrays: one pass for the counts
//! (`tally`), one for the sizes and the key point, one or more for the exact median (`sizes`), two over the names
//! (`names`). Over the whole drive the passes but the median's are split between the cores ([`Scope::in_parts`]),
//! each part's numbers merged in index order, so the first entry found stays the one kept. The sizes are never copied:
//! a histogram of 56 320 buckets stands for them.

mod names;
mod sizes;
mod tally;

use crate::views::Scope;
use crate::{Attribute, FilteredTotals, Totals, Tree};

use names::names_and_paths;
use sizes::{SizeHistogram, median};
use tally::Tally;

/// Where the six size bands end (under 4 KB, 4–64 KB, 64 KB–1 MB, 1–100 MB, 100 MB–1 GB, over 1 GB), in bytes as File
/// Explorer counts them (by 1024); a size on an edge is in the upper band.
pub const BAND_EDGES: [u64; 5] = [4 << 10, 64 << 10, 1 << 20, 100 << 20, 1 << 30];
/// A path of this many UTF-16 units or more is past Windows' `MAX_PATH` (260 with its closing NUL): File Explorer may
/// fail on it, as `diskdome_platform::file_ops` says for the Recycle Bin.
pub const LONG_PATH: u32 = 260;

/// Every number of the Statistics section.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Statistics {
    pub content: Content,
    /// Per size band ([`BAND_EDGES`]), the smallest first: its files and their logical bytes (`alloc` is not counted).
    pub bands: [Totals; BAND_EDGES.len() + 1],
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

/// The sparse and the OneDrive online-only files are [`Attributes`]' (`Attribute::Sparse`, `Attribute::Online`): what
/// they declare (size) and what they take (alloc).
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
    /// The second and later names of hard-linked files: what they show, taking no space (their clusters are counted on
    /// the first name), so what a tool counting every name would add.
    pub extra_links: Totals,
}

/// Per attribute, the files that have it, as the `attr:` filter reads it: hidden, system and compressed also from a
/// folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Attributes([Totals; Attribute::ALL.len()]);

impl Attributes {
    pub fn of(&self, attribute: Attribute) -> Totals {
        self.0[attribute as usize]
    }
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

/// Keeps in `kept` the entry with the largest value, the first found on a tie: `found` comes after it.
fn keep_first_largest<T: PartialOrd>(kept: &mut Option<(u32, T)>, found: Option<(u32, T)>) {
    if let Some((_, value)) = &found
        && kept.as_ref().is_none_or(|(_, largest)| value > largest)
    {
        *kept = found;
    }
}

fn share(part: u64, whole: u64) -> f32 {
    if whole == 0 {
        0.0
    } else {
        (part as f64 / whole as f64) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::{BAND_EDGES, LONG_PATH, statistics};
    use crate::testing::add;
    use crate::{Attribute, Filter, FilteredTotals, Tree, attr, flag};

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
    fn a_size_on_a_band_edge_is_in_the_upper_band() {
        let (mut t, root) = tree();
        let mut expected = [(0u64, 0u64); BAND_EDGES.len() + 1];
        for (band, &edge) in BAND_EDGES.iter().enumerate() {
            add(&mut t, "below", root, edge - 1, false);
            add(&mut t, "on", root, edge, false);
            expected[band].0 += 1;
            expected[band].1 += edge - 1;
            expected[band + 1].0 += 1;
            expected[band + 1].1 += edge;
        }
        t.finish(root);
        let bands = statistics(&t, root, None).bands.map(|b| (b.files, b.size));
        assert_eq!(bands, expected);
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
        let sparse = s.attributes.of(Attribute::Sparse);
        assert_eq!(
            (sparse.files, sparse.size, sparse.alloc),
            (1, 1 << 20, 4096)
        );
        assert_eq!((space.extra_links.files, space.extra_links.size), (1, 500));
        let online_only = s.attributes.of(Attribute::Online);
        assert_eq!((online_only.files, online_only.size), (1, 700));
        assert_eq!((s.links.reparse_points, s.links.cloud), (1, 1));
        assert_eq!(s.attributes.of(Attribute::Compressed).files, 1);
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
        let hidden = s.attributes.of(Attribute::Hidden);
        assert_eq!(
            (hidden.files, hidden.size),
            (2, 35),
            "the drive's own folder passes nothing down"
        );
        assert_eq!(s.attributes.of(Attribute::System).files, 0);
        assert_eq!(s.attributes.of(Attribute::ReadOnly).files, 1);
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
                    // One temporary file of 2 bytes per folder, so in every part.
                    2 => t.attrs[file as usize] = attr::TEMPORARY,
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
        assert_eq!(s.bands[0].files, below_4k);
        let below_4k_bytes: u64 = sizes.iter().filter(|&&size| size < BAND_EDGES[0]).sum();
        assert_eq!(s.bands[0].size, below_4k_bytes);
        let temporary = s.attributes.of(Attribute::Temporary);
        assert_eq!(
            (temporary.files, temporary.size),
            (4, 8),
            "every part's attributes merged"
        );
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
