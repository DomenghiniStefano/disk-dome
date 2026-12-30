//! Editing a finished tree in place (`docs/architecture.md` › Keeping the model current): an action of the app, a change
//! the USN journal reports or a folder scanned again changes its entries and the totals of every folder above them at
//! once, with no new `finish`. The edits of the interface's file actions are in [`actions`].

mod actions;

pub use actions::{Arrived, Clusters, Replaced, Returning, file_name};

use crate::{Entry, NONE, Passed, Totals, Tree, flag};

/// A full array grows by this share of its length (and at least [`GROWTH_MIN`] slots): `Vec`'s doubling would add 4 to
/// 8 bytes per entry of 14 million on the first insert.
const GROWTH_SHARE: usize = 64;
const GROWTH_MIN: usize = 64;

/// Makes room for `extra` more items in `v`, by a share of its length rather than by doubling.
pub(crate) fn grow<T>(v: &mut Vec<T>, extra: usize) {
    if v.capacity() - v.len() < extra {
        v.reserve_exact(extra.max(v.len() / GROWTH_SHARE).max(GROWTH_MIN));
    }
}

#[derive(Debug, Clone, Copy)]
enum Way {
    Add,
    Take,
}

impl Tree {
    /// Takes entry `i` and everything below it out of the tree and lowers every folder above it. A file whose clusters
    /// were counted on this name and that keeps another name outside what is removed hands them to that name
    /// (`flag::EXTRA_LINK`), whose folders rise by them. Returns what was removed: its files, its size, and the size on
    /// disk really freed (bytes). The root and an entry not linked to it are left alone.
    pub fn remove(&mut self, i: u32) -> Totals {
        if i == self.root || !self.is_linked(i) {
            return Totals::default();
        }
        let amount = self.amount(i);
        let parent = self.parent[i as usize];
        self.detach(i);
        self.change_up(parent, amount, Way::Take);
        let gone = self.unlink_below(i, true);
        let mut kept = 0u64;
        for &node in &gone {
            let k = node as usize;
            if self.flags[k] & (flag::DIR | flag::EXTRA_LINK) != 0 {
                continue;
            }
            let other = self.names_like(node).next();
            if let Some(other) = other {
                kept += u64::from(self.alloc[k]);
                self.take_clusters(other, self.alloc[k]);
            }
        }
        self.generation += 1;
        Totals {
            files: u64::from(amount.files),
            size: amount.size,
            alloc: u64::from(amount.alloc).saturating_sub(kept) * u64::from(self.cluster_size),
        }
    }

    /// Gives entry `i` the name `name`, appended to the names' own edit page; a file's extension and category follow.
    pub fn rename(&mut self, i: u32, name: &str) {
        if !self.is_linked(i) {
            return;
        }
        let off = self.names.push(name.as_bytes());
        self.name_off[i as usize] = off;
        self.name_len[i as usize] = u16::try_from(name.len()).unwrap_or(u16::MAX);
        self.derive_renamed(i);
        self.generation += 1;
    }

    /// Moves entry `i` with everything below it into folder `parent`: the folders above its old place are lowered, those
    /// above the new one raised. The root, a move onto a file, into its own place or below itself are left alone.
    pub fn move_to(&mut self, i: u32, parent: u32) {
        let fits = self.is_linked(parent) && self.is_dir(parent) && !self.is_below(parent, i);
        if i == self.root || !self.is_linked(i) || !fits || self.parent[i as usize] == parent {
            return;
        }
        let amount = self.amount(i);
        let old = self.parent[i as usize];
        self.detach(i);
        self.change_up(old, amount, Way::Take);
        self.parent[i as usize] = parent;
        self.attach(parent, i);
        self.change_up(parent, amount, Way::Add);
        if self.is_dir(i) {
            self.derived.forget_folder_order();
        }
        self.generation += 1;
    }

    /// Adds `entry` under folder `parent` in a new slot and returns its index; its name is already in `names`. A folder
    /// comes in empty (no size, no clusters), a file raises every folder above it. `NONE` when `parent` is not a linked
    /// folder.
    pub fn insert(&mut self, parent: u32, entry: Entry) -> u32 {
        if !self.is_linked(parent) || !self.is_dir(parent) {
            return NONE;
        }
        let dir = entry.flags & flag::DIR != 0;
        let i = self.push_slot(Entry {
            parent,
            size: if dir { 0 } else { entry.size },
            alloc: if dir { 0 } else { entry.alloc },
            flags: entry.flags | flag::PRESENT | flag::LINKED,
            ..entry
        });
        self.attach(parent, i);
        self.change_up(parent, self.amount(i), Way::Add);
        self.generation += 1;
        i
    }

    /// Sets what entry `i` holds itself. A file's size and clusters change every folder above it; an extra link keeps
    /// no clusters, and a file with hard links (`flag::HARD_LINKS`) gives its other names the same size, date and
    /// attributes. A folder's size and clusters are its totals: only its date and attributes change.
    pub fn set_own(&mut self, i: u32, size: u64, alloc: u32, mtime: u32, attrs: u16) {
        if !self.is_linked(i) {
            return;
        }
        let k = i as usize;
        let linked_name = self.flags[k] & (flag::EXTRA_LINK | flag::HARD_LINKS) != 0;
        if !self.is_dir(i) {
            let extra = self.flags[k] & flag::EXTRA_LINK != 0;
            let others: Vec<u32> = if !extra && linked_name {
                self.names_like(i).collect()
            } else {
                Vec::new()
            };
            self.set_file_size(i, size, if extra { 0 } else { alloc });
            for &other in &others {
                (self.mtime[other as usize], self.attrs[other as usize]) = (mtime, attrs);
                self.set_file_size(other, size, 0);
            }
        }
        (self.mtime[k], self.attrs[k]) = (mtime, attrs);
        if linked_name {
            // The sorted list may hold this name or its others under their old fields.
            self.derived.forget_links();
        }
        self.generation += 1;
    }

    /// Replaces what folder `i` holds with what `from` holds below its folder `from_root` (a finished tree, the folder
    /// scanned again: F5, § 6.17). The new entries take new slots, their sizes on disk in this tree's clusters, and the
    /// folders above `i` change by the difference. The old content leaves whole: which name of a file counts its clusters
    /// is the new scan's to say.
    pub fn replace_subtree(&mut self, i: u32, from: &Tree, from_root: u32) {
        let source = from
            .flags
            .get(from_root as usize)
            .is_some_and(|&f| flag::is_linked_folder(f));
        if !self.is_linked(i) || !self.is_dir(i) || !source {
            return;
        }
        let before = self.amount(i);
        self.unlink_below(i, false);
        self.own_lists();
        self.child_end[i as usize] = self.child_start[i as usize];
        self.derived.forget_extensions();

        let mut order = Vec::new();
        from.visit_order(from_root, &mut order, |_| true);
        let (base, offsets) = self.copy_names_page(from, &order[1..]);
        let mut slot_of = vec![NONE; from.len()];
        slot_of[from_root as usize] = i;
        let mut copied = Vec::with_capacity(order.len());
        copied.push(i);
        for (&node, offset) in order[1..].iter().zip(offsets) {
            let k = node as usize;
            let parent = slot_of[from.parent[k] as usize];
            let slot = self.push_slot(Entry {
                name_off: base + offset,
                name_len: from.name_len[k],
                parent,
                size: from.size[k],
                alloc: self.clusters_of(from, node),
                mtime: from.mtime[k],
                ctime: from.ctime[k],
                flags: from.flags[k] | flag::PRESENT | flag::LINKED,
                attrs: from.attrs[k],
                security: from.security[k],
            });
            self.attach(parent, slot);
            slot_of[k] = slot;
            copied.push(slot);
        }
        self.mtime[i as usize] = from.mtime[from_root as usize];
        // The folder was listed this time: whether it could be is the new scan's to say.
        let unreadable = from.flags[from_root as usize] & flag::UNREADABLE;
        self.flags[i as usize] = (self.flags[i as usize] & !flag::UNREADABLE) | unreadable;
        self.sum_up(&copied);
        if i != self.root {
            let parent = self.parent[i as usize];
            self.change_up(parent, before, Way::Take);
            self.change_up(parent, self.amount(i), Way::Add);
        }
        self.generation += 1;
    }

    /// How many folders at or below folder `i` the walk could not list ([`flag::UNREADABLE`]): what a folder scanned
    /// again takes out of the drive's «folders not read» count.
    pub fn unreadable_below(&self, i: u32) -> u64 {
        if !self.is_linked(i) {
            return 0;
        }
        let mut order = Vec::new();
        self.visit_order(i, &mut order, |_| true);
        order
            .iter()
            .filter(|&&k| self.flags[k as usize] & flag::UNREADABLE != 0)
            .count() as u64
    }

    fn is_linked(&self, i: u32) -> bool {
        self.flags
            .get(i as usize)
            .is_some_and(|&f| flag::is_linked(f))
    }

    /// Whether `node` is `top` or below it.
    fn is_below(&self, node: u32, top: u32) -> bool {
        self.ancestors(node).any(|n| n == top)
    }

    /// What entry `i` adds to every folder above it: a folder its totals, a file its own size, clusters and 1.
    #[inline]
    pub(crate) fn amount(&self, i: u32) -> Passed {
        let k = i as usize;
        Passed {
            size: self.size[k],
            alloc: self.alloc[k],
            files: if self.is_dir(i) { self.files[k] } else { 1 },
        }
    }

    /// Entry `k`'s size, clusters and files as the arrays hold them.
    #[inline]
    pub(crate) fn totals_at(&self, k: usize) -> Passed {
        Passed {
            size: self.size[k],
            alloc: self.alloc[k],
            files: self.files[k],
        }
    }

    #[inline]
    pub(crate) fn set_totals_at(&mut self, k: usize, totals: Passed) {
        (self.size[k], self.alloc[k], self.files[k]) = (totals.size, totals.alloc, totals.files);
    }

    /// Adds `amount` to, or takes it from, `folder` and every folder above it up to the root.
    fn change_up(&mut self, folder: u32, amount: Passed, way: Way) {
        let mut node = folder;
        loop {
            let k = node as usize;
            let mut totals = self.totals_at(k);
            match way {
                Way::Add => totals.add(amount),
                Way::Take => totals = totals.saturating_sub(amount),
            }
            self.set_totals_at(k, totals);
            if node == self.root {
                return;
            }
            node = self.parent[k];
        }
    }

    /// Extra link `i` becomes the name that counts its file's `clusters`.
    fn take_clusters(&mut self, i: u32, clusters: u32) {
        let k = i as usize;
        self.flags[k] &= !flag::EXTRA_LINK;
        self.alloc[k] = clusters;
        let raise = Passed {
            alloc: clusters,
            ..Passed::default()
        };
        self.change_up(self.parent[k], raise, Way::Add);
    }

    /// File `i` gets `size` and `clusters`, and the folders above it the difference.
    fn set_file_size(&mut self, i: u32, size: u64, clusters: u32) {
        let parent = self.parent[i as usize];
        self.change_up(parent, self.amount(i), Way::Take);
        (self.size[i as usize], self.alloc[i as usize]) = (size, clusters);
        self.change_up(parent, self.amount(i), Way::Add);
    }

    /// Unlinks everything below `top` (and `top` itself when `with_top`), returning it; their own lists stay as they
    /// were, so a removed folder still sums to zeros in a filter's pass over an older folder order.
    fn unlink_below(&mut self, top: u32, with_top: bool) -> Vec<u32> {
        let mut below = Vec::new();
        self.visit_order(top, &mut below, |_| true);
        if !with_top {
            below.remove(0);
        }
        for &node in &below {
            self.flags[node as usize] &= !(flag::PRESENT | flag::LINKED);
        }
        below
    }

    /// Fills `child_end` the first time a list changes: until then every list ends where the next begins.
    fn own_lists(&mut self) {
        if self.child_end.is_empty() && self.child_start.len() == self.len() + 1 {
            self.child_end = self.child_start[1..].to_vec();
        }
    }

    /// Takes `i` out of its parent's list, keeping the others in order.
    fn detach(&mut self, i: u32) {
        self.own_lists();
        let p = self.parent[i as usize] as usize;
        let (start, end) = (self.child_start[p] as usize, self.child_end[p] as usize);
        if let Some(at) = self.children[start..end].iter().position(|&c| c == i) {
            self.children.copy_within(start + at + 1..end, start + at);
            self.child_end[p] -= 1;
        }
    }

    /// Appends `child` to `parent`'s list. A list not at the end of `children` moves there first: the next additions to
    /// the same folder then cost nothing, and its old place is left unused until the next `finish`.
    fn attach(&mut self, parent: u32, child: u32) {
        self.own_lists();
        let p = parent as usize;
        let (start, end) = (self.child_start[p] as usize, self.child_end[p] as usize);
        if end != self.children.len() {
            grow(&mut self.children, end - start + 1);
            let moved = self.children.len();
            self.children.extend_from_within(start..end);
            self.child_start[p] = moved as u32;
        }
        grow(&mut self.children, 1);
        self.children.push(child);
        self.child_end[p] = self.children.len() as u32;
    }

    /// Appends `entry` in a new slot with an empty list of children, every array grown by a share of its length.
    fn push_slot(&mut self, entry: Entry) -> u32 {
        self.own_lists();
        grow(&mut self.name_off, 1);
        grow(&mut self.name_len, 1);
        grow(&mut self.parent, 1);
        grow(&mut self.size, 1);
        grow(&mut self.alloc, 1);
        grow(&mut self.mtime, 1);
        grow(&mut self.ctime, 1);
        grow(&mut self.flags, 1);
        grow(&mut self.attrs, 1);
        grow(&mut self.security, 1);
        grow(&mut self.files, 1);
        grow(&mut self.child_start, 1);
        grow(&mut self.child_end, 1);
        let i = self.push(entry);
        self.files.push(0);
        let end = self.children.len() as u32;
        // `child_start` keeps its one extra element last.
        self.child_start.insert(i as usize, end);
        self.child_end.push(end);
        self.derive_pushed(i);
        i
    }

    /// Entry `node` of `from`'s clusters, in this tree's clusters.
    fn clusters_of(&self, from: &Tree, node: u32) -> u32 {
        let clusters = from.alloc[node as usize];
        if from.cluster_size == self.cluster_size || self.cluster_size == 0 {
            return clusters;
        }
        crate::clusters(from.alloc_bytes(node), self.cluster_size)
    }

    /// Copies the names of `from`'s entries `nodes` into one new page of this tree's names: the page's offset, and
    /// each name's offset in the page.
    fn copy_names_page(&mut self, from: &Tree, nodes: &[u32]) -> (u32, Vec<u32>) {
        let mut page = Vec::new();
        let mut offsets = Vec::with_capacity(nodes.len());
        for &node in nodes {
            offsets.push(page.len() as u32);
            page.extend_from_slice(from.name_bytes(node));
        }
        (self.names.push_page(page), offsets)
    }
}

#[cfg(test)]
mod tests {
    use super::{GROWTH_SHARE, grow};
    use crate::testing::add;
    use crate::{Entry, FileCategory, Filter, FilteredTotals, NONE, Totals, Tree, flag, stats};

    /// A small deterministic generator (xorshift64): the sequence of edits is random but the same on every run.
    struct Rng(u64);

    impl Rng {
        fn below(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % n as u64) as usize
        }
    }

    const EXTENSIONS: [&str; 5] = ["mp4", "txt", "dll", "zip", ""];

    fn empty() -> Tree {
        // Sizes on disk in bytes equal the clusters, so the statistics see them.
        Tree {
            cluster_size: 1,
            ..Tree::default()
        }
    }

    fn linked(t: &Tree, keep: impl Fn(u32) -> bool) -> Vec<u32> {
        (0..t.len() as u32)
            .filter(|&i| t.flags[i as usize] & flag::LINKED != 0 && keep(i))
            .collect()
    }

    fn pick(rng: &mut Rng, from: &[u32]) -> u32 {
        from.get(rng.below(from.len().max(1)))
            .copied()
            .unwrap_or(NONE)
    }

    fn name(rng: &mut Rng, n: usize) -> String {
        format!("e{n}.{}", EXTENSIONS[rng.below(EXTENSIONS.len())])
    }

    /// A finished drive of 200 random entries, a few files with a second name elsewhere.
    fn random_drive(rng: &mut Rng) -> Tree {
        let mut t = empty();
        let root = add(&mut t, ".", 0, 0, true);
        let mut folders = vec![root];
        for n in 0..200 {
            let parent = pick(rng, &folders);
            let dir = rng.below(10) < 3;
            let size = rng.below(1000) as u64;
            let i = add(&mut t, &name(rng, n), parent, size, dir);
            if dir {
                folders.push(i);
            } else if rng.below(10) == 0 {
                t.flags[i as usize] |= flag::HARD_LINKS;
                let link = add(
                    &mut t,
                    &format!("link{n}"),
                    pick(rng, &folders),
                    size,
                    false,
                );
                t.flags[link as usize] |= flag::EXTRA_LINK | flag::HARD_LINKS;
                t.alloc[link as usize] = 0;
            }
        }
        t.finish(root);
        t
    }

    /// One random edit of a linked entry.
    fn random_edit(t: &mut Tree, rng: &mut Rng, n: usize) {
        let entries = linked(t, |i| i != t.root);
        let folders = linked(t, |i| t.is_dir(i));
        match rng.below(6) {
            0 => {
                t.remove(pick(rng, &entries));
            }
            1 => {
                let new = name(rng, n);
                t.rename(pick(rng, &entries), &new);
            }
            2 => t.move_to(pick(rng, &entries), pick(rng, &folders)),
            3 | 4 => {
                let new = name(rng, n);
                let name_off = t.names.push(new.as_bytes());
                let size = rng.below(1000) as u64;
                t.insert(
                    pick(rng, &folders),
                    Entry {
                        name_off,
                        name_len: new.len() as u16,
                        size,
                        alloc: size as u32,
                        flags: if rng.below(2) == 0 { flag::DIR } else { 0 },
                        ..Entry::default()
                    },
                );
            }
            _ => {
                let size = rng.below(1000) as u64;
                t.set_own(
                    pick(rng, &entries),
                    size,
                    size as u32,
                    rng.below(100) as u32,
                    0,
                );
            }
        }
    }

    /// `t`'s entries handed over as a scanner hands them, and finished afresh.
    fn rebuilt(t: &Tree) -> Tree {
        let mut fresh = empty();
        fresh.names.push_page(t.names.bytes().collect());
        for i in 0..t.len() {
            fresh.push(Entry {
                name_off: t.name_off[i],
                name_len: t.name_len[i],
                parent: t.parent[i],
                size: t.size[i],
                alloc: t.alloc[i],
                mtime: t.mtime[i],
                ctime: t.ctime[i],
                flags: t.flags[i] & !flag::LINKED,
                attrs: t.attrs[i],
                security: t.security[i],
            });
        }
        fresh.finish(t.root);
        fresh
    }

    /// Runs 400 random edits on a random drive, calling `check` with the edited tree and its rebuild every 10.
    fn after_random_edits(check: impl Fn(&Tree, &Tree)) {
        let mut rng = Rng(0x2545_f491_4f6c_dd1d);
        let mut t = random_drive(&mut rng);
        // The derived data exists before the edits, so they must keep it right.
        FilteredTotals::default().compute(&t, &Filter::default());
        for n in 0..400 {
            random_edit(&mut t, &mut rng, 1000 + n);
            if n % 10 == 9 {
                check(&t, &rebuilt(&t));
            }
        }
    }

    #[test]
    fn random_edits_leave_the_tree_a_fresh_finish_would_build() {
        after_random_edits(|t, fresh| {
            for i in 0..t.len() as u32 {
                let k = i as usize;
                let at = t.path(i, '\\');
                assert_eq!(t.flags[k], fresh.flags[k], "flags of {at}");
                if t.flags[k] & flag::LINKED == 0 {
                    continue;
                }
                assert_eq!(t.name(i), fresh.name(i));
                assert_eq!(
                    (t.size[k], t.alloc[k], t.files_inside(i)),
                    (fresh.size[k], fresh.alloc[k], fresh.files_inside(i)),
                    "totals of {at}"
                );
                let (mut mine, mut theirs) = (t.children(i).to_vec(), fresh.children(i).to_vec());
                mine.sort_unstable();
                theirs.sort_unstable();
                assert_eq!(mine, theirs, "children of {at}");
            }
        });
    }

    #[test]
    fn filtered_totals_and_statistics_after_edits_equal_a_rebuild() {
        let filter = Filter {
            size: 100..=800,
            categories: vec![FileCategory::Video, FileCategory::Document],
            ..Filter::default()
        };
        after_random_edits(|t, fresh| {
            let (mut mine, mut theirs) = (FilteredTotals::default(), FilteredTotals::default());
            mine.compute(t, &filter);
            theirs.compute(fresh, &filter);
            for i in linked(t, |_| true) {
                let k = i as usize;
                assert_eq!(mine.passed[k], theirs.passed[k], "{}", t.path(i, '\\'));
            }
            assert_eq!(stats(t), stats(fresh));
            assert_eq!(mine.stats(t), theirs.stats(fresh));
        });
    }

    /// `.` holding `A\f.dll` (the name counting the clusters) and `B\g.dll`, another name of the same file.
    fn linked_file() -> (Tree, u32, u32) {
        let mut t = empty();
        let root = add(&mut t, ".", 0, 0, true);
        let a = add(&mut t, "A", root, 0, true);
        let b = add(&mut t, "B", root, 0, true);
        let first = add(&mut t, "f.dll", a, 8, false);
        let other = add(&mut t, "g.dll", b, 8, false);
        t.flags[first as usize] |= flag::HARD_LINKS;
        t.flags[other as usize] |= flag::HARD_LINKS | flag::EXTRA_LINK;
        t.alloc[other as usize] = 0;
        t.finish(root);
        (t, first, other)
    }

    #[test]
    fn removing_the_first_name_hands_its_clusters_to_the_next() {
        let (mut t, first, other) = linked_file();
        let b = t.parent[other as usize] as usize;
        let freed = t.remove(first);
        assert_eq!(
            freed,
            Totals {
                files: 1,
                size: 8,
                alloc: 0
            },
            "the clusters stay on disk under the other name"
        );
        assert_eq!(t.alloc[other as usize], 8);
        assert_eq!(t.flags[other as usize] & flag::EXTRA_LINK, 0);
        assert_eq!(t.alloc[b], 8);
        assert_eq!((t.size[t.root as usize], t.alloc[t.root as usize]), (8, 8));
    }

    #[test]
    fn a_changed_file_gives_its_other_names_the_same_size() {
        let (mut t, first, other) = linked_file();
        t.set_own(first, 20, 20, 7, 0);
        assert_eq!((t.size[other as usize], t.alloc[other as usize]), (20, 0));
        assert_eq!(t.mtime[other as usize], 7);
        assert_eq!(
            (t.size[t.root as usize], t.alloc[t.root as usize]),
            (40, 20)
        );
    }

    #[test]
    fn a_rename_that_changes_the_category_moves_the_file_to_its_new_row() {
        let mut t = empty();
        let root = add(&mut t, ".", 0, 0, true);
        let file = add(&mut t, "notes.txt", root, 10, false);
        t.finish(root);
        assert_eq!(stats(&t).category(FileCategory::Document).files, 1);
        t.rename(file, "clip.MP4");
        assert_eq!(t.name(file), "clip.MP4");
        let after = stats(&t);
        assert_eq!(after.category(FileCategory::Document).files, 0);
        assert_eq!(after.category(FileCategory::Video).files, 1);
    }

    #[test]
    fn a_folder_that_keeps_growing_moves_its_list_once() {
        let mut t = empty();
        let root = add(&mut t, ".", 0, 0, true);
        let a = add(&mut t, "A", root, 0, true);
        let b = add(&mut t, "B", root, 0, true);
        add(&mut t, "a1", a, 1, false);
        add(&mut t, "b1", b, 1, false);
        t.finish(root);
        let file = |t: &mut Tree, parent: u32, name: &str| {
            let name_off = t.names.push(name.as_bytes());
            t.insert(
                parent,
                Entry {
                    name_off,
                    name_len: name.len() as u16,
                    size: 1,
                    alloc: 1,
                    ..Entry::default()
                },
            )
        };
        file(&mut t, a, "a2");
        let after_move = t.children.len();
        for n in 3..10 {
            file(&mut t, a, &format!("a{n}"));
        }
        assert_eq!(
            t.children.len(),
            after_move + 7,
            "one slot per file once at the end"
        );
        let names: Vec<&str> = t.children(a).iter().map(|&c| t.name(c)).collect();
        assert_eq!(
            names,
            ["a1", "a2", "a3", "a4", "a5", "a6", "a7", "a8", "a9"]
        );
        let b_names: Vec<&str> = t.children(b).iter().map(|&c| t.name(c)).collect();
        assert_eq!(b_names, ["b1"], "the next list is untouched");
        assert_eq!(t.files_inside(root), Some(10));
    }

    #[test]
    fn a_folder_cannot_move_below_itself() {
        let mut t = empty();
        let root = add(&mut t, ".", 0, 0, true);
        let a = add(&mut t, "A", root, 0, true);
        let inner = add(&mut t, "inner", a, 0, true);
        add(&mut t, "f", inner, 5, false);
        t.finish(root);
        let before = t.generation();
        t.move_to(a, inner);
        assert_eq!(t.parent[a as usize], root);
        assert_eq!(t.size[a as usize], 5);
        assert_eq!(t.generation(), before, "nothing changed");
        t.move_to(inner, root);
        assert_eq!((t.size[a as usize], t.size[root as usize]), (0, 5));
        assert!(t.generation() > before);
    }

    #[test]
    fn a_folder_scanned_again_takes_the_new_content() {
        let mut t = empty();
        let root = add(&mut t, ".", 0, 0, true);
        let downloads = add(&mut t, "Downloads", root, 0, true);
        add(&mut t, "old.zip", downloads, 100, false);
        add(&mut t, "keep.txt", root, 7, false);
        t.finish(root);
        // The new scan counts 4-byte clusters: this tree counts single bytes.
        let mut scan = Tree {
            cluster_size: 4,
            ..Tree::default()
        };
        let top = add(&mut scan, "C:\\Downloads", 0, 0, true);
        let sub = add(&mut scan, "sub", top, 0, true);
        let new = add(&mut scan, "new.mp4", sub, 30, false);
        scan.alloc[new as usize] = 8;
        scan.finish(top);
        t.replace_subtree(downloads, &scan, top);
        assert_eq!(
            t.name(downloads),
            "Downloads",
            "the folder keeps its own name"
        );
        let names: Vec<&str> = t.children(downloads).iter().map(|&c| t.name(c)).collect();
        assert_eq!(names, ["sub"]);
        assert_eq!(
            (t.size[downloads as usize], t.alloc[downloads as usize]),
            (30, 32)
        );
        assert_eq!((t.size[root as usize], t.files_inside(root)), (37, Some(2)));
        let fresh = rebuilt(&t);
        assert_eq!(fresh.alloc[root as usize], t.alloc[root as usize]);
    }

    #[test]
    fn a_folder_scanned_again_counts_its_own_unreadable_folders() {
        let mut t = empty();
        let root = add(&mut t, ".", 0, 0, true);
        let downloads = add(&mut t, "Downloads", root, 0, true);
        let locked = add(&mut t, "locked", downloads, 0, true);
        let other = add(&mut t, "other", root, 0, true);
        t.flags[locked as usize] |= flag::UNREADABLE;
        t.flags[other as usize] |= flag::UNREADABLE;
        t.finish(root);
        assert_eq!(
            (t.unreadable_below(root), t.unreadable_below(downloads)),
            (2, 1)
        );

        let mut scan = empty();
        let top = add(&mut scan, "C:\\Downloads", 0, 0, true);
        let first = add(&mut scan, "a", top, 0, true);
        let second = add(&mut scan, "b", top, 0, true);
        scan.flags[first as usize] |= flag::UNREADABLE;
        scan.flags[second as usize] |= flag::UNREADABLE;
        scan.finish(top);
        t.replace_subtree(downloads, &scan, top);
        assert_eq!(
            (t.unreadable_below(root), t.unreadable_below(downloads)),
            (3, 2),
            "the old folder's one out, the new two in"
        );
    }

    #[test]
    fn a_folder_read_again_clears_its_own_unreadable_mark() {
        let mut t = empty();
        let root = add(&mut t, ".", 0, 0, true);
        let downloads = add(&mut t, "Downloads", root, 0, true);
        t.flags[downloads as usize] |= flag::UNREADABLE;
        t.finish(root);
        let mut scan = empty();
        let top = add(&mut scan, "C:\\Downloads", 0, 0, true);
        scan.finish(top);
        t.replace_subtree(downloads, &scan, top);
        assert_eq!(t.unreadable_below(downloads), 0);
    }

    /// The write lock F5's swap holds on the interface's thread (`docs/architecture.md` › Keeping the model current): a folder of
    /// [`SWAP_ENTRIES`] entries replaced in a tree of as many more. Run on demand, in release:
    /// `cargo test -p diskdome-core --release -- --ignored swap_time --nocapture`.
    #[test]
    #[ignore = "a measurement: run on demand, in release"]
    fn swap_time() {
        const SWAP_ENTRIES: u32 = 1_000_000;
        const PER_FOLDER: u32 = 1_000;
        let fill = |tree: &mut Tree, top: u32| {
            let mut folder = top;
            for n in 0..SWAP_ENTRIES {
                if n % PER_FOLDER == 0 {
                    folder = add(tree, "d", top, 0, true);
                } else {
                    add(tree, "f.txt", folder, 1, false);
                }
            }
        };
        let mut t = empty();
        let root = add(&mut t, ".", 0, 0, true);
        let big = add(&mut t, "big", root, 0, true);
        fill(&mut t, big);
        let rest = add(&mut t, "rest", root, 0, true);
        fill(&mut t, rest);
        t.finish(root);
        let mut scan = empty();
        let top = add(&mut scan, "C:\\big", 0, 0, true);
        fill(&mut scan, top);
        scan.finish(top);
        let start = std::time::Instant::now();
        t.replace_subtree(big, &scan, top);
        let took = start.elapsed();
        println!(
            "swap of {SWAP_ENTRIES} entries: {took:?}, {} slots after",
            t.len()
        );
    }

    #[test]
    fn a_full_array_grows_by_a_share_of_its_length() {
        let len = 100 * GROWTH_SHARE;
        let mut v = vec![0u32; len];
        grow(&mut v, 1);
        assert!(v.capacity() > len);
        assert!(v.capacity() < len + 2 * (len / GROWTH_SHARE), "not doubled");
    }
}
