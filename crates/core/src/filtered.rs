//! Folder totals and statistics under a filter (`docs/screens.md` § 6.6, What changes): a folder shows the total of
//! what passes inside it, and the File types panel counts only what passes. One bottom-up pass in reverse visit order,
//! into arrays parallel to the tree's (`u32` indices), kept between filter changes.

use crate::stats::stats_where;
use crate::{Filter, Inherited, Stats, Tree};

/// What passes a filter, per entry: a file its own size, clusters and 1 when it passes, a folder the sum of what passes
/// below it. Caller-owned: once its arrays have the tree's length, a recompute allocates nothing.
#[derive(Debug, Default)]
pub struct FilteredTotals {
    /// Logical size, bytes.
    pub size: Vec<u64>,
    /// Size on disk in clusters of `Tree::cluster_size`, as `Tree::alloc`.
    pub alloc: Vec<u32>,
    pub files: Vec<u32>,
    inherited: Inherited,
}

impl FilteredTotals {
    /// The totals of `tree` (after [`Tree::finish`]) under `filter`, replacing the previous ones.
    pub fn compute(&mut self, tree: &Tree, filter: &Filter) {
        self.inherited.compute(tree, filter);
        let n = tree.len();
        self.size.clear();
        self.size.resize(n, 0);
        self.alloc.clear();
        self.alloc.resize(n, 0);
        self.files.clear();
        self.files.resize(n, 0);
        // Reverse visit order: every entry is complete before it is added to its folder.
        for &node in self.inherited.order.iter().rev() {
            let i = node as usize;
            if filter.passes(tree, node, &self.inherited) {
                self.size[i] = tree.size[i];
                self.alloc[i] = tree.alloc[i];
                self.files[i] = 1;
            }
            if node != tree.root {
                let p = tree.parent[i] as usize;
                self.size[p] += self.size[i];
                self.alloc[p] = self.alloc[p].saturating_add(self.alloc[i]);
                self.files[p] += self.files[i];
            }
        }
    }

    /// Whether entry `i` stays: a file that passed, a folder with such a file inside (§ 6.6, Rules).
    pub fn passes(&self, i: u32) -> bool {
        self.files.get(i as usize).is_some_and(|&files| files != 0)
    }

    /// The totals per extension and per category of the files that passed.
    pub fn stats(&self, tree: &Tree) -> Stats {
        stats_where(tree, |i| self.files.get(i).is_some_and(|&files| files != 0))
    }
}

#[cfg(test)]
mod tests {
    use super::FilteredTotals;
    use crate::testing::add;
    use crate::{FileCategory, Filter, Tree, flag};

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
            let i = i as usize;
            (totals.size[i], totals.alloc[i], totals.files[i])
        };
        assert_eq!(of(videos), (150, 150, 2));
        assert_eq!(of(docs), (0, 0, 0));
        assert_eq!(of(root), (150, 150, 2), "d.mkv is 30 bytes");
        assert!(totals.passes(videos));
        assert!(!totals.passes(docs), "no file inside passes");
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
        let r = root as usize;
        assert_eq!(
            (totals.size[r], totals.alloc[r], totals.files[r]),
            (200, 100, 2)
        );
    }

    #[test]
    fn a_new_filter_replaces_the_totals_in_the_same_arrays() {
        let (t, [root, videos, _]) = drive();
        let mut totals = FilteredTotals::default();
        totals.compute(&t, &at_least(50));
        let arrays = (totals.size.as_ptr(), totals.files.as_ptr());
        totals.compute(&t, &at_least(100));
        assert_eq!(
            (totals.size.as_ptr(), totals.files.as_ptr()),
            arrays,
            "no new allocation"
        );
        assert_eq!(totals.size[videos as usize], 100);
        assert_eq!(totals.files[root as usize], 1, "nothing left from before");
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
}
