//! The numbers of the views drawn from one scan (`docs/screens.md` § 4.5 Overview and Timeline, § 4.6 Statistics,
//! § 4.7 Charts), computed on a worker from the tree as it is, below a zoom root and under the filter in force, with
//! no allocation per entry (`docs/architecture.md` › The views' numbers).

mod dates;
mod overview;
mod statistics;

pub use dates::{CALENDAR_DAYS, DateBuckets, LAST_DAYS, MONTHS, dates, month_starts};
pub use overview::{
    BIG_OLD_POINTS, BigOld, DOMINANT_PERCENT, LARGEST_FILES, PLACES, Places, big_and_old, places,
};
pub use statistics::{
    Attributes, BAND_EDGES, Content, LONG_PATH, Links, NamesAndPaths, Space, Statistics, statistics,
};

use crate::parallel::in_ranges;
use crate::{FilteredTotals, NONE, Tree, flag};

/// What [`Scope::largest`] walks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Walk {
    /// Files and folders.
    Entries,
    /// Files only.
    Files,
}

/// The entries a view counts: those below `root` (the zoom root) that pass the filter, when there is one. Public for
/// its sizes under the filter (`Scope::size`), which the interface's Overview reads too.
#[derive(Clone, Copy)]
pub struct Scope<'a> {
    pub tree: &'a Tree,
    pub root: u32,
    filtered: Option<&'a FilteredTotals>,
    /// The indices the whole drive's walk reads: every one, or one core's share ([`Scope::in_parts`]).
    from: usize,
    to: usize,
}

impl<'a> Scope<'a> {
    pub fn new(tree: &'a Tree, root: u32, filtered: Option<&'a FilteredTotals>) -> Self {
        Self {
            tree,
            root,
            filtered,
            from: 0,
            to: tree.len(),
        }
    }

    /// Runs `work` on the scope split between the cores, and returns each part's result in the order
    /// [`Scope::entries`] visits them: over the whole drive one range of indices per core; below a zoom root one part,
    /// the scope itself, as its walk down the folders cannot be split by index.
    pub fn in_parts<R: Send>(&self, work: impl Fn(&Scope) -> R + Sync) -> Vec<R> {
        if self.root != self.tree.root {
            return vec![work(self)];
        }
        in_ranges(self.tree.len(), |range| {
            work(&Scope {
                from: range.start,
                to: range.end,
                ..*self
            })
        })
    }

    /// Whether entry `i` stays under the filter: a file that passes, a folder holding one; any entry without a filter.
    pub fn passes(&self, i: usize) -> bool {
        self.filtered.is_none_or(|f| f.passes(i as u32))
    }

    /// The logical bytes entry `i` adds up to under the filter.
    pub fn size(&self, i: usize) -> u64 {
        match self.filtered {
            Some(f) => f.passed.get(i).map_or(0, |p| p.size),
            None => self.tree.size[i],
        }
    }

    /// Calls `visit` with every linked entry below the root (not the root) that stays, files and folders: over the
    /// whole drive in index order, so the arrays are read in order; below a zoom root down its folders.
    pub fn entries(&self, mut visit: impl FnMut(usize)) {
        let tree = self.tree;
        if self.root == tree.root {
            for (i, &flags) in (self.from..).zip(&tree.flags[self.from..self.to]) {
                if flags & flag::LINKED != 0 && i != tree.root as usize && self.passes(i) {
                    visit(i);
                }
            }
            return;
        }
        let mut stack = vec![self.root];
        while let Some(folder) = stack.pop() {
            for &child in tree.children(folder) {
                if !self.passes(child as usize) {
                    continue;
                }
                visit(child as usize);
                if tree.is_dir(child) {
                    stack.push(child);
                }
            }
        }
    }

    /// As [`Scope::entries`], the files only.
    pub fn files(&self, mut visit: impl FnMut(usize)) {
        self.entries(|i| {
            if self.tree.flags[i] & flag::DIR == 0 {
                visit(i);
            }
        });
    }

    /// The `n` largest entries (`Walk::Files`: files only) that `keep` lets through, by logical size, the largest
    /// first, ties in the walk's order ([`Scope::entries`]); an extra hard link is left out, its size being the first link's (§ 4.1). Each core
    /// keeps its part's top `n` ([`Scope::in_parts`]), merged in order: the Overview's largest files, the palette's
    /// largest items by name.
    pub fn largest(&self, n: usize, walk: Walk, keep: impl Fn(usize) -> bool + Sync) -> Vec<u32> {
        let tree = self.tree;
        let parts = self.in_parts(|part| {
            // (size, entry), the largest first; ties keep the lower index.
            let mut top: Vec<(u64, u32)> = Vec::with_capacity(n + 1);
            let mut visit = |i: usize| {
                let size = tree.size[i];
                let full = top.len() == n && top.last().is_some_and(|&(s, _)| s >= size);
                if full || tree.flags[i] & flag::EXTRA_LINK != 0 || !keep(i) {
                    return;
                }
                let at = top.partition_point(|&(s, _)| s >= size);
                top.insert(at, (size, i as u32));
                top.truncate(n);
            };
            match walk {
                Walk::Entries => part.entries(&mut visit),
                Walk::Files => part.files(&mut visit),
            }
            top
        });
        // The parts are in index order and the sort is stable: ties still keep the lower index.
        let mut top: Vec<(u64, u32)> = parts.into_iter().flatten().collect();
        top.sort_by_key(|&(size, _)| std::cmp::Reverse(size));
        top.into_iter().take(n).map(|(_, i)| i).collect()
    }

    /// Whether entry `i` is the root or below it, walking up its parents.
    pub fn holds(&self, i: u32) -> bool {
        let tree = self.tree;
        let mut node = i;
        for _ in 0..tree.len() {
            if node == self.root {
                return true;
            }
            if node == tree.root || node == NONE {
                return false;
            }
            node = tree.parent[node as usize];
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::Scope;
    use crate::testing::add;
    use crate::{Filter, FilteredTotals, Tree};

    /// `.` holding `A\{a1 (10), B\{b1 (20)}}` and `c (30)`.
    fn drive() -> (Tree, [u32; 3]) {
        let mut t = Tree::default();
        let root = add(&mut t, ".", 0, 0, true);
        let a = add(&mut t, "A", root, 0, true);
        add(&mut t, "a1", a, 10, false);
        let b = add(&mut t, "B", a, 0, true);
        add(&mut t, "b1", b, 20, false);
        add(&mut t, "c", root, 30, false);
        t.finish(root);
        (t, [root, a, b])
    }

    fn sizes(scope: &Scope) -> Vec<u64> {
        let mut out = Vec::new();
        scope.files(|i| out.push(scope.tree.size[i]));
        out.sort_unstable();
        out
    }

    #[test]
    fn a_zoom_root_counts_only_what_is_below_it() {
        let (t, [root, a, b]) = drive();
        assert_eq!(sizes(&Scope::new(&t, root, None)), [10, 20, 30]);
        assert_eq!(sizes(&Scope::new(&t, a, None)), [10, 20]);
        let mut folders = Vec::new();
        Scope::new(&t, a, None).entries(|i| {
            if t.is_dir(i as u32) {
                folders.push(i as u32);
            }
        });
        assert_eq!(folders, [b], "the zoom root itself is not an entry");
        assert!(Scope::new(&t, a, None).holds(b));
        assert!(!Scope::new(&t, b, None).holds(a));
    }

    #[test]
    fn a_filter_keeps_only_what_passes() {
        let (t, [root, a, _]) = drive();
        let mut totals = FilteredTotals::default();
        totals.compute(
            &t,
            &Filter {
                size: 20..=u64::MAX,
                ..Filter::default()
            },
        );
        let scope = Scope::new(&t, root, Some(&totals));
        assert_eq!(sizes(&scope), [20, 30]);
        assert_eq!(scope.size(a as usize), 20, "the folder's filtered total");
    }
}
