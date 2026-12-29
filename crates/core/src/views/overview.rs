//! The Overview's numbers (`docs/screens.md` § 4.5 Overview: Largest files, Where the space goes) and Big and old
//! (§ 4.7, Clean-up's «To review», § 6.8): the folders where the space really is, found from the zoom root down, with
//! the days since their newest file.

use std::collections::BinaryHeap;

use crate::filter_parse::DAY;
use crate::views::Scope;
use crate::{FilteredTotals, Tree, attr, flag};

/// The files the Largest files card lists.
pub const LARGEST_FILES: usize = 5;
/// The folders Where the space goes lists.
pub const PLACES: usize = 6;
/// The most points Big and old draws: the largest places, many more than a drive has folders of 10 GB.
pub const BIG_OLD_POINTS: usize = 200;
/// A folder is a place only when none of its folders holds more than this share of it, in percent; What changed lists
/// a folder by the same rule on its change (`crates/ui/src/timeline_changes.rs`).
pub const DOMINANT_PERCENT: u64 = 35;

/// The Overview's lists, entries of the tree, the largest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Places {
    /// The [`LARGEST_FILES`] largest files, by logical size; a size shown but not counted (an extra hard link, an
    /// online-only file, `docs/screens.md` § 4.1) is left out.
    pub largest_files: Vec<u32>,
    /// The [`PLACES`] largest folders none of whose folders holds more than 35 % of it, never one inside another.
    pub where_space_goes: Vec<u32>,
}

/// One point of Big and old.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BigOld {
    pub entry: u32,
    /// Whole days from its newest file's last modification to now.
    pub days: u32,
    /// Logical bytes under the filter.
    pub size: u64,
}

/// The Overview's lists below `root`, under `filtered`.
pub fn places(tree: &Tree, root: u32, filtered: Option<&FilteredTotals>) -> Places {
    let scope = Scope::new(tree, root, filtered);
    Places {
        largest_files: largest_files(&scope),
        where_space_goes: where_space_goes(&scope, PLACES),
    }
}

/// The places of [`Places::where_space_goes`], up to [`BIG_OLD_POINTS`], each with the days since its newest file
/// (`now` in Unix seconds); a place without any dated file is left out. Places never overlap, so no byte is drawn twice.
pub fn big_and_old(
    tree: &Tree,
    root: u32,
    filtered: Option<&FilteredTotals>,
    now: u32,
) -> Vec<BigOld> {
    let scope = Scope::new(tree, root, filtered);
    let places = where_space_goes(&scope, BIG_OLD_POINTS);
    let newest = newest_days(&scope);
    let today = now / DAY;
    places
        .into_iter()
        .filter(|&folder| newest[folder as usize] != 0)
        .map(|folder| BigOld {
            entry: folder,
            days: today.saturating_sub(u32::from(newest[folder as usize])),
            size: scope.size(folder as usize),
        })
        .collect()
}

fn largest_files(scope: &Scope) -> Vec<u32> {
    let tree = scope.tree;
    let not_here = attr::RECALL_ON_DATA_ACCESS | attr::OFFLINE;
    // (size, entry), the largest first; ties keep the lower index.
    let mut top: Vec<(u64, u32)> = Vec::with_capacity(LARGEST_FILES + 1);
    scope.files(|i| {
        let size = tree.size[i];
        let full = top.len() == LARGEST_FILES && top.last().is_some_and(|&(s, _)| s >= size);
        if full || tree.flags[i] & flag::EXTRA_LINK != 0 || tree.attrs[i] & not_here != 0 {
            return;
        }
        let at = top.partition_point(|&(s, _)| s >= size);
        top.insert(at, (size, i as u32));
        top.truncate(LARGEST_FILES);
    });
    top.into_iter().map(|(_, i)| i).collect()
}

/// Up to `limit` places, the largest first: from the root's folders, the largest folder still open is taken when no
/// folder of its own holds more than 35 % of it, else opened to its folders. A taken folder is never opened, so no
/// place is inside another; the root itself is always opened.
fn where_space_goes(scope: &Scope, limit: usize) -> Vec<u32> {
    let tree = scope.tree;
    let mut heap = BinaryHeap::new();
    open(scope, scope.root, &mut heap);
    let mut out = Vec::new();
    while out.len() < limit {
        let Some((size, folder)) = heap.pop() else {
            break;
        };
        let dominated = tree.children(folder).iter().any(|&c| {
            tree.is_dir(c)
                && scope.passes(c as usize)
                && scope.size(c as usize) * 100 > size * DOMINANT_PERCENT
        });
        if dominated {
            open(scope, folder, &mut heap);
        } else {
            out.push(folder);
        }
    }
    out
}

/// Queues the folders of `folder` that hold something, by size.
fn open(scope: &Scope, folder: u32, heap: &mut BinaryHeap<(u64, u32)>) {
    let tree = scope.tree;
    for &child in tree.children(folder) {
        let size = scope.size(child as usize);
        if tree.is_dir(child) && scope.passes(child as usize) && size > 0 {
            heap.push((size, child));
        }
    }
}

/// Per entry, the day (since 1970-01-01, UTC) of the newest dated file the scope counts at or below it; 0 for none.
/// Two bytes per entry, filled up the folders' breadth-first order: days fit in 16 bits until 2149, and `u32` seconds
/// would take 57 MB on 14.3 million entries instead of 29.
fn newest_days(scope: &Scope) -> Vec<u16> {
    let tree = scope.tree;
    let mut newest = vec![0u16; tree.len()];
    scope.files(|i| {
        let day = u16::try_from(tree.mtime[i] / DAY).unwrap_or(u16::MAX);
        let parent = tree.parent[i] as usize;
        newest[parent] = newest[parent].max(day);
    });
    for &folder in tree.folder_order().iter().rev() {
        if folder != tree.root {
            let (f, parent) = (folder as usize, tree.parent[folder as usize] as usize);
            newest[parent] = newest[parent].max(newest[f]);
        }
    }
    newest
}

#[cfg(test)]
mod tests {
    use super::{BigOld, big_and_old, places};
    use crate::testing::add;
    use crate::{Filter, FilteredTotals, Tree, attr, flag};

    const DAY: u32 = 86_400;

    struct Drive {
        tree: Tree,
        root: u32,
        users: u32,
        obs: u32,
        public: u32,
        games: u32,
        windows: u32,
    }

    /// `.` holding `Users\{stefa\{OBS\{400, 300, 300}, 10}, Public\{20}}`, `Games\{G1\{300}, G2\{300}, G3\{300}}` and
    /// `Windows\{50}`: OBS holds Users' space, Games is spread over three folders of a third each.
    fn drive() -> Drive {
        let mut t = Tree::default();
        let root = add(&mut t, ".", 0, 0, true);
        let users = add(&mut t, "Users", root, 0, true);
        let stefa = add(&mut t, "stefa", users, 0, true);
        let obs = add(&mut t, "OBS", stefa, 0, true);
        for size in [400, 300, 300] {
            add(&mut t, "rec.mkv", obs, size, false);
        }
        add(&mut t, "small.txt", stefa, 10, false);
        let public = add(&mut t, "Public", users, 0, true);
        add(&mut t, "p.txt", public, 20, false);
        let games = add(&mut t, "Games", root, 0, true);
        for name in ["G1", "G2", "G3"] {
            let game = add(&mut t, name, games, 0, true);
            add(&mut t, "data.pak", game, 300, false);
        }
        let windows = add(&mut t, "Windows", root, 0, true);
        add(&mut t, "notepad.exe", windows, 50, false);
        t.finish(root);
        Drive {
            tree: t,
            root,
            users,
            obs,
            public,
            games,
            windows,
        }
    }

    #[test]
    fn the_space_goes_where_no_folder_holds_more_than_a_third() {
        let d = drive();
        let p = places(&d.tree, d.root, None);
        assert_eq!(
            p.where_space_goes,
            [d.obs, d.games, d.windows, d.public],
            "OBS, not Users; Games, not one game"
        );
        let users = places(&d.tree, d.users, None);
        assert_eq!(
            users.where_space_goes,
            [d.obs, d.public],
            "below the zoom root"
        );
    }

    #[test]
    fn a_filter_counts_only_what_passes() {
        let d = drive();
        let mut totals = FilteredTotals::default();
        totals.compute(
            &d.tree,
            &Filter {
                size: 300..=u64::MAX,
                ..Filter::default()
            },
        );
        let p = places(&d.tree, d.root, Some(&totals));
        assert_eq!(p.where_space_goes, [d.obs, d.games]);
        let sizes: Vec<u64> = p
            .largest_files
            .iter()
            .map(|&f| d.tree.size[f as usize])
            .collect();
        assert_eq!(sizes, [400, 300, 300, 300, 300]);
    }

    #[test]
    fn the_largest_files_leave_out_what_is_not_counted() {
        let mut d = drive();
        let link = add(&mut d.tree, "copy.mkv", d.users, 5000, false);
        d.tree.flags[link as usize] |= flag::EXTRA_LINK;
        let online = add(&mut d.tree, "cloud.zip", d.users, 4000, false);
        d.tree.attrs[online as usize] = attr::RECALL_ON_DATA_ACCESS;
        let big = add(&mut d.tree, "big.iso", d.users, 3000, false);
        d.tree.finish(d.root);
        let p = places(&d.tree, d.root, None);
        let sizes: Vec<u64> = p
            .largest_files
            .iter()
            .map(|&f| d.tree.size[f as usize])
            .collect();
        assert_eq!(sizes, [3000, 400, 300, 300, 300]);
        assert_eq!(p.largest_files[0], big);
    }

    #[test]
    fn big_and_old_dates_each_place_by_its_newest_file() {
        let mut d = drive();
        let recordings = d.tree.children(d.obs).to_vec();
        d.tree.mtime[recordings[0] as usize] = 600 * DAY;
        d.tree.mtime[recordings[1] as usize] = 900 * DAY + 5;
        for game in d.tree.children(d.games).to_vec() {
            let file = d.tree.children(game)[0] as usize;
            d.tree.mtime[file] = 10 * DAY;
        }
        let public_file = d.tree.children(d.public)[0] as usize;
        d.tree.mtime[public_file] = 999 * DAY;
        let points = big_and_old(&d.tree, d.root, None, 1000 * DAY + 7);
        assert_eq!(
            points,
            [
                BigOld {
                    entry: d.obs,
                    days: 100,
                    size: 1000
                },
                BigOld {
                    entry: d.games,
                    days: 990,
                    size: 900
                },
                BigOld {
                    entry: d.public,
                    days: 1,
                    size: 20
                },
            ],
            "Windows has no dated file"
        );
    }
}
