//! Explore's tree rows over a scanned tree (`docs/screens.md` § 4.9, § 4.3, § 6.2): the entries in view as one flat
//! list, a folder's children right after it, each level sorted the same way (size, largest first, by default). Nothing
//! is stored per row: the rows are found from which folders are open and how many rows each open folder's subtree
//! takes, so a row, its folder and an entry's row are found by walking down the open levels, and opening or closing a
//! folder only adds to the counts of the folders above it. A folder's children are read and sorted when it opens, or,
//! under a Num *, when a row under it is first asked for: Num * on a drive's root opens fourteen million rows without
//! touching them (decision of 2026-12-27, card 253). Pure Rust over `diskdome_core::Tree`, read in place through the
//! `SharedTree` the interface edits: each public call takes the read lock once and passes the tree down, since a second
//! read on the same thread can wait forever behind a writer queued in between. The Slint `Model` built on it is
//! `crate::explore`.
//!
//! Under the filters (§ 6.6, What changes) the rows are what passes: a folder shows when a file inside passes, each
//! level is sorted by what passes inside its folders, and a folder opened whole (Num *) counts only what passes
//! ([`RowFilter`], made on the filters' worker, `crate::filters`).
//!
//! The Kit's tree (`kit_tree::FakeTree`) walks a handful of entries by their parent index, which is quadratic and keeps
//! an open flag per entry; a scanned tree has CSR children and millions of entries, so this walk is its own.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::{Arc, PoisonError, RwLockReadGuard};

use diskdome_core::{FilteredTotals, SharedTree, Tree, flag};

/// What a level is sorted by (§ 4.3). The share of the folder sorts as the size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Size,
    Allocated,
    /// The files inside a folder; files have none and go last.
    Files,
    Modified,
    Created,
}

/// A sort: its key and its way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sort {
    pub key: SortKey,
    pub descending: bool,
}

impl Sort {
    /// § 4.3: size, largest first.
    pub const DEFAULT: Self = Self {
        key: SortKey::Size,
        descending: true,
    };
}

/// Where a row is in the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// The entry it shows.
    pub entry: u32,
    pub depth: u32,
    /// The row of its folder; `None` at the top.
    pub parent: Option<usize>,
    /// Its folder's entry; `None` at the top.
    pub folder: Option<u32>,
}

/// The shared tree under its read lock. A lock poisoned by a panicking edit is read as it is: the edit that panicked
/// left at worst a wrong total, which a view may show, never a broken index.
pub fn read(tree: &SharedTree) -> RwLockReadGuard<'_, Tree> {
    tree.read().unwrap_or_else(PoisonError::into_inner)
}

/// Whether `entry` is still in the tree: an edit of the model that took it out (`Tree::remove`) cleared its link to the
/// root.
pub fn in_tree(tree: &Tree, entry: u32) -> bool {
    tree.flags
        .get(entry as usize)
        .is_some_and(|flags| flags & flag::LINKED != 0)
}

/// What an entry adds up to in view (§ 6.6, What changes): its own figures, or under a filter what passes inside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Figures {
    pub size: u64,
    /// Size on disk, bytes.
    pub alloc: u64,
    /// The files inside a folder at every level; `None` for a file.
    pub files: Option<u32>,
}

/// `entry`'s [`Figures`] in `tree`, under `totals` when a filter applies.
pub fn figures(tree: &Tree, totals: Option<&FilteredTotals>, entry: u32) -> Figures {
    let at = entry as usize;
    let all = tree.files_inside(entry);
    match totals.and_then(|totals| totals.passed.get(at)) {
        Some(passed) => Figures {
            size: passed.size,
            alloc: u64::from(passed.alloc) * u64::from(tree.cluster_size),
            files: all.map(|_| passed.files),
        },
        None => Figures {
            size: tree.size[at],
            alloc: tree.alloc_bytes(entry),
            files: all,
        },
    }
}

/// What the filters keep of one tree: which entries stay with their totals (`FilteredTotals`, which the map dims by and
/// the File list lists from), and the folders that stay under each folder, for the rows of a folder opened whole.
pub struct RowFilter {
    pub totals: Arc<FilteredTotals>,
    /// As `TreeRows::folders_below`, counting only the folders that stay.
    folders_below: Vec<(u32, u32)>,
}

impl RowFilter {
    /// One pass over the folders that stay: the filters' worker makes it, never the interface's thread.
    pub fn new(tree: &Tree, totals: Arc<FilteredTotals>) -> Self {
        let folders_below = folders_below(tree, |folder| totals.passes(folder));
        Self {
            totals,
            folders_below,
        }
    }
}

/// An open folder whose children were read: them, in the current sort, and the rows under each.
struct Level {
    children: Vec<u32>,
    /// `before[i]`: the rows of `children[..i]` and of everything open under them; the last one counts them all.
    before: Vec<u32>,
}

impl Level {
    /// The folder's own row and every row under it.
    fn rows(&self) -> u32 {
        self.before
            .last()
            .map_or(1, |&below| below.saturating_add(1))
    }
}

/// Which folders are open, and the levels read so far.
#[derive(Default)]
struct Open {
    /// One bit per entry: the folder shows its children. Set only on the top entry and on children of a read level,
    /// so the folders under an unread one are all clear.
    bits: Vec<u64>,
    /// The open folders whose children were read, by entry. An open folder without one was opened whole (Num *): every
    /// folder under it is open, its rows are its whole subtree, and its children are read when a row under it is first
    /// asked for. A map, not an array per entry: a few levels are read out of millions of folders.
    levels: HashMap<u32, Level>,
}

impl Open {
    fn is(&self, entry: u32) -> bool {
        let (word, bit) = bit_of(entry);
        self.bits.get(word).is_some_and(|w| (w >> bit) & 1 != 0)
    }

    fn set(&mut self, entry: u32) {
        let (word, bit) = bit_of(entry);
        if let Some(w) = self.bits.get_mut(word) {
            *w |= 1 << bit;
        }
    }

    fn clear(&mut self, entry: u32) {
        let (word, bit) = bit_of(entry);
        if let Some(w) = self.bits.get_mut(word) {
            *w &= !(1 << bit);
        }
    }
}

/// The word and the bit of `entry` in `Open::bits`.
fn bit_of(entry: u32) -> (usize, u32) {
    ((entry / u64::BITS) as usize, entry % u64::BITS)
}

/// The rows in view of one scanned tree, and their sort.
pub struct TreeRows {
    tree: SharedTree,
    sort: Sort,
    /// The folders under each folder at every level, `(folder, count)` sorted by folder: with the files inside, the
    /// rows of a folder opened whole. Shared by the rows of the same tree under another filter.
    folders_below: Arc<Vec<(u32, u32)>>,
    /// The tree's generation `folders_below` was counted on: after an edit they are counted again.
    generation: u64,
    /// What the filters keep (§ 6.6); none: every entry.
    filter: Option<Arc<RowFilter>>,
    /// Behind a `RefCell` because reading a row reads the levels a Num * left unread.
    open: RefCell<Open>,
}

impl TreeRows {
    /// The drive's root, open on its children (§ 2.1: «v C:\» first, its folders under it). One pass over every entry
    /// (`folders_below`): Explore builds it on the scan's worker (`explore::prepare`).
    pub fn new(tree: SharedTree) -> Self {
        let (folders_below, generation) = {
            let tree = read(&tree);
            (folders_below(&tree, |_| true), tree.generation())
        };
        Self::build(tree, Arc::new(folders_below), generation, None)
    }

    /// The rows of `tree` under `filter`, its root open on its children.
    fn build(
        tree: SharedTree,
        folders_below: Arc<Vec<(u32, u32)>>,
        generation: u64,
        filter: Option<Arc<RowFilter>>,
    ) -> Self {
        let words = read(&tree).len().div_ceil(u64::BITS as usize);
        let mut rows = Self {
            folders_below,
            generation,
            filter,
            open: RefCell::new(Open {
                bits: vec![0; words],
                levels: HashMap::new(),
            }),
            tree,
            sort: Sort::DEFAULT,
        };
        let shared = rows.tree.clone();
        let tree = read(&shared);
        if !tree.is_empty() && rows.opens(&tree, tree.root) {
            rows.open_one(&tree, tree.root);
        }
        drop(tree);
        rows
    }

    /// What the filters keep of these rows; none without a filter.
    pub fn filter(&self) -> Option<&RowFilter> {
        self.filter.as_deref()
    }

    /// The totals the rows show under the filter; none without one.
    pub fn totals(&self) -> Option<&FilteredTotals> {
        self.filter().map(|filter| &*filter.totals)
    }

    /// Whether `entry` has a row under the filter: what passes (§ 6.6); every entry without a filter.
    fn shows(&self, entry: u32) -> bool {
        self.totals().is_none_or(|totals| totals.passes(entry))
    }

    /// Whether `entry` is a match of its own, not a folder kept only on the way to one (§ 6.6, Search: `ink-faint`).
    pub fn matched(&self, entry: u32) -> bool {
        self.totals().is_none_or(|totals| totals.matched(entry))
    }

    /// The tree these rows are of, to tell it from another scan's.
    pub fn shared(&self) -> &SharedTree {
        &self.tree
    }

    /// The tree under its read lock: never held across another call of these rows.
    pub fn tree(&self) -> RwLockReadGuard<'_, Tree> {
        read(&self.tree)
    }

    pub fn len(&self) -> usize {
        self.len_in(&self.tree())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn sort(&self) -> Sort {
        self.sort
    }

    /// Where `row` is: down from the top, at each open folder the child whose rows hold it.
    pub fn locate(&self, row: usize) -> Option<Place> {
        self.locate_in(&self.tree(), row)
    }

    /// The entry row `row` shows.
    pub fn entry(&self, row: usize) -> Option<u32> {
        self.locate(row).map(|place| place.entry)
    }

    pub fn depth(&self, row: usize) -> u32 {
        self.locate(row).map_or(0, |place| place.depth)
    }

    /// The row of `row`'s folder; `None` at the top.
    pub fn parent(&self, row: usize) -> Option<usize> {
        self.locate(row).and_then(|place| place.parent)
    }

    pub fn expanded(&self, row: usize) -> bool {
        self.entry(row).is_some_and(|entry| self.is_open(entry))
    }

    /// Whether `row` is a folder with something in it: it has a chevron.
    pub fn expandable(&self, row: usize) -> bool {
        let tree = self.tree();
        self.locate_in(&tree, row)
            .is_some_and(|place| self.opens(&tree, place.entry))
    }

    /// The row showing `entry`, if it is in view: every folder above it open, its row counted down from the top.
    pub fn row_of(&self, entry: u32) -> Option<usize> {
        let tree = self.tree();
        let mut chain = vec![entry];
        let mut node = entry;
        while node != tree.root {
            let folder = *tree.parent.get(node as usize)?;
            if folder == node || chain.len() > tree.len() || !self.is_open(folder) {
                return None;
            }
            chain.push(folder);
            node = folder;
        }
        let mut row = 0;
        for pair in chain.windows(2).rev() {
            let (child, folder) = (pair[0], pair[1]);
            let before = self.with_level(&tree, folder, |level| {
                let at = position(&tree, self.totals(), self.sort, &level.children, child)?;
                level.before.get(at).copied()
            })??;
            row += 1 + before as usize;
        }
        Some(row)
    }

    /// The entries of `row`'s level (Ctrl+A, § 6.1): its folder's children, all in view since the folder is open, or
    /// the top row alone.
    pub fn level_entries(&self, row: usize) -> Vec<u32> {
        let tree = self.tree();
        match self.locate_in(&tree, row) {
            Some(Place {
                folder: Some(folder),
                ..
            }) => tree
                .children(folder)
                .iter()
                .copied()
                .filter(|&child| self.shows(child))
                .collect(),
            Some(place) => vec![place.entry],
            None => Vec::new(),
        }
    }

    /// Opens the folder at `row`: its children, sorted, come right after it. False when there is nothing to open.
    pub fn expand(&mut self, row: usize) -> bool {
        let shared = self.tree.clone();
        let tree = read(&shared);
        let Some(entry) = self.locate_in(&tree, row).map(|place| place.entry) else {
            return false;
        };
        if self.is_open(entry) || !self.opens(&tree, entry) {
            return false;
        }
        let added = self.open_one(&tree, entry);
        self.grow(&tree, entry, i64::from(added));
        true
    }

    /// Closes the folder at `row`: everything under it leaves the view. False when it was not open.
    pub fn collapse(&mut self, row: usize) -> bool {
        let shared = self.tree.clone();
        let tree = read(&shared);
        let Some(entry) = self.locate_in(&tree, row).map(|place| place.entry) else {
            return false;
        };
        if !self.is_open(entry) {
            return false;
        }
        let rows = self.rows_of(&tree, entry);
        self.close_under(entry);
        self.open.get_mut().clear(entry);
        self.grow(&tree, entry, 1 - i64::from(rows));
        true
    }

    /// Opens the folder at `row` and every folder under it (Num *): open with no level read, its rows its whole
    /// subtree, whatever its size.
    pub fn expand_all(&mut self, row: usize) {
        let shared = self.tree.clone();
        let tree = read(&shared);
        let Some(entry) = self.locate_in(&tree, row).map(|place| place.entry) else {
            return;
        };
        if !self.opens(&tree, entry) {
            return;
        }
        let delta = i64::from(self.whole(&tree, entry)) - i64::from(self.rows_of(&tree, entry));
        self.close_under(entry);
        self.open.get_mut().set(entry);
        self.grow(&tree, entry, delta);
    }

    /// Sorts every level by `sort` (§ 4.3: the tree sorts every level the same way); the open folders stay open. Only
    /// the levels read so far are sorted again; the others are read in the new sort.
    pub fn sort_by(&mut self, sort: Sort) {
        self.sort = sort;
        let shared = self.tree.clone();
        let tree = read(&shared);
        let folders: Vec<u32> = self.open.get_mut().levels.keys().copied().collect();
        for folder in folders {
            let level = {
                let open = self.open.borrow();
                self.level(&tree, folder, |child| self.rows_in(&tree, &open, child))
            };
            self.open.get_mut().levels.insert(folder, level);
        }
    }

    /// The same tree's rows after an edit of the model (`docs/architecture.md` › Keeping the model current): the folder
    /// counts read again, the sort kept, and every folder that was open and is still in the tree open again, one opened
    /// whole (Num *) whole again.
    // shortcut: a folder closed inside a Num * subtree opens again with it; keeping it
    // closed needs the closed ones remembered, when the live updates (App 25) make refreshes frequent.
    pub fn refreshed(&self) -> Self {
        self.reopened(self.fresh(self.filter.clone()))
    }

    /// The same tree's rows under `filter` (none: no filter), the sort kept and every folder that was open and still
    /// shows open again; the folder counts are read again only when the tree was edited since.
    pub fn filtered(&self, filter: Option<Arc<RowFilter>>) -> Self {
        self.reopened(self.fresh(filter))
    }

    /// Lets go of the filter, and with it its totals: rows kept only to be opened again under another filter
    /// ([`filtered`](Self::filtered) reads only their open folders and their sort), as Explore keeps the rows before a
    /// name search (§ 6.6). Their levels still list what the filter let through, so they are no rows to show.
    pub(crate) fn drop_filter(&mut self) {
        self.filter = None;
    }

    /// [`refreshed`](Self::refreshed) for rows kept beside `current`, rows of the same tree refreshed already: the
    /// folder counts are `current`'s, not read again over every entry.
    pub(crate) fn refreshed_beside(&self, current: &Self) -> Self {
        self.reopened(Self::build(
            self.tree.clone(),
            current.folders_below.clone(),
            current.generation,
            self.filter.clone(),
        ))
    }

    /// New rows of the same tree under `filter`, the root alone open.
    fn fresh(&self, filter: Option<Arc<RowFilter>>) -> Self {
        let (folders_below, generation) = {
            let tree = self.tree();
            let generation = tree.generation();
            let below = if generation == self.generation {
                self.folders_below.clone()
            } else {
                Arc::new(folders_below(&tree, |_| true))
            };
            (below, generation)
        };
        Self::build(self.tree.clone(), folders_below, generation, filter)
    }

    /// `rows` (new rows of this tree) with this one's sort and its open folders open again.
    fn reopened(&self, mut rows: Self) -> Self {
        rows.sort_by(self.sort);
        let root = self.tree().root;
        let open = self.open.borrow();
        if !open.is(root) {
            rows.collapse(0);
        } else if !open.levels.contains_key(&root) {
            rows.expand_all(0);
        }
        let mut pending: Vec<(u32, bool)> = open
            .bits
            .iter()
            .zip(0u32..)
            .flat_map(|(&word, at)| {
                (0..u64::BITS)
                    .filter(move |bit| (word >> bit) & 1 != 0)
                    .map(move |bit| at * u64::BITS + bit)
            })
            .filter(|&entry| entry != root)
            .map(|entry| (entry, !open.levels.contains_key(&entry)))
            .collect();
        // A folder has a row once the folders above it are open again: round after round, top down.
        loop {
            let before = pending.len();
            pending.retain(|&(entry, whole)| {
                let Some(row) = rows.row_of(entry) else {
                    return true;
                };
                if whole {
                    rows.expand_all(row);
                } else {
                    rows.expand(row);
                }
                false
            });
            if pending.len() == before {
                return rows;
            }
        }
    }

    fn len_in(&self, tree: &Tree) -> usize {
        if tree.is_empty() {
            return 0;
        }
        self.rows_of(tree, tree.root) as usize
    }

    fn locate_in(&self, tree: &Tree, row: usize) -> Option<Place> {
        if row >= self.len_in(tree) {
            return None;
        }
        let mut place = Place {
            entry: tree.root,
            depth: 0,
            parent: None,
            folder: None,
        };
        let (mut at, mut left) = (0, row);
        while left > 0 {
            let below = left - 1;
            let (child, before) = self.with_level(tree, place.entry, |level| {
                let i = level
                    .before
                    .partition_point(|&rows| rows as usize <= below)
                    .saturating_sub(1);
                Some((*level.children.get(i)?, *level.before.get(i)? as usize))
            })??;
            place = Place {
                entry: child,
                depth: place.depth + 1,
                parent: Some(at),
                folder: Some(place.entry),
            };
            at += 1 + before;
            left = below - before;
        }
        Some(place)
    }

    /// Whether `entry` is a folder with children in view: under a filter, one with a file inside that passes.
    fn opens(&self, tree: &Tree, entry: u32) -> bool {
        tree.is_dir(entry) && !tree.children(entry).is_empty() && self.shows(entry)
    }

    fn is_open(&self, entry: u32) -> bool {
        self.open.borrow().is(entry)
    }

    /// The rows `entry` takes in view: its own and, open, everything shown under it.
    fn rows_of(&self, tree: &Tree, entry: u32) -> u32 {
        self.rows_in(tree, &self.open.borrow(), entry)
    }

    fn rows_in(&self, tree: &Tree, open: &Open, entry: u32) -> u32 {
        if !open.is(entry) {
            return 1;
        }
        open.levels
            .get(&entry)
            .map_or_else(|| self.whole(tree, entry), Level::rows)
    }

    /// The rows of `folder` with every folder under it open: itself and every entry under it.
    fn whole(&self, tree: &Tree, folder: u32) -> u32 {
        let below: &[(u32, u32)] = match self.filter() {
            Some(filter) => &filter.folders_below,
            None => &self.folders_below,
        };
        let folders = below
            .binary_search_by_key(&folder, |&(below, _)| below)
            .map_or(0, |at| below[at].1);
        let files = figures(tree, self.totals(), folder).files.unwrap_or(0);
        1u32.saturating_add(files).saturating_add(folders)
    }

    /// `folder`'s children in the current sort, each taking `rows` rows.
    fn level(&self, tree: &Tree, folder: u32, rows: impl Fn(u32) -> u32) -> Level {
        let mut children: Vec<u32> = tree
            .children(folder)
            .iter()
            .copied()
            .filter(|&child| self.shows(child))
            .collect();
        let (sort, totals) = (self.sort, self.totals());
        children.sort_by(|&a, &b| compare_in(tree, totals, sort, a, b));
        let mut before = Vec::with_capacity(children.len() + 1);
        let mut sum = 0u32;
        before.push(sum);
        for &child in &children {
            sum = sum.saturating_add(rows(child));
            before.push(sum);
        }
        Level { children, before }
    }

    /// Opens `folder` alone, its children closed; the rows added under it.
    fn open_one(&mut self, tree: &Tree, folder: u32) -> u32 {
        let level = self.level(tree, folder, |_| 1);
        let added = level.rows() - 1;
        let open = self.open.get_mut();
        open.set(folder);
        open.levels.insert(folder, level);
        added
    }

    /// Runs `read` on open `folder`'s level, reading it first when the folder was opened whole: every folder among its
    /// children opens whole too. `None` when the folder has no level and is not open (never asked).
    fn with_level<T>(&self, tree: &Tree, folder: u32, read: impl FnOnce(&Level) -> T) -> Option<T> {
        let mut open = self.open.borrow_mut();
        if !open.levels.contains_key(&folder) && open.is(folder) {
            let level = self.level(tree, folder, |child| {
                if self.opens(tree, child) {
                    self.whole(tree, child)
                } else {
                    1
                }
            });
            for &child in &level.children {
                if self.opens(tree, child) {
                    open.set(child);
                }
            }
            open.levels.insert(folder, level);
        }
        open.levels.get(&folder).map(read)
    }

    /// Closes every folder under `folder` and forgets their levels and its own. Under a folder without a level nothing
    /// is open, so only the levels read are walked.
    fn close_under(&mut self, folder: u32) {
        let open = self.open.get_mut();
        // Explicit stack: real trees can be deeper than the main thread's stack allows.
        let mut stack = vec![folder];
        while let Some(folder) = stack.pop() {
            let Some(level) = open.levels.remove(&folder) else {
                continue;
            };
            for child in level.children {
                if open.is(child) {
                    open.clear(child);
                    stack.push(child);
                }
            }
        }
    }

    /// Adds `delta` rows under `entry` to the count of every folder above it.
    fn grow(&mut self, tree: &Tree, entry: u32, delta: i64) {
        let (sort, filter) = (self.sort, self.filter.clone());
        let totals = filter.as_deref().map(|filter| &*filter.totals);
        let open = self.open.get_mut();
        let mut node = entry;
        while node != tree.root {
            let Some(&folder) = tree.parent.get(node as usize) else {
                return;
            };
            let Some(level) = open.levels.get_mut(&folder) else {
                return;
            };
            let Some(at) = position(tree, totals, sort, &level.children, node) else {
                return;
            };
            for rows in &mut level.before[at + 1..] {
                *rows = u32::try_from(i64::from(*rows) + delta).unwrap_or(0);
            }
            node = folder;
        }
    }
}

/// Where `child` sits among `children`, sorted by `sort`: found by the sort, then among its ties; by a plain search if
/// the sort cannot find it.
fn position(
    tree: &Tree,
    totals: Option<&FilteredTotals>,
    sort: Sort,
    children: &[u32],
    child: u32,
) -> Option<usize> {
    let order = |other: u32| compare_in(tree, totals, sort, other, child);
    let first = children.partition_point(|&other| order(other) == Ordering::Less);
    children[first..]
        .iter()
        .take_while(|&&other| order(other) == Ordering::Equal)
        .position(|&other| other == child)
        .map(|at| first + at)
        .or_else(|| children.iter().position(|&other| other == child))
}

/// Every folder's folders under it at every level that `keep` keeps (it keeps a kept folder's folder too), `(folder,
/// count)` sorted by folder: the folders breadth first, each with the place of its own folder in the list, then the
/// counts summed from the deepest up.
fn folders_below(tree: &Tree, keep: impl Fn(u32) -> bool) -> Vec<(u32, u32)> {
    if tree.is_empty() || !tree.is_dir(tree.root) {
        return Vec::new();
    }
    let mut order: Vec<(u32, u32)> = vec![(tree.root, 0)];
    let mut head = 0;
    while let Some(&(folder, _)) = order.get(head) {
        let up = u32::try_from(head).unwrap_or(u32::MAX);
        let folders = tree
            .children(folder)
            .iter()
            .filter(|&&c| tree.is_dir(c) && keep(c));
        order.extend(folders.map(|&child| (child, up)));
        head += 1;
    }
    let mut below = vec![0u32; order.len()];
    for at in (1..order.len()).rev() {
        let up = order[at].1 as usize;
        below[up] = below[up].saturating_add(below[at]).saturating_add(1);
    }
    for (pair, count) in order.iter_mut().zip(below) {
        pair.1 = count;
    }
    order.sort_unstable_by_key(|&(folder, _)| folder);
    order
}

/// § 4.3: Name puts folders first, then natural order with case ignored; the figures and dates compare their values,
/// a missing one (a file's count of files, a date the file system does not have) last in both ways, ties by name, A to
/// Z in both ways.
pub(crate) fn compare(tree: &Tree, sort: Sort, a: u32, b: u32) -> Ordering {
    compare_in(tree, None, sort, a, b)
}

/// [`compare`] by the figures of what passes `totals` (§ 6.6: a folder sorts by what passes inside it).
fn compare_in(
    tree: &Tree,
    totals: Option<&FilteredTotals>,
    sort: Sort,
    a: u32,
    b: u32,
) -> Ordering {
    let shown = |i: u32| figures(tree, totals, i);
    let by_name = || natural(tree.name(a), tree.name(b));
    let ordered = |order: Ordering| {
        if sort.descending {
            order.reverse()
        } else {
            order
        }
    };
    let values = |value: &dyn Fn(u32) -> Option<u64>| {
        match (value(a), value(b)) {
            (Some(x), Some(y)) => ordered(x.cmp(&y)),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        }
        .then_with(by_name)
    };
    let date = |dates: &[u32], i: u32| Some(u64::from(dates[i as usize])).filter(|&at| at != 0);
    match sort.key {
        SortKey::Name => tree
            .is_dir(b)
            .cmp(&tree.is_dir(a))
            .then_with(|| ordered(by_name())),
        SortKey::Size => values(&|i| Some(shown(i).size)),
        SortKey::Allocated => values(&|i| Some(shown(i).alloc)),
        SortKey::Files => values(&|i| shown(i).files.map(u64::from)),
        SortKey::Modified => values(&|i| date(&tree.mtime, i)),
        SortKey::Created => values(&|i| date(&tree.ctime, i)),
    }
}

/// File Explorer's order of names: runs of digits by their value («file2» before «file10»), the rest letter by letter
/// with case ignored.
pub(crate) fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let order = digits(&mut a).cmp_value(&digits(&mut b));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                let order = x.to_lowercase().cmp(y.to_lowercase());
                if order != Ordering::Equal {
                    return order;
                }
                a.next();
                b.next();
            }
        }
    }
}

/// A run of digits, without its leading zeros.
struct Digits(String);

impl Digits {
    /// A longer run is a larger number; runs as long compare digit by digit.
    fn cmp_value(&self, other: &Self) -> Ordering {
        self.0
            .len()
            .cmp(&other.0.len())
            .then_with(|| self.0.cmp(&other.0))
    }
}

fn digits(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Digits {
    let mut run = String::new();
    while let Some(digit) = chars.next_if(char::is_ascii_digit) {
        if !(run.is_empty() && digit == '0') {
            run.push(digit);
        }
    }
    Digits(run)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, RwLock};
    use std::time::Instant;

    use super::*;
    use crate::test_tree::{add, empty, wide_drive};

    /// `C:\` holding `Users` (with `a.txt`, 3 MB, and `b10.txt` / `b2.txt`, 1 MB each), `Games` (8 MB in `big.pak`) and
    /// `notes.txt` (2 MB at the top). Entries: 0 root, 1 Users, 2 a.txt, 3 b10.txt, 4 b2.txt, 5 Games, 6 big.pak,
    /// 7 notes.txt.
    fn sample() -> SharedTree {
        let mut tree = empty();
        let root = add(&mut tree, "C:\\", 0, 0, true);
        let users = add(&mut tree, "Users", root, 0, true);
        add(&mut tree, "a.txt", users, 3_000_000, false);
        add(&mut tree, "b10.txt", users, 1_000_000, false);
        add(&mut tree, "b2.txt", users, 1_000_000, false);
        let games = add(&mut tree, "Games", root, 0, true);
        add(&mut tree, "big.pak", games, 8_000_000, false);
        add(&mut tree, "notes.txt", root, 2_000_000, false);
        tree.finish(root);
        Arc::new(RwLock::new(tree))
    }

    /// `sample()` with every folder open, largest first.
    const ALL_OPEN: [&str; 8] = [
        "C:\\",
        "Games",
        "big.pak",
        "Users",
        "a.txt",
        "b2.txt",
        "b10.txt",
        "notes.txt",
    ];

    fn names(rows: &TreeRows) -> Vec<String> {
        (0..rows.len())
            .filter_map(|row| rows.entry(row))
            .map(|entry| rows.tree().name(entry).to_owned())
            .collect()
    }

    /// Every row's entry is found back at that row.
    fn assert_rows_found_back(rows: &TreeRows) {
        for row in 0..rows.len() {
            let entry = rows.entry(row).expect("a row in view");
            assert_eq!(rows.row_of(entry), Some(row), "{}", rows.tree().name(entry));
        }
    }

    #[test]
    fn the_root_opens_on_its_children_largest_first() {
        let rows = TreeRows::new(sample());
        assert_eq!(names(&rows), ["C:\\", "Games", "Users", "notes.txt"]);
        assert!(rows.expanded(0) && rows.expandable(0));
        assert_eq!((rows.depth(1), rows.parent(1)), (1, Some(0)));
        assert_eq!(rows.parent(0), None);
        assert!(!rows.expandable(3), "a file has no chevron");
    }

    #[test]
    fn a_folder_opens_under_itself_and_closes() {
        let mut rows = TreeRows::new(sample());
        assert!(rows.expand(2), "Users opens");
        assert_eq!(
            names(&rows),
            [
                "C:\\",
                "Games",
                "Users",
                "a.txt",
                "b2.txt",
                "b10.txt",
                "notes.txt"
            ]
        );
        assert_eq!(rows.parent(3), Some(2));
        assert_eq!(rows.parent(6), Some(0), "the row after the folder's files");
        assert!(!rows.expand(2), "already open");
        assert!(rows.collapse(2));
        assert_eq!(names(&rows), ["C:\\", "Games", "Users", "notes.txt"]);
        assert!(!rows.collapse(2), "already closed");
    }

    #[test]
    fn expand_all_opens_the_whole_subtree() {
        let mut rows = TreeRows::new(sample());
        rows.collapse(0);
        assert_eq!(names(&rows), ["C:\\"]);
        rows.expand_all(0);
        assert_eq!(rows.len(), 8, "every entry");
        assert!(rows.expanded(1) && rows.expanded(3));
    }

    /// § 6.2 Num *: the rows of a subtree opened whole come in the sort, each under its folder, found back by entry.
    #[test]
    fn num_star_lists_every_entry_in_order_under_its_folder() {
        let mut rows = TreeRows::new(sample());
        rows.expand_all(0);
        assert_eq!(names(&rows), ALL_OPEN);
        assert_eq!((rows.depth(4), rows.parent(4)), (2, Some(3)), "a.txt");
        assert_eq!(rows.parent(2), Some(1), "big.pak");
        assert_eq!(rows.parent(7), Some(0), "notes.txt");
        assert_rows_found_back(&rows);
    }

    /// A folder closed inside a Num * subtree closes alone; opened again it shows only its children.
    #[test]
    fn a_folder_closed_under_num_star_closes_alone_and_reopens_on_its_children() {
        let mut rows = TreeRows::new(sample());
        rows.expand_all(0);
        assert!(rows.collapse(3), "Users closes");
        assert_eq!(
            names(&rows),
            ["C:\\", "Games", "big.pak", "Users", "notes.txt"]
        );
        assert!(rows.expanded(1), "Games stays open");
        assert_rows_found_back(&rows);
        assert!(rows.expand(3));
        assert_eq!(names(&rows), ALL_OPEN);
        assert_rows_found_back(&rows);
    }

    /// The root closed after a Num * forgets what was open under it: opened again, its folders are closed.
    #[test]
    fn the_root_closed_after_num_star_reopens_with_its_folders_closed() {
        let mut rows = TreeRows::new(sample());
        rows.expand_all(0);
        assert_eq!(names(&rows), ALL_OPEN, "every level read");
        assert!(rows.collapse(0));
        assert_eq!(rows.len(), 1);
        assert!(rows.expand(0));
        assert_eq!(names(&rows), ["C:\\", "Games", "Users", "notes.txt"]);
        assert!(!rows.expanded(1) && !rows.expanded(2));
    }

    /// A sort reaches the levels a Num * opened and the rows already read.
    #[test]
    fn a_sort_reaches_the_folders_num_star_opened() {
        let mut rows = TreeRows::new(sample());
        rows.expand_all(0);
        assert_eq!(names(&rows), ALL_OPEN, "every level read, by size");
        rows.sort_by(Sort {
            key: SortKey::Name,
            descending: true,
        });
        assert_eq!(
            names(&rows),
            [
                "C:\\",
                "Users",
                "b10.txt",
                "b2.txt",
                "a.txt",
                "Games",
                "big.pak",
                "notes.txt"
            ]
        );
        assert_rows_found_back(&rows);
    }

    /// An entry under a closed folder has no row.
    #[test]
    fn an_entry_under_a_closed_folder_has_no_row() {
        let rows = TreeRows::new(sample());
        assert_eq!(rows.row_of(1), Some(2), "Users");
        assert_eq!(rows.row_of(2), None, "a.txt, in the closed Users");
    }

    /// § 6.1 Ctrl+A: the entries of the row's folder; at the top, the root alone.
    #[test]
    fn a_rows_level_is_its_folders_children() {
        let mut rows = TreeRows::new(sample());
        rows.expand(2);
        let mut level = rows.level_entries(4);
        level.sort_unstable();
        assert_eq!(level, [2, 3, 4], "Users' files");
        assert_eq!(rows.level_entries(0), [0]);
    }

    #[test]
    fn name_sorts_folders_first_then_in_natural_order() {
        let mut rows = TreeRows::new(sample());
        rows.expand(2);
        rows.sort_by(Sort {
            key: SortKey::Name,
            descending: false,
        });
        assert_eq!(
            names(&rows),
            [
                "C:\\",
                "Games",
                "Users",
                "a.txt",
                "b2.txt",
                "b10.txt",
                "notes.txt"
            ],
            "the open folder stays open; b2 before b10"
        );
        rows.sort_by(Sort {
            key: SortKey::Name,
            descending: true,
        });
        assert_eq!(
            names(&rows),
            [
                "C:\\",
                "Users",
                "b10.txt",
                "b2.txt",
                "a.txt",
                "Games",
                "notes.txt"
            ],
            "Z to A, folders still first"
        );
    }

    #[test]
    fn size_sorts_both_ways_with_ties_by_name() {
        let mut rows = TreeRows::new(sample());
        rows.expand(2);
        assert_eq!(
            names(&rows)[3..6],
            ["a.txt", "b2.txt", "b10.txt"],
            "largest first; the 1 MB tie by name"
        );
        rows.sort_by(Sort {
            key: SortKey::Size,
            descending: false,
        });
        assert_eq!(
            names(&rows),
            [
                "C:\\",
                "notes.txt",
                "Users",
                "b2.txt",
                "b10.txt",
                "a.txt",
                "Games"
            ]
        );
    }

    /// § 4.3: Files sorts the folders by the files inside (Users 3, Games 1); a file has none and goes last both ways.
    #[test]
    fn files_sorts_folders_by_their_count_and_files_last_both_ways() {
        let mut rows = TreeRows::new(sample());
        rows.sort_by(Sort {
            key: SortKey::Files,
            descending: true,
        });
        assert_eq!(names(&rows), ["C:\\", "Users", "Games", "notes.txt"]);
        rows.sort_by(Sort {
            key: SortKey::Files,
            descending: false,
        });
        assert_eq!(names(&rows), ["C:\\", "Games", "Users", "notes.txt"]);
    }

    /// `sample()` with modification dates, or creation dates when `created`: Users and notes.txt have one (`users`,
    /// `notes`), Games none (0).
    fn dated(created: bool, users: u32, notes: u32) -> TreeRows {
        let shared = sample();
        let mut tree = shared.write().expect("not poisoned");
        let dates = if created {
            &mut tree.ctime
        } else {
            &mut tree.mtime
        };
        dates[1] = users;
        dates[7] = notes;
        drop(tree);
        TreeRows::new(shared)
    }

    /// § 4.3: Modified newest first; a date the file system does not have goes last both ways.
    #[test]
    fn modified_sorts_newest_first_and_a_missing_date_last_both_ways() {
        let mut rows = dated(false, 1_700_000_000, 1_800_000_000);
        rows.sort_by(Sort {
            key: SortKey::Modified,
            descending: true,
        });
        assert_eq!(names(&rows), ["C:\\", "notes.txt", "Users", "Games"]);
        rows.sort_by(Sort {
            key: SortKey::Modified,
            descending: false,
        });
        assert_eq!(names(&rows), ["C:\\", "Users", "notes.txt", "Games"]);
    }

    #[test]
    fn created_sorts_by_the_creation_time() {
        let mut rows = dated(true, 1_800_000_000, 1_700_000_000);
        rows.sort_by(Sort {
            key: SortKey::Created,
            descending: true,
        });
        assert_eq!(names(&rows), ["C:\\", "Users", "notes.txt", "Games"]);
    }

    #[test]
    fn natural_order_reads_numbers_and_ignores_case() {
        assert_eq!(natural("file2", "file10"), Ordering::Less);
        assert_eq!(natural("File2", "file02"), Ordering::Equal);
        assert_eq!(natural("Beta", "alpha"), Ordering::Greater);
        assert_eq!(natural("a", "ab"), Ordering::Less);
    }

    /// § Performance: opening a folder of 100 000 files stays well under a frame. Run by the PM:
    /// `cargo test -p diskdome-ui --release --lib explore_tree -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement, in release"]
    fn opening_a_folder_of_100_000_files_is_fast() {
        const FILES: u64 = 100_000;
        let mut tree = empty();
        let root = add(&mut tree, "C:\\", 0, 0, true);
        let big = add(&mut tree, "big", root, 0, true);
        for file in 0..FILES {
            add(
                &mut tree,
                &format!("file{file}.dat"),
                big,
                file * 7919 % 1_000_003,
                false,
            );
        }
        tree.finish(root);
        let mut rows = TreeRows::new(Arc::new(RwLock::new(tree)));
        let start = Instant::now();
        assert!(rows.expand(1));
        let by_size = start.elapsed();
        let start = Instant::now();
        rows.sort_by(Sort {
            key: SortKey::Name,
            descending: false,
        });
        let by_name = start.elapsed();
        println!("open 100 000 by size: {by_size:?}; sort them by name: {by_name:?}");
        assert_eq!(rows.len(), 2 + FILES as usize);
        assert!(by_size.as_millis() < 16, "{by_size:?}");
    }

    /// The bytes `rows` holds besides the tree: the open bits, the levels read and the folder counts.
    fn held_bytes(rows: &TreeRows) -> usize {
        let open = rows.open.borrow();
        let levels: usize = open
            .levels
            .values()
            .map(|level| (level.children.capacity() + level.before.capacity()) * size_of::<u32>())
            .sum();
        open.bits.capacity() * size_of::<u64>()
            + open.levels.capacity() * (size_of::<u32>() + size_of::<Level>())
            + levels
            + rows.folders_below.capacity() * size_of::<(u32, u32)>()
    }

    /// Card 253: Num * on the root of a drive of about 14 million entries, then the first frame of rows, a cursor move,
    /// Ctrl+A and the root closed, each timed, with the memory the rows hold (the flat list it replaces took 16 bytes a
    /// row). Run by the PM (about 2 GB of memory, a minute to build the tree):
    /// `cargo test -p diskdome-ui --release --lib explore_tree -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement, in release"]
    fn num_star_on_a_drive_of_14_million_entries_stays_under_a_frame() {
        // 2,000 folders of 10 folders of 700 files: 14,022,001 entries.
        const TOP: u64 = 2_000;
        const SUB: u64 = 10;
        const FILES: u64 = 700;
        /// The rows a full-height table shows.
        const FRAME_ROWS: usize = 40;
        const FRAME_MS: u128 = 16;
        let tree = wide_drive(TOP, SUB, FILES);
        let entries = tree.len();

        let start = Instant::now();
        let mut rows = TreeRows::new(Arc::new(RwLock::new(tree)));
        let built = start.elapsed();
        let start = Instant::now();
        rows.expand_all(0);
        let num_star = start.elapsed();
        assert_eq!(rows.len(), entries, "every entry in view");

        let middle = entries / 2;
        let frame = |rows: &TreeRows| {
            (middle..middle + FRAME_ROWS)
                .filter_map(|row| rows.locate(row))
                .count()
        };
        let start = Instant::now();
        assert_eq!(frame(&rows), FRAME_ROWS);
        let first_frame = start.elapsed();

        // A cursor move: the entry under the next row found back at its row, and the frame drawn again.
        let start = Instant::now();
        let found = rows.entry(middle + 1).and_then(|entry| rows.row_of(entry));
        frame(&rows);
        let cursor_move = start.elapsed();
        assert_eq!(found, Some(middle + 1));

        let start = Instant::now();
        let level = rows.level_entries(middle);
        let ctrl_a = start.elapsed();
        assert!(!level.is_empty());

        let memory = held_bytes(&rows);
        let start = Instant::now();
        assert!(rows.collapse(0));
        let close = start.elapsed();
        assert_eq!(rows.len(), 1);

        println!(
            "{entries} entries; rows built (on the worker) {built:?}; Num * {num_star:?}; first frame \
             {first_frame:?}; cursor move {cursor_move:?}; Ctrl+A ({} entries) {ctrl_a:?}; root closed {close:?}; \
             held {:.1} MB (a flat list: {:.1} MB)",
            level.len(),
            memory as f64 / 1e6,
            (entries * 16) as f64 / 1e6,
        );
        for (what, took) in [
            ("Num *", num_star),
            ("first frame", first_frame),
            ("cursor move", cursor_move),
            ("Ctrl+A", ctrl_a),
            ("root closed", close),
        ] {
            assert!(took.as_millis() < FRAME_MS, "{what}: {took:?}");
        }
    }

    /// What `filter` keeps of `rows`' tree, as the filters' worker makes it.
    fn kept(rows: &TreeRows, filter: &diskdome_core::Filter) -> Option<Arc<RowFilter>> {
        let tree = rows.tree();
        let mut totals = FilteredTotals::default();
        totals.compute(&tree, filter);
        Some(Arc::new(RowFilter::new(&tree, Arc::new(totals))))
    }

    /// At most 3 MB: `big.pak` (8 MB) leaves, and `Games` with it.
    fn small_files() -> diskdome_core::Filter {
        diskdome_core::Filter {
            size: 0..=3_000_000,
            ..diskdome_core::Filter::default()
        }
    }

    /// § 6.6 «What changes»: only what passes has a row, a folder totals what passes inside it, and the level sorts by
    /// that total; a folder with nothing that passes leaves.
    #[test]
    fn a_filter_keeps_what_passes_sorted_by_what_passes() {
        let rows = TreeRows::new(sample());
        let mut filtered = rows.filtered(kept(&rows, &small_files()));
        assert_eq!(names(&filtered), ["C:\\", "Users", "notes.txt"]);
        assert!(filtered.expand(1));
        assert_eq!(
            names(&filtered),
            ["C:\\", "Users", "a.txt", "b2.txt", "b10.txt", "notes.txt"]
        );
        assert_rows_found_back(&filtered);
        let tree = filtered.tree();
        let users = figures(&tree, filtered.totals(), 1);
        assert_eq!((users.size, users.files), (5_000_000, Some(3)));
        let root = figures(&tree, filtered.totals(), 0);
        assert_eq!(root.size, 7_000_000, "8 MB left out");
    }

    /// Num * under a filter opens only what passes, and every row is found back.
    #[test]
    fn num_star_under_a_filter_opens_only_what_passes() {
        let rows = TreeRows::new(sample());
        let mut filtered = rows.filtered(kept(&rows, &small_files()));
        filtered.collapse(0);
        filtered.expand_all(0);
        assert_eq!(
            names(&filtered),
            ["C:\\", "Users", "a.txt", "b2.txt", "b10.txt", "notes.txt"]
        );
        assert_rows_found_back(&filtered);
        assert_eq!(
            filtered.level_entries(1),
            [1, 7],
            "Ctrl+A at the top: Games left out"
        );
    }

    /// § 6.6 Search: the folder on the way to a match stays and is no match of its own.
    #[test]
    fn a_folder_on_the_way_to_a_match_is_no_match() {
        let rows = TreeRows::new(sample());
        let search = diskdome_core::Filter {
            name: diskdome_core::NameQuery::new(
                "b2.txt",
                diskdome_core::MatchMode::Words,
                diskdome_core::Case::Ignore,
            )
            .ok(),
            ..diskdome_core::Filter::default()
        };
        let mut filtered = rows.filtered(kept(&rows, &search));
        filtered.expand_all(0);
        assert_eq!(names(&filtered), ["C:\\", "Users", "b2.txt"]);
        assert!(!filtered.matched(1), "Users is on the way");
        assert!(filtered.matched(4), "b2.txt matches");
    }

    /// The filter cleared: the folders open before it are open again.
    #[test]
    fn the_folders_open_come_back_without_the_filter() {
        let mut rows = TreeRows::new(sample());
        rows.expand(2);
        let filtered = rows.filtered(kept(&rows, &small_files()));
        let back = filtered.filtered(None);
        assert_eq!(names(&back), names(&rows));
        assert!(back.filter().is_none());
    }

    /// The rows Explore keeps before a search let go of the filter's totals, and still open again as they were.
    #[test]
    fn rows_kept_without_their_filter_let_go_of_it_and_open_again() {
        let mut rows = TreeRows::new(sample());
        rows.expand(2);
        let filter = kept(&rows, &small_files()).expect("a filter");
        let mut kept_rows = rows.filtered(Some(filter.clone()));
        kept_rows.drop_filter();
        assert_eq!(
            Arc::strong_count(&filter),
            1,
            "the kept rows hold no totals"
        );
        assert_eq!(names(&kept_rows.filtered(None)), names(&rows));
    }

    /// Rows kept beside the shown ones, refreshed after an edit, take the shown rows' folder counts instead of reading
    /// every entry again, and keep their own open folders.
    #[test]
    fn rows_refreshed_beside_others_share_their_folder_counts() {
        let shared = sample();
        let mut kept_rows = TreeRows::new(shared.clone());
        kept_rows.expand(2);
        let shown = TreeRows::new(shared.clone());
        shared.write().expect("the tree").remove(7);
        let shown = shown.refreshed();
        let refreshed = kept_rows.refreshed_beside(&shown);
        assert!(Arc::ptr_eq(&refreshed.folders_below, &shown.folders_below));
        assert_eq!(
            names(&refreshed),
            ["C:\\", "Games", "Users", "a.txt", "b2.txt", "b10.txt"],
            "notes.txt gone, Users still open"
        );
    }

    /// Card 270: a name searched on a drive of about 14 million entries, timed from the count on the filters' worker to
    /// the first frame of the rows it opens, with the memory one count holds. Five quick keystrokes hold at most two:
    /// the totals shown and one count in flight (`crate::filters`). Run by the PM:
    /// `cargo test -p diskdome-ui --release --lib explore_tree::tests::a_search_on -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement, in release"]
    fn a_search_on_a_drive_of_14_million_entries() {
        /// The rows a full-height table shows.
        const FRAME_ROWS: usize = 40;
        let private = || diskdome_platform::memory().map_or(0, |memory| memory.private);
        let rows = TreeRows::new(Arc::new(RwLock::new(wide_drive(2_000, 10, 700))));
        let search = diskdome_core::Filter {
            name: diskdome_core::NameQuery::new(
                "file7",
                diskdome_core::MatchMode::Words,
                diskdome_core::Case::Ignore,
            )
            .ok(),
            ..diskdome_core::Filter::default()
        };
        let before = private();
        let start = Instant::now();
        let filter = {
            let tree = rows.tree();
            let mut totals = FilteredTotals::default();
            totals.compute(&tree, &search);
            std::hint::black_box(totals.stats(&tree));
            Arc::new(RowFilter::new(&tree, Arc::new(totals)))
        };
        let counted = start.elapsed();
        let one_count = private().saturating_sub(before);
        let start = Instant::now();
        let mut shown = rows.filtered(Some(filter));
        shown.expand_all(0);
        let frame = (0..FRAME_ROWS).filter_map(|row| shown.locate(row)).count();
        let view = start.elapsed();
        assert_eq!(frame, FRAME_ROWS);
        println!(
            "{} entries; counted on the worker (totals, file types, rows kept) {counted:?}; rows opened and first \
             frame {view:?}; one count holds {:.0} MB, five quick keystrokes at most {:.0} MB",
            rows.tree().len(),
            one_count as f64 / 1e6,
            2.0 * one_count as f64 / 1e6,
        );
    }
}
