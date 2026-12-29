//! A scan's summary (`docs/screens.md` § 4.8 «Saved scan summaries», § 12 test 14): the drive's folders down to
//! [`MAX_DEPTH`] levels that hold at least 0.01 % of its used space, each with its MFT file reference when the scan read
//! the `$MFT`, the totals per extension and per category, and the drive's used and free space; never a file's name or
//! content. What Compare and History read back later
//! (`summary_file`, `summary_compare`).

use crate::{Stats, Totals, Tree};

/// Levels below the root a summary goes down to.
pub const MAX_DEPTH: u32 = 6;
/// A folder is kept when it holds at least the root's size on disk divided by this: 0.01 %.
const SHARE_DIVISOR: u64 = 10_000;

/// One folder of a summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryFolder {
    /// Its parent's index in [`Summary::folders`]; the root, index 0, is its own parent.
    pub parent: u32,
    pub name: String,
    /// Files at every level below it, logical size, size on disk.
    pub totals: Totals,
    /// Its MFT file reference (`Tree::folder_reference`): the same folder after a move or a rename. `None` on a walk
    /// and in a version 1 file.
    pub reference: Option<u64>,
}

/// What a scan leaves for later: see the module's comment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    /// When the scan ended, Unix seconds.
    pub time: u64,
    /// The drive's used and free space, bytes.
    pub used: u64,
    pub free: u64,
    /// The root first, every parent before its children.
    pub folders: Vec<SummaryFolder>,
    pub stats: Stats,
}

impl Summary {
    /// The summary of `tree` (after [`Tree::finish`]) and its `stats`, scanned at `time`, on a volume of `capacity_free`
    /// bytes as the OS tells them; when it does not, the used space is what the scan counted and the free space 0. A
    /// folder holding less than 0.01 % leaves its subfolders out too: they hold less still, so every kept folder's
    /// parent is kept.
    pub fn of(tree: &Tree, stats: &Stats, time: u64, capacity_free: Option<(u64, u64)>) -> Self {
        let (used, free) = capacity_free
            .map_or((tree.alloc_bytes(tree.root), 0), |(capacity, free)| {
                (capacity.saturating_sub(free), free)
            });
        let floor = tree.alloc_bytes(tree.root) / SHARE_DIVISOR;
        let mut folders = vec![folder(tree, tree.root, 0)];
        // Breadth first, from the list itself: (entry, depth) of each kept folder, in the order of `folders`.
        let mut queue = vec![(tree.root, 0)];
        let mut next = 0;
        while let Some(&(entry, depth)) = queue.get(next) {
            if depth < MAX_DEPTH {
                for &child in tree.children(entry) {
                    if tree.is_dir(child) && tree.alloc_bytes(child) >= floor {
                        folders.push(folder(tree, child, next as u32));
                        queue.push((child, depth + 1));
                    }
                }
            }
            next += 1;
        }
        Self {
            time,
            used,
            free,
            folders,
            stats: stats.clone(),
        }
    }

    /// The file a summary is saved as, named by its time so the names sort as the scans do.
    pub fn file_name(&self) -> String {
        Self::name_at(self.time)
    }

    /// The name of the file of a summary scanned at `time`.
    pub fn name_at(time: u64) -> String {
        format!("{time:010}.{EXTENSION}")
    }

    /// The scan's time in a summary file's name; none for any name [`Self::name_at`] does not write, so a file that is
    /// not DiskDome's is never taken for one.
    pub fn time_of(name: &str) -> Option<u64> {
        let time = name.split_once('.')?.0.parse().ok()?;
        (Self::name_at(time) == name).then_some(time)
    }

    /// Every folder's path below the root, `separator` between the names, in the order of `folders` (the root's is
    /// empty).
    pub fn paths(&self, separator: char) -> Vec<String> {
        let mut paths: Vec<String> = Vec::with_capacity(self.folders.len());
        for (i, folder) in self.folders.iter().enumerate() {
            let path = if i == 0 {
                String::new()
            } else {
                match paths.get(folder.parent as usize) {
                    Some(above) if !above.is_empty() => {
                        format!("{above}{separator}{}", folder.name)
                    }
                    Some(_) | None => folder.name.clone(),
                }
            };
            paths.push(path);
        }
        paths
    }
}

/// A summary file's extension.
pub const EXTENSION: &str = "ddsum";

fn folder(tree: &Tree, entry: u32, parent: u32) -> SummaryFolder {
    SummaryFolder {
        parent,
        name: tree.name(entry).to_owned(),
        totals: Totals {
            files: u64::from(tree.files_inside(entry).unwrap_or(0)),
            size: tree.size[entry as usize],
            alloc: tree.alloc_bytes(entry),
        },
        reference: tree.folder_reference(entry),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{MAX_DEPTH, Summary};
    use crate::testing::add;
    use crate::{Keyed, Totals, Tree, stats};

    /// A cluster as NTFS usually has it: the shares are of sizes on disk.
    pub const CLUSTER: u32 = 4096;

    /// An empty tree with real clusters (`Tree::default()` has none, so every size on disk would be 0).
    pub fn empty() -> Tree {
        Tree {
            cluster_size: CLUSTER,
            ..Tree::default()
        }
    }

    /// A summary of `tree` with fixed time and space.
    pub fn summary_of(tree: &Tree) -> Summary {
        Summary::of(tree, &stats(tree), 1_700_000_000, Some((1_500, 500)))
    }

    /// Folders nested `levels` deep under the root, each holding one 100-byte file.
    fn nested(levels: u32) -> Tree {
        let mut tree = empty();
        let root = add(&mut tree, "C:", 0, 0, true);
        let mut parent = root;
        for level in 1..=levels {
            parent = add(&mut tree, &format!("d{level}"), parent, 0, true);
            add(&mut tree, "f.bin", parent, 100, false);
        }
        tree.finish(root);
        tree
    }

    #[test]
    fn a_summary_goes_down_six_levels() {
        let summary = summary_of(&nested(MAX_DEPTH + 2));
        let names: Vec<&str> = summary.folders.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["C:", "d1", "d2", "d3", "d4", "d5", "d6"]);
    }

    #[test]
    fn a_folder_under_a_hundredth_of_a_percent_is_left_out() {
        let mut tree = empty();
        let root = add(&mut tree, "C:", 0, 0, true);
        let big = add(&mut tree, "big", root, 0, true);
        add(&mut tree, "a.bin", big, 1_000_000, false);
        // 99 of 1,000,099 clusters: just under 0.01 %.
        let small = add(&mut tree, "small", root, 0, true);
        add(&mut tree, "b.bin", small, 99, false);
        tree.finish(root);
        let names: Vec<String> = summary_of(&tree)
            .folders
            .into_iter()
            .map(|f| f.name)
            .collect();
        assert_eq!(names, ["C:", "big"]);
    }

    #[test]
    fn each_folder_keeps_its_parent_and_its_totals() {
        let mut tree = empty();
        let root = add(&mut tree, "C:", 0, 0, true);
        let users = add(&mut tree, "Users", root, 0, true);
        let me = add(&mut tree, "me", users, 0, true);
        add(&mut tree, "a.mp4", me, 300, false);
        add(&mut tree, "b.txt", users, 10, false);
        tree.finish(root);
        let summary = summary_of(&tree);
        let rows: Vec<(u32, &str, Totals)> = summary
            .folders
            .iter()
            .map(|f| (f.parent, f.name.as_str(), f.totals))
            .collect();
        let totals = |entry: u32| Totals {
            files: u64::from(tree.files_inside(entry).unwrap_or(0)),
            size: tree.size[entry as usize],
            alloc: tree.alloc_bytes(entry),
        };
        assert_eq!(
            rows,
            [
                (0, "C:", totals(root)),
                (0, "Users", totals(users)),
                (1, "me", totals(me)),
            ]
        );
        assert_eq!((totals(users).files, totals(users).size), (2, 310));
    }

    #[test]
    fn the_used_space_is_the_volumes_or_else_what_the_scan_counted() {
        let tree = nested(1);
        let told = summary_of(&tree);
        assert_eq!((told.used, told.free), (1_000, 500));
        let untold = Summary::of(&tree, &stats(&tree), 0, None);
        assert_eq!((untold.used, untold.free), (tree.alloc_bytes(tree.root), 0));
    }

    #[test]
    fn each_folder_keeps_its_mft_reference_when_the_scan_has_one() {
        let mut tree = nested(2);
        // The root (0) and d1 (1) with their sequence numbers; d2 (3) without, as a walk leaves every folder.
        tree.side.folder_sequences = Keyed::from_unsorted(vec![(0, 5), (1, 9)]);
        let references: Vec<Option<u64>> = summary_of(&tree)
            .folders
            .iter()
            .map(|f| f.reference)
            .collect();
        assert_eq!(references, [Some(5 << 48), Some(1 | (9 << 48)), None]);
    }

    #[test]
    fn paths_are_built_from_the_parents() {
        let summary = summary_of(&nested(3));
        assert_eq!(summary.paths('\\'), ["", "d1", r"d1\d2", r"d1\d2\d3"]);
    }

    #[test]
    fn a_summary_file_is_named_by_its_time() {
        assert_eq!(summary_of(&nested(1)).file_name(), "1700000000.ddsum");
    }

    #[test]
    fn only_a_summary_file_name_gives_its_time() {
        assert_eq!(Summary::time_of("1700000000.ddsum"), Some(1_700_000_000));
        assert_eq!(Summary::time_of("0000000042.ddsum"), Some(42));
        for foreign in [
            "42.ddsum",
            "01700000000.ddsum",
            "+700000000.ddsum",
            "1700000000.DDSUM",
            "1700000000.txt",
            "1700000000.ddsum.bak",
            "1700000000",
            "holiday.ddsum",
        ] {
            assert_eq!(Summary::time_of(foreign), None, "{foreign}");
        }
    }
}
