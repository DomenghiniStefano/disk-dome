//! Folder totals and statistics under a filter (`docs/screens.md` § 6.6, What changes): a folder shows the total of
//! what passes inside it, and the File types panel counts only what passes. Into one array parallel to the tree's
//! (`u32` indices), kept between filter changes, in three passes: every file decided in index order, every folder's
//! files summed, both split between the cores, then the folders added to their parents in reverse breadth-first order.

use crate::parallel::in_chunks;
use crate::stats::stats_where;
use crate::{Filter, Inherited, Stats, Tree};

/// What passes below one entry; also what an entry adds to every folder above it in the tree's edits (`edit.rs`) and
/// [`Tree::finish`]'s sums. One record of 16 bytes rather than three arrays: summing a folder's files, the recompute's
/// one read out of order, then touches one cache line per file instead of three.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Passed {
    /// Logical size, bytes.
    pub size: u64,
    /// Size on disk in clusters of `Tree::cluster_size`, as `Tree::alloc`.
    pub alloc: u32,
    pub files: u32,
}

impl Passed {
    /// Adds `other`. The clusters saturate, which gives the same total in any order: the threads may group them.
    #[inline]
    pub(crate) fn add(&mut self, other: Passed) {
        self.size += other.size;
        self.alloc = self.alloc.saturating_add(other.alloc);
        self.files += other.files;
    }

    /// Takes `other` away, each counter stopping at zero.
    #[inline]
    pub(crate) fn saturating_sub(self, other: Passed) -> Passed {
        Passed {
            size: self.size.saturating_sub(other.size),
            alloc: self.alloc.saturating_sub(other.alloc),
            files: self.files.saturating_sub(other.files),
        }
    }
}

/// What passes a filter, per entry: a file its own size, clusters and 1 when it passes, a folder the sum of what passes
/// below it. Caller-owned: once its arrays have the tree's length, a recompute allocates nothing.
#[derive(Debug, Default)]
pub struct FilteredTotals {
    /// Indexed by entry.
    pub passed: Vec<Passed>,
    /// Indexed like `Tree::folder_order`: what each folder's own files add up to.
    own_files: Vec<Passed>,
    inherited: Inherited,
}

impl FilteredTotals {
    /// The totals of `tree` (after [`Tree::finish`]) under `filter`, replacing the previous ones.
    pub fn compute(&mut self, tree: &Tree, filter: &Filter) {
        self.inherited.compute(tree, filter);
        let (folders, numbers, inherited) =
            (tree.folder_order(), tree.extension_ids(), &self.inherited);
        // Every entry on its own, in index order so the tree's arrays are read in order; folders stay at zero.
        self.passed.resize(tree.len(), Passed::default());
        in_chunks(&mut self.passed, |start, chunk| {
            // Its own name search, as in `Inherited::compute`.
            let filter = filter.clone();
            for (i, slot) in (start..).zip(chunk) {
                *slot = if filter.file_passes(tree, i, inherited, numbers) {
                    Passed {
                        size: tree.size[i],
                        alloc: tree.alloc[i],
                        files: 1,
                    }
                } else {
                    Passed::default()
                };
            }
        });
        // Each folder sums its children: its files, and its folders' zeros. Folders split between the cores, so the
        // reads out of order are many at once and no two threads write the same total.
        let passed = &self.passed;
        self.own_files.resize(folders.len(), Passed::default());
        in_chunks(&mut self.own_files, |start, chunk| {
            for (&folder, sum) in folders[start..].iter().zip(chunk) {
                *sum = Passed::default();
                for &child in tree.children(folder) {
                    sum.add(passed[child as usize]);
                }
            }
        });
        // Reverse breadth-first order: every folder is complete before it is added to its parent.
        for (&folder, &own) in folders.iter().zip(&self.own_files).rev() {
            let f = folder as usize;
            self.passed[f].add(own);
            if folder != tree.root {
                let total = self.passed[f];
                self.passed[tree.parent[f] as usize].add(total);
            }
        }
    }

    /// Whether entry `i` stays: a file that passed, a folder with such a file inside (§ 6.6, Rules).
    pub fn passes(&self, i: u32) -> bool {
        self.passed.get(i as usize).is_some_and(|p| p.files != 0)
    }

    /// Whether entry `i` stays and is a match of its own (§ 6.6, Search): a file that passed, a folder whose name or a
    /// folder's above it matches the search; false for a folder kept only on the way to a match, which the tree shows in
    /// `ink-faint`. Without a search every entry that stays is a match.
    pub fn matched(&self, i: u32) -> bool {
        self.passes(i) && self.inherited.named(i as usize)
    }

    /// The totals per extension and per category of the files that passed.
    pub fn stats(&self, tree: &Tree) -> Stats {
        stats_where(tree, |i| self.passed.get(i).is_some_and(|p| p.files != 0))
    }
}

#[cfg(test)]
mod tests {
    use super::{FilteredTotals, Passed};
    use crate::testing::add;
    use crate::{FileCategory, Filter, MatchMode, NameQuery, Tree, flag};

    /// `.` holding `Videos\{a.mp4 (100), b.mp4 (50)}`, `Docs\{c.txt (5)}` and `d.mkv (30)`.
    fn drive() -> (Tree, [u32; 3]) {
        // Sizes on disk are clusters times this: without it every extension ties at 0 and sorts by name.
        let mut t = Tree {
            cluster_size: 1,
            ..Tree::default()
        };
        let root = add(&mut t, ".", 0, 0, true);
        let videos = add(&mut t, "Videos", root, 0, true);
        add(&mut t, "a.mp4", videos, 100, false);
        add(&mut t, "b.mp4", videos, 50, false);
        let docs = add(&mut t, "Docs", root, 0, true);
        add(&mut t, "c.txt", docs, 5, false);
        add(&mut t, "d.mkv", root, 30, false);
        t.finish(root);
        (t, [root, videos, docs])
    }

    fn at_least(bytes: u64) -> Filter {
        Filter {
            size: bytes..=u64::MAX,
            ..Filter::default()
        }
    }

    #[test]
    fn folders_total_only_what_passes() {
        let (t, [root, videos, docs]) = drive();
        let mut totals = FilteredTotals::default();
        totals.compute(&t, &at_least(50));
        let of = |i: u32| {
            let p = totals.passed[i as usize];
            (p.size, p.alloc, p.files)
        };
        assert_eq!(of(videos), (150, 150, 2));
        assert_eq!(of(docs), (0, 0, 0));
        assert_eq!(of(root), (150, 150, 2), "d.mkv is 30 bytes");
        assert!(totals.passes(videos));
        assert!(!totals.passes(docs), "no file inside passes");
    }

    #[test]
    fn a_folder_kept_for_the_path_is_no_match() {
        let (t, [root, videos, docs]) = drive();
        let mut totals = FilteredTotals::default();
        let search = |text: &str| Filter {
            name: Some(NameQuery::new(text, MatchMode::Words, false).expect("words")),
            ..Filter::default()
        };
        totals.compute(&t, &search("a.mp4"));
        assert!(
            totals.passes(videos) && !totals.matched(videos),
            "on the way"
        );
        assert!(totals.passes(root) && !totals.matched(root));
        let file = (0..t.len() as u32).find(|&i| t.name(i) == "a.mp4");
        assert!(file.is_some_and(|f| totals.matched(f)));
        totals.compute(&t, &search("videos"));
        assert!(totals.matched(videos), "its own name");
        assert!(t.children(videos).iter().all(|&f| totals.matched(f)));
        assert!(!totals.passes(docs) && !totals.matched(docs));
        totals.compute(&t, &Filter::default());
        assert!(
            [root, videos, docs].into_iter().all(|f| totals.matched(f)),
            "no search: whatever stays"
        );
    }

    #[test]
    fn an_extra_hard_link_adds_no_clusters() {
        let (mut t, [root, ..]) = drive();
        let link = add(&mut t, "e.mp4", root, 100, false);
        t.flags[link as usize] |= flag::EXTRA_LINK;
        t.alloc[link as usize] = 0;
        t.finish(root);
        let mut totals = FilteredTotals::default();
        totals.compute(&t, &at_least(100));
        let p = totals.passed[root as usize];
        assert_eq!((p.size, p.alloc, p.files), (200, 100, 2));
    }

    #[test]
    fn a_new_filter_replaces_the_totals_in_the_same_array() {
        let (t, [root, videos, _]) = drive();
        let mut totals = FilteredTotals::default();
        totals.compute(&t, &at_least(50));
        let array = totals.passed.as_ptr();
        totals.compute(&t, &at_least(100));
        assert_eq!(totals.passed.as_ptr(), array, "no new allocation");
        assert_eq!(totals.passed[videos as usize].size, 100);
        assert_eq!(
            totals.passed[root as usize].files, 1,
            "nothing left from before"
        );
    }

    #[test]
    fn statistics_count_only_what_passes() {
        let (t, _) = drive();
        let mut totals = FilteredTotals::default();
        totals.compute(&t, &at_least(30));
        let s = totals.stats(&t);
        let video = s.category(FileCategory::Video);
        assert_eq!((video.files, video.size), (3, 180));
        assert_eq!(s.category(FileCategory::Document).files, 0);
        let extensions: Vec<&str> = s.extensions.iter().map(|r| r.extension.as_str()).collect();
        assert_eq!(extensions, ["mp4", "mkv"]);
    }

    /// A tree large enough for every pass to be split between the cores: half its entries folders, each under an
    /// earlier folder picked by a hash, so the tree has some depth; file `i` is `i % 1000` bytes.
    fn large_drive() -> Tree {
        const ENTRIES: u32 = 300_000;
        let mut t = Tree::default();
        let root = add(&mut t, ".", 0, 0, true);
        let mut folders = vec![root];
        for i in 1..ENTRIES {
            let hash = u64::from(i).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 32;
            let parent = folders[hash as usize % folders.len()];
            if i % 2 == 0 {
                folders.push(add(&mut t, "d", parent, 0, true));
            } else {
                add(&mut t, "f.dat", parent, u64::from(i % 1000), false);
            }
        }
        t.finish(root);
        t
    }

    #[test]
    fn totals_are_whole_when_the_cores_split_the_work() {
        let t = large_drive();
        let filter = at_least(500);
        let mut totals = FilteredTotals::default();
        totals.compute(&t, &filter);
        // Every passing file added to each of its folders by walking up: slow, and without any order.
        let mut expected = vec![Passed::default(); t.len()];
        for i in (0..t.len()).filter(|&i| !t.is_dir(i as u32) && t.size[i] >= 500) {
            let file = Passed {
                size: t.size[i],
                alloc: t.alloc[i],
                files: 1,
            };
            expected[i] = file;
            let mut node = i;
            while node != t.root as usize {
                node = t.parent[node] as usize;
                expected[node].add(file);
            }
        }
        assert!(totals.passed == expected, "totals differ from the walk");
        assert!(expected[t.root as usize].files > 70_000);
    }
}
