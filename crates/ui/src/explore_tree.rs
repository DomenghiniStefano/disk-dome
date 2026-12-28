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
//! The Kit's tree (`kit_tree::FakeTree`) walks a handful of entries by their parent index, which is quadratic and keeps
//! an open flag per entry; a scanned tree has CSR children and millions of entries, so this walk is its own.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::{PoisonError, RwLockReadGuard};

use diskdome_core::{SharedTree, Tree, flag};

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
    /// rows of a folder opened whole.
    folders_below: Vec<(u32, u32)>,
    /// Behind a `RefCell` because reading a row reads the levels a Num * left unread.
    open: RefCell<Open>,
}

impl TreeRows {
    /// The drive's root, open on its children (§ 2.1: «v C:\» first, its folders under it). One pass over every entry
    /// (`folders_below`): Explore builds it on the scan's worker (`explore::prepare`).
    pub fn new(tree: SharedTree) -> Self {
        let (folders_below, words) = {
            let tree = read(&tree);
            (
                folders_below(&tree),
                tree.len().div_ceil(u64::BITS as usize),
            )
        };
        let mut rows = Self {
            folders_below,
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
                let at = position(&tree, self.sort, &level.children, child)?;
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
            }) => tree.children(folder).to_vec(),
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
        let mut rows = Self::new(self.tree.clone());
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

    /// Whether `entry` is a folder with children.
    fn opens(&self, tree: &Tree, entry: u32) -> bool {
        tree.is_dir(entry) && !tree.children(entry).is_empty()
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
        let folders = self
            .folders_below
            .binary_search_by_key(&folder, |&(below, _)| below)
            .map_or(0, |at| self.folders_below[at].1);
        let files = tree.files_inside(folder).unwrap_or(0);
        1u32.saturating_add(files).saturating_add(folders)
    }

    /// `folder`'s children in the current sort, each taking `rows` rows.
    fn level(&self, tree: &Tree, folder: u32, rows: impl Fn(u32) -> u32) -> Level {
        let mut children = tree.children(folder).to_vec();
        let sort = self.sort;
        children.sort_by(|&a, &b| compare(tree, sort, a, b));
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
    fn with_level<T>(
        &self,
        tree: &Tree,
        folder: u32,
        read: impl FnOnce(&Level) -> T,
    ) -> Option<T> {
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
        let sort = self.sort;
        let open = self.open.get_mut();
        let mut node = entry;
        while node != tree.root {
            let Some(&folder) = tree.parent.get(node as usize) else {
                return;
            };
            let Some(level) = open.levels.get_mut(&folder) else {
                return;
            };
            let Some(at) = position(tree, sort, &level.children, node) else {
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
fn position(tree: &Tree, sort: Sort, children: &[u32], child: u32) -> Option<usize> {
    let first =
        children.partition_point(|&other| compare(tree, sort, other, child) == Ordering::Less);
    children[first..]
        .iter()
        .take_while(|&&other| compare(tree, sort, other, child) == Ordering::Equal)
        .position(|&other| other == child)
        .map(|at| first + at)
        .or_else(|| children.iter().position(|&other| other == child))
}

/// Every folder's folders under it at every level, `(folder, count)` sorted by folder: the folders breadth first, each
/// with the place of its own folder in the list, then the counts summed from the deepest up.
fn folders_below(tree: &Tree) -> Vec<(u32, u32)> {
    if tree.is_empty() || !tree.is_dir(tree.root) {
        return Vec::new();
    }
    let mut order: Vec<(u32, u32)> = vec![(tree.root, 0)];
    let mut head = 0;
    while let Some(&(folder, _)) = order.get(head) {
        let up = u32::try_from(head).unwrap_or(u32::MAX);
        let folders = tree.children(folder).iter().filter(|&&c| tree.is_dir(c));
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
fn compare(tree: &Tree, sort: Sort, a: u32, b: u32) -> Ordering {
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
        SortKey::Size => values(&|i| Some(tree.size[i as usize])),
        SortKey::Allocated => values(&|i| Some(tree.alloc_bytes(i))),
        SortKey::Files => values(&|i| tree.files_inside(i).map(u64::from)),
        SortKey::Modified => values(&|i| date(&tree.mtime, i)),
        SortKey::Created => values(&|i| date(&tree.ctime, i)),
    }
}

/// File Explorer's order of names: runs of digits by their value («file2» before «file10»), the rest letter by letter
/// with case ignored.
fn natural(a: &str, b: &str) -> Ordering {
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
    use crate::test_tree::{add, empty};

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
        let mut tree = empty();
        let root = add(&mut tree, "C:\\", 0, 0, true);
        for top in 0..TOP {
            let folder = add(&mut tree, &format!("top{top}"), root, 0, true);
            for sub in 0..SUB {
                let inner = add(&mut tree, &format!("sub{sub}"), folder, 0, true);
                for file in 0..FILES {
                    let size = (top * 7919 + sub * 31 + file * 104_729) % 1_000_003;
                    add(&mut tree, &format!("file{file}.dat"), inner, size, false);
                }
            }
        }
        tree.finish(root);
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
}
