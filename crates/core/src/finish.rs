//! Linking the children of every folder and summing the folder totals, `Tree::finish` (`docs/architecture.md`, data model).

use crate::{Derived, NONE, Tree, flag};

/// What [`Tree::finish`] found.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FinishStats {
    /// Entries reachable from the root (the root included).
    pub linked: u32,
    pub files: u32,
    pub dirs: u32,
    /// Present entries whose parent chain does not reach the root (orphans, broken records).
    pub unreachable: u32,
}

impl Tree {
    /// Links children to parents (CSR) for every present entry reachable from `root`, and sums sizes
    /// bottom-up so every folder holds the total of its subtree and the number of files in it.
    ///
    /// Entries whose parent is missing, not a folder, or out of range are left unlinked and counted
    /// in `unreachable`. Allocation: three `u32` arrays (`child_start`, `children`, `files`) kept, one
    /// `u32` array (the visit order) dropped on return.
    pub fn finish(&mut self, root: u32) -> FinishStats {
        let n = self.len();
        self.root = root;
        self.derived = Derived::default();
        let mut stats = FinishStats::default();
        if (root as usize) >= n {
            return stats;
        }

        // 1. Count the children of every folder.
        let mut start = vec![0u32; n + 1];
        for i in 0..n {
            if let Some(p) = self.linkable_parent(i, root) {
                start[p as usize + 1] += 1;
            }
        }
        for i in 0..n {
            start[i + 1] += start[i];
        }
        // 2. Place them.
        let total = start[n] as usize;
        let mut children = vec![NONE; total];
        let mut cursor: Vec<u32> = start[..n].to_vec();
        for i in 0..n {
            if let Some(p) = self.linkable_parent(i, root) {
                let slot = &mut cursor[p as usize];
                children[*slot as usize] = i as u32;
                *slot += 1;
            }
        }
        drop(cursor);
        self.child_start = start;
        self.child_end = Vec::new();
        self.children = children;
        self.generation += 1;

        // 3. Breadth-first from the root: every reachable entry once, parents before children.
        let mut order: Vec<u32> = Vec::with_capacity(n);
        self.visit_order(root, &mut order, |_| true);
        for &node in &order {
            self.flags[node as usize] |= flag::LINKED;
        }

        // 4. Folder totals and file counts.
        stats.dirs = order.iter().filter(|&&node| self.is_dir(node)).count() as u32;
        stats.files = order.len() as u32 - stats.dirs;
        self.files = vec![0u32; n];
        self.sum_up(&order);

        stats.linked = order.len() as u32;
        let present = self
            .flags
            .iter()
            .filter(|f| **f & flag::PRESENT != 0)
            .count() as u32;
        stats.unreachable = present.saturating_sub(stats.linked);
        stats
    }

    /// Folders in `order` (`order[0]` the top, every parent before its children) start from zero, then every other
    /// entry is added to its parent in reverse order: each folder ends with the total of what is below it and the number
    /// of files in it. `files` already has the tree's length.
    pub(crate) fn sum_up(&mut self, order: &[u32]) {
        for &node in order {
            if self.is_dir(node) {
                let i = node as usize;
                (self.size[i], self.alloc[i], self.files[i]) = (0, 0, 0);
            }
        }
        for &node in order.iter().skip(1).rev() {
            let (i, p) = (node as usize, self.parent[node as usize] as usize);
            self.size[p] += self.size[i];
            self.alloc[p] = self.alloc[p].saturating_add(self.alloc[i]);
            self.files[p] += if self.is_dir(node) { self.files[i] } else { 1 };
        }
    }

    /// Fills `order` with the entries reachable from `top` through entries `keep` accepts, breadth-first: each once,
    /// parents before children (empty before `finish` links the children, but for `top`). Every linked entry hangs
    /// from one parent and the root from none, so the walk needs no visited mark.
    pub(crate) fn visit_order(&self, top: u32, order: &mut Vec<u32>, keep: impl Fn(u32) -> bool) {
        order.clear();
        if (top as usize) >= self.len() {
            return;
        }
        order.push(top);
        let mut head = 0;
        while head < order.len() {
            let node = order[head];
            head += 1;
            order.extend(self.children(node).iter().copied().filter(|&c| keep(c)));
        }
    }

    /// The parent `i` hangs from, if `i` is a present non-root entry whose parent is a present folder.
    fn linkable_parent(&self, i: usize, root: u32) -> Option<u32> {
        if i == root as usize || self.flags[i] & flag::PRESENT == 0 {
            return None;
        }
        let p = self.parent[i];
        let pf = *self.flags.get(p as usize)?;
        (pf & flag::PRESENT != 0 && pf & flag::DIR != 0 && p as usize != i).then_some(p)
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::add;
    use crate::{Entry, NONE, Tree, flag};

    #[test]
    fn totals_and_paths() {
        let mut t = Tree::default();
        let root = add(&mut t, ".", 0, 0, true);
        let a = add(&mut t, "a", root, 0, true);
        let f1 = add(&mut t, "f1", a, 10, false);
        let b = add(&mut t, "b", a, 0, true);
        let _f2 = add(&mut t, "f2", b, 5, false);
        let _f3 = add(&mut t, "f3", root, 7, false);
        let orphan = add(&mut t, "orphan", 99, 1000, false);
        let under_file = add(&mut t, "x", f1, 1000, false);
        // A free slot.
        t.push(Entry {
            parent: NONE,
            ..Entry::default()
        });

        let stats = t.finish(root);
        assert_eq!(stats.linked, 6);
        assert_eq!(stats.dirs, 3);
        assert_eq!(stats.files, 3);
        assert_eq!(stats.unreachable, 2);
        assert_eq!(t.size[root as usize], 22);
        assert_eq!(t.size[a as usize], 15);
        assert_eq!(t.size[b as usize], 5);
        assert_eq!(t.path(4, '\\'), "a\\b\\f2");
        assert_eq!(t.children(a), &[f1, b]);
        assert_eq!(t.flags[orphan as usize] & flag::LINKED, 0);
        assert_eq!(t.flags[under_file as usize] & flag::LINKED, 0);
    }

    /// § 4.9, Files: the files inside a folder at every level, unreachable entries left out; a file has none.
    #[test]
    fn each_folder_counts_the_files_below_it() {
        let mut t = Tree::default();
        let root = add(&mut t, ".", 0, 0, true);
        let a = add(&mut t, "a", root, 0, true);
        let f1 = add(&mut t, "f1", a, 10, false);
        let b = add(&mut t, "b", a, 0, true);
        add(&mut t, "f2", b, 5, false);
        add(&mut t, "f3", root, 7, false);
        let empty = add(&mut t, "empty", root, 0, true);
        add(&mut t, "orphan", 99, 1000, false);
        assert_eq!(t.files_inside(root), None, "nothing counted before finish");
        t.finish(root);
        assert_eq!(t.files_inside(root), Some(3));
        assert_eq!(t.files_inside(a), Some(2));
        assert_eq!(t.files_inside(b), Some(1));
        assert_eq!(t.files_inside(empty), Some(0));
        assert_eq!(t.files_inside(f1), None, "a file has no file count");
    }

    #[test]
    fn the_file_count_costs_four_bytes_per_entry() {
        let mut t = Tree::default();
        let root = add(&mut t, ".", 0, 0, true);
        add(&mut t, "f", root, 1, false);
        t.finish(root);
        let with = t.heap_bytes();
        t.files = Vec::new();
        assert_eq!(with - t.heap_bytes(), t.len() * 4);
    }

    #[test]
    fn a_parent_cycle_is_not_counted() {
        let mut t = Tree::default();
        let root = add(&mut t, ".", 0, 0, true);
        // Two folders pointing at each other, off the root.
        let x = add(&mut t, "x", 2, 0, true);
        let _y = add(&mut t, "y", x, 3, true);
        let stats = t.finish(root);
        assert_eq!(stats.linked, 1);
        assert_eq!(stats.unreachable, 2);
        assert_eq!(t.size[root as usize], 0);
    }
}
