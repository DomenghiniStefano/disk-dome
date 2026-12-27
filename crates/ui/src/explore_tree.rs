//! Explore's tree rows over a scanned tree (`docs/screens.md` § 4.9, § 4.3): the entries in view as one flat list, a
//! folder's children right after it, each level sorted the same way (size, largest first, by default). Only what is open
//! is listed: a folder's children are read and sorted when it opens, never the whole tree. Pure Rust over
//! `diskdome_core::Tree`, read in place; the Slint `Model` built on it is `crate::explore`.
//!
//! The Kit's tree (`kit_tree::FakeTree`) walks a handful of entries by their parent index, which is quadratic and keeps
//! an open flag per entry; a scanned tree has CSR children and millions of entries, so this walk is its own.

use std::cmp::Ordering;
use std::sync::Arc;

use diskdome_core::Tree;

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

/// One row in view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Row {
    entry: u32,
    depth: u32,
    /// The row of its folder, -1 at the top.
    parent: i32,
    expanded: bool,
}

/// The rows in view of one scanned tree, and their sort.
pub struct TreeRows {
    tree: Arc<Tree>,
    rows: Vec<Row>,
    sort: Sort,
}

impl TreeRows {
    /// The drive's root, open on its children (§ 2.1: «v C:\» first, its folders under it).
    pub fn new(tree: Arc<Tree>) -> Self {
        let mut rows = Self {
            tree,
            rows: Vec::new(),
            sort: Sort::DEFAULT,
        };
        if !rows.tree.is_empty() {
            let root = rows.tree.root;
            rows.rows = rows.subtree(root, 0, |entry| entry == root);
            rows.relink();
        }
        rows
    }

    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn sort(&self) -> Sort {
        self.sort
    }

    /// The entry row `row` shows.
    pub fn entry(&self, row: usize) -> Option<u32> {
        self.rows.get(row).map(|row| row.entry)
    }

    pub fn depth(&self, row: usize) -> u32 {
        self.rows.get(row).map_or(0, |row| row.depth)
    }

    /// The row of `row`'s folder; `None` at the top.
    pub fn parent(&self, row: usize) -> Option<usize> {
        self.rows
            .get(row)
            .and_then(|row| usize::try_from(row.parent).ok())
    }

    pub fn expanded(&self, row: usize) -> bool {
        self.rows.get(row).is_some_and(|row| row.expanded)
    }

    /// Whether `row` is a folder with something in it: it has a chevron.
    pub fn expandable(&self, row: usize) -> bool {
        self.entry(row).is_some_and(|entry| self.opens(entry))
    }

    /// The row showing `entry`, if it is in view.
    pub fn row_of(&self, entry: u32) -> Option<usize> {
        self.rows.iter().position(|row| row.entry == entry)
    }

    /// Opens the folder at `row`: its children, sorted, come right after it. False when there is nothing to open.
    pub fn expand(&mut self, row: usize) -> bool {
        let Some(entry) = self.entry(row) else {
            return false;
        };
        if self.expanded(row) || !self.opens(entry) {
            return false;
        }
        self.replace(row, |open| open == entry);
        true
    }

    /// Closes the folder at `row`: everything under it leaves the view. False when it was not open.
    pub fn collapse(&mut self, row: usize) -> bool {
        if !self.expanded(row) {
            return false;
        }
        let end = self.subtree_end(row);
        self.rows.drain(row + 1..end);
        self.rows[row].expanded = false;
        self.relink();
        true
    }

    /// Opens the folder at `row` and every folder under it (Num *).
    pub fn expand_all(&mut self, row: usize) {
        if self.expandable(row) {
            self.replace(row, |_| true);
        }
    }

    /// Sorts every level by `sort` (§ 4.3: the tree sorts every level the same way); the open folders stay open.
    pub fn sort_by(&mut self, sort: Sort) {
        self.sort = sort;
        let Some(top) = self.rows.first().copied() else {
            return;
        };
        let mut open: Vec<u32> = self
            .rows
            .iter()
            .filter(|row| row.expanded)
            .map(|row| row.entry)
            .collect();
        open.sort_unstable();
        self.rows = self.subtree(top.entry, 0, |entry| open.binary_search(&entry).is_ok());
        self.relink();
    }

    /// Whether `entry` is a folder with children.
    fn opens(&self, entry: u32) -> bool {
        self.tree.is_dir(entry) && !self.tree.children(entry).is_empty()
    }

    /// The first row past `row`'s subtree.
    fn subtree_end(&self, row: usize) -> usize {
        let depth = self.depth(row);
        self.rows[row + 1..]
            .iter()
            .position(|below| below.depth <= depth)
            .map_or(self.rows.len(), |at| row + 1 + at)
    }

    /// Lists `row`'s subtree again, `open` saying which folders show their children.
    fn replace(&mut self, row: usize, open: impl Fn(u32) -> bool) {
        let end = self.subtree_end(row);
        let Row { entry, depth, .. } = self.rows[row];
        let subtree = self.subtree(entry, depth, open);
        self.rows.splice(row..end, subtree);
        self.relink();
    }

    /// `entry` at `depth` and, depth first, the children of every folder `open` keeps open, each level sorted.
    fn subtree(&self, entry: u32, depth: u32, open: impl Fn(u32) -> bool) -> Vec<Row> {
        let mut out = Vec::new();
        // Explicit stack: real trees can be deeper than the main thread's stack allows.
        let mut stack = vec![(entry, depth)];
        while let Some((entry, depth)) = stack.pop() {
            let expanded = self.opens(entry) && open(entry);
            out.push(Row {
                entry,
                depth,
                parent: -1,
                expanded,
            });
            if expanded {
                let children = self.sorted_children(entry);
                stack.extend(children.into_iter().rev().map(|child| (child, depth + 1)));
            }
        }
        out
    }

    /// `entry`'s children in the current sort.
    fn sorted_children(&self, entry: u32) -> Vec<u32> {
        let mut children = self.tree.children(entry).to_vec();
        let (tree, sort) = (&*self.tree, self.sort);
        children.sort_by(|&a, &b| compare(tree, sort, a, b));
        children
    }

    /// Sets every row's parent row, from the depths: one pass with a stack of the open folders above.
    fn relink(&mut self) {
        let mut above: Vec<(u32, usize)> = Vec::new();
        for (at, row) in self.rows.iter_mut().enumerate() {
            while above.last().is_some_and(|&(depth, _)| depth >= row.depth) {
                above.pop();
            }
            row.parent = above
                .last()
                .map_or(-1, |&(_, folder)| i32::try_from(folder).unwrap_or(-1));
            above.push((row.depth, at));
        }
    }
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
    use std::time::Instant;

    use super::*;
    use crate::test_tree::{add, empty};

    /// `C:\` holding `Users` (with `a.txt`, 3 MB, and `b10.txt` / `b2.txt`, 1 MB each), `Games` (8 MB in `big.pak`) and
    /// `notes.txt` (2 MB at the top). Entries: 0 root, 1 Users, 2 a.txt, 3 b10.txt, 4 b2.txt, 5 Games, 6 big.pak,
    /// 7 notes.txt.
    fn sample() -> Arc<Tree> {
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
        Arc::new(tree)
    }

    fn names(rows: &TreeRows) -> Vec<&str> {
        (0..rows.len())
            .filter_map(|row| rows.entry(row))
            .map(|entry| rows.tree().name(entry))
            .collect()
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
        let mut tree = Arc::into_inner(sample()).expect("one owner");
        let dates = if created {
            &mut tree.ctime
        } else {
            &mut tree.mtime
        };
        dates[1] = users;
        dates[7] = notes;
        TreeRows::new(Arc::new(tree))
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
        let mut rows = TreeRows::new(Arc::new(tree));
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
}
