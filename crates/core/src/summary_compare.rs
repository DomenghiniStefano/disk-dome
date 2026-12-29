//! What changed between two summaries (`docs/screens.md` § 4.8 «Comparing with a saved scan»): per folder, per
//! extension and per category, what grew and what shrank, the largest change first. A pure function: what Compare,
//! History and `diskdome-cli summary-compare` show is worded elsewhere.
//!
//! Folders match by their MFT file reference when both summaries hold one for every folder (a drive read by its index):
//! a folder moved to another parent is one [`MovedFolder`], and its move changes no folder above it; a renamed folder
//! keeps its new path. Otherwise (a walk, a version 1 file) they match by path, and a moved folder shows as one shrunk
//! and one grown ([`MatchedBy::Path`], which the interface says).

use std::collections::HashMap;
use std::hash::Hash;
use std::path::MAIN_SEPARATOR;

use crate::category::FileCategory;
use crate::{Extension, Summary, Totals};

/// One thing's totals in the older and the newer summary; `None` where that summary does not list it (it did not
/// exist, or held too little to be kept).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change<K> {
    pub key: K,
    pub before: Option<Totals>,
    pub after: Option<Totals>,
}

impl<K> Change<K> {
    /// Size on disk gained, bytes; negative when it shrank. A side not listed counts as nothing.
    pub fn alloc_change(&self) -> i64 {
        let alloc =
            |side: Option<Totals>| side.map_or(0, |t| i64::try_from(t.alloc).unwrap_or(i64::MAX));
        alloc(self.after).saturating_sub(alloc(self.before))
    }
}

/// How two summaries' folders were matched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchedBy {
    /// By MFT file reference: the same folder after a move or a rename.
    Reference,
    /// By path: a moved folder is one shrunk here and one grown there.
    Path,
}

/// A folder that moved to another parent between the two summaries: one line, counted neither more nor less.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovedFolder {
    /// Its path in the older summary and in the newer one.
    pub from: String,
    pub to: String,
    /// What it holds in the newer summary.
    pub totals: Totals,
}

/// Everything that changed between two summaries; what stayed the same is left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comparison {
    /// Folders by their path below the root (the newer one when both summaries list it), the platform's separator
    /// between the names; the root itself is the summaries' first folder. A moved folder is here only when its own
    /// totals changed.
    pub folders: Vec<Change<String>>,
    pub extensions: Vec<Change<(Extension, FileCategory)>>,
    pub categories: Vec<Change<FileCategory>>,
    /// Empty when matched by path.
    pub moved: Vec<MovedFolder>,
    pub matched_by: MatchedBy,
}

/// What changed from `before` to `after`, each list the largest change on disk first (ties in the order the
/// summaries list them).
pub fn compare(before: &Summary, after: &Summary) -> Comparison {
    let referenced = |summary: &Summary| summary.folders.iter().all(|f| f.reference.is_some());
    let (matched_by, folders, moved) = if referenced(before) && referenced(after) {
        let (folders, moved) = by_reference(before, after);
        (MatchedBy::Reference, folders, moved)
    } else {
        let paths = |summary: &Summary| {
            summary
                .paths(MAIN_SEPARATOR)
                .into_iter()
                .zip(summary.folders.iter().map(|folder| folder.totals))
                .skip(1)
                .collect::<Vec<_>>()
        };
        let folders = changes(paths(before), paths(after));
        (MatchedBy::Path, folders, Vec::new())
    };
    let extensions = |summary: &Summary| {
        summary
            .stats
            .extensions
            .iter()
            .map(|row| ((row.extension, row.category), row.totals))
            .collect::<Vec<_>>()
    };
    let categories = |summary: &Summary| {
        FileCategory::ALL
            .into_iter()
            .zip(summary.stats.categories)
            .collect::<Vec<_>>()
    };
    Comparison {
        folders,
        extensions: changes(extensions(before), extensions(after)),
        categories: changes(categories(before), categories(after)),
        moved,
        matched_by,
    }
}

/// The folders of two summaries matched by reference (every folder of both holds one): the changes, each under its
/// newest path, and the folders moved to another parent, the largest first. A moved folder's totals are taken off
/// every folder above it on each side, up to the nearest one that moved too (whose own move takes them off higher
/// up), so the move changes none of them.
fn by_reference(before: &Summary, after: &Summary) -> (Vec<Change<String>>, Vec<MovedFolder>) {
    let (before_paths, after_paths) = (before.paths(MAIN_SEPARATOR), after.paths(MAIN_SEPARATOR));
    let at_before: HashMap<Option<u64>, usize> = before
        .folders
        .iter()
        .enumerate()
        .map(|(i, folder)| (folder.reference, i))
        .collect();
    let parent_reference =
        |summary: &Summary, i: usize| summary.folders[summary.folders[i].parent as usize].reference;
    // (index before, index after) of each folder in both whose parent changed; the root never moves.
    let moves: Vec<(usize, usize)> = after
        .folders
        .iter()
        .enumerate()
        .skip(1)
        .filter_map(|(a, folder)| {
            let &b = at_before.get(&folder.reference)?;
            (b != 0 && parent_reference(before, b) != parent_reference(after, a)).then_some((b, a))
        })
        .collect();
    let mut before_totals: Vec<Totals> = before.folders.iter().map(|f| f.totals).collect();
    let mut after_totals: Vec<Totals> = after.folders.iter().map(|f| f.totals).collect();
    let mut moved_before = vec![false; before.folders.len()];
    let mut moved_after = vec![false; after.folders.len()];
    for &(b, a) in &moves {
        moved_before[b] = true;
        moved_after[a] = true;
    }
    for &(b, a) in &moves {
        lower_above(before, &moved_before, &mut before_totals, b);
        lower_above(after, &moved_after, &mut after_totals, a);
    }
    let rows = |summary: &Summary, totals: Vec<Totals>| {
        summary
            .folders
            .iter()
            .map(|folder| folder.reference)
            .zip(totals)
            .skip(1)
            .collect::<Vec<_>>()
    };
    // The newer path wins: a renamed folder keeps its new name.
    let mut path_of: HashMap<Option<u64>, &String> = HashMap::with_capacity(after.folders.len());
    for (summary, paths) in [(before, &before_paths), (after, &after_paths)] {
        path_of.extend(summary.folders.iter().map(|f| f.reference).zip(paths));
    }
    let folders = changes(rows(before, before_totals), rows(after, after_totals))
        .into_iter()
        .map(|change| Change {
            key: path_of
                .get(&change.key)
                .map_or_else(String::new, |path| (*path).clone()),
            before: change.before,
            after: change.after,
        })
        .collect();
    let mut moved: Vec<MovedFolder> = moves
        .into_iter()
        .map(|(b, a)| MovedFolder {
            from: before_paths[b].clone(),
            to: after_paths[a].clone(),
            totals: after.folders[a].totals,
        })
        .collect();
    moved.sort_by_key(|folder| std::cmp::Reverse(folder.totals.alloc));
    (folders, moved)
}

/// Takes folder `i`'s own totals off each folder above it in `totals`, stopping after the first that is `moved`.
fn lower_above(summary: &Summary, moved: &[bool], totals: &mut [Totals], i: usize) {
    let amount = summary.folders[i].totals;
    let mut at = i;
    // Every folder's parent comes before it (the file's reader checks it), so this reaches the root; a summary built
    // otherwise stops instead of looping.
    while let Some(parent) = summary.folders.get(at).map(|f| f.parent as usize)
        && parent < at
    {
        at = parent;
        let t = &mut totals[at];
        *t = Totals {
            files: t.files.saturating_sub(amount.files),
            size: t.size.saturating_sub(amount.size),
            alloc: t.alloc.saturating_sub(amount.alloc),
        };
        if moved[at] {
            break;
        }
    }
}

/// The keys of `before` and `after` matched, the unchanged ones dropped, the largest change first.
fn changes<K: Eq + Hash + Clone>(
    before: Vec<(K, Totals)>,
    after: Vec<(K, Totals)>,
) -> Vec<Change<K>> {
    let mut out: Vec<Change<K>> = Vec::with_capacity(before.len().max(after.len()));
    let mut at: HashMap<K, usize> = HashMap::with_capacity(out.capacity());
    for (key, totals) in before {
        at.insert(key.clone(), out.len());
        out.push(Change {
            key,
            before: Some(totals),
            after: None,
        });
    }
    for (key, totals) in after {
        match at.get(&key) {
            Some(&i) => out[i].after = Some(totals),
            None => out.push(Change {
                key,
                before: None,
                after: Some(totals),
            }),
        }
    }
    out.retain(|change| change.before != change.after);
    // Stable: equal changes keep the summaries' order, so the result never depends on the hash map.
    out.sort_by_key(|change| std::cmp::Reverse(change.alloc_change().unsigned_abs()));
    out
}

#[cfg(test)]
mod tests {
    use std::path::MAIN_SEPARATOR_STR;

    use super::{MatchedBy, MovedFolder, compare};
    use crate::category::FileCategory;
    use crate::summary::tests::{CLUSTER, empty, summary_of};
    use crate::testing::add;
    use crate::{Keyed, Summary, Totals, Tree};

    /// C: with Games (`games` bytes), Photos (`photos` bytes, left out when 0) and Temp (100 bytes in a .tmp file).
    fn drive(games: u64, photos: u64) -> Summary {
        let mut tree = empty();
        let root = add(&mut tree, "C:", 0, 0, true);
        let folder = |tree: &mut Tree, name: &str, file: &str, size: u64| {
            let at = add(tree, name, root, 0, true);
            add(tree, file, at, size, false);
        };
        folder(&mut tree, "Games", "game.pak", games);
        if photos > 0 {
            folder(&mut tree, "Photos", "a.jpg", photos);
        }
        folder(&mut tree, "Temp", "x.tmp", 100);
        tree.finish(root);
        summary_of(&tree)
    }

    #[test]
    fn folders_that_grew_or_shrank_come_largest_change_first() {
        let before = drive(5_000, 2_000);
        let after = drive(5_500, 500);
        let changes = compare(&before, &after);
        let rows: Vec<(&str, i64)> = changes
            .folders
            .iter()
            .map(|change| (change.key.as_str(), change.alloc_change()))
            .collect();
        let cluster = i64::from(CLUSTER);
        assert_eq!(
            rows,
            [("Photos", -1_500 * cluster), ("Games", 500 * cluster)],
            "the larger change first, whichever way; Temp did not change"
        );
    }

    #[test]
    fn a_folder_in_one_summary_only_has_no_other_side() {
        let changes = compare(&drive(5_000, 0), &drive(5_000, 2_000));
        let photos = &changes.folders[0];
        assert_eq!(photos.key, "Photos");
        assert_eq!(photos.before, None);
        assert_eq!(photos.after.map(|t| t.files), Some(1));
    }

    #[test]
    fn extensions_and_categories_say_what_changed() {
        let changes = compare(&drive(5_000, 2_000), &drive(5_000, 0));
        let extensions: Vec<&str> = changes
            .extensions
            .iter()
            .map(|change| change.key.0.as_str())
            .collect();
        assert_eq!(extensions, ["jpg"]);
        assert_eq!(changes.extensions[0].after, None);
        let categories: Vec<FileCategory> =
            changes.categories.iter().map(|change| change.key).collect();
        assert_eq!(
            categories,
            [FileCategory::Image],
            "the category row is kept, its files gone"
        );
        assert_eq!(changes.categories[0].after.map(|t| t.files), Some(0));
    }

    /// The entries of [`moving_drive`] that the tests move, rename or grow.
    struct Moving {
        tree: Tree,
        downloads: u32,
        iso: u32,
        big: u32,
        old: u32,
        documents: u32,
        temp: u32,
    }

    /// C: with Downloads (a.zip, 1,000 bytes; ISO with big.iso, 5,000 bytes; ISO\Old with old.bin, 800 bytes),
    /// Documents (a.doc, 100 bytes) and Temp (x.tmp, 100 bytes); every folder with an MFT sequence number, as a drive
    /// read by its index.
    fn moving_drive() -> Moving {
        let mut tree = empty();
        let root = add(&mut tree, "C:", 0, 0, true);
        let downloads = add(&mut tree, "Downloads", root, 0, true);
        add(&mut tree, "a.zip", downloads, 1_000, false);
        let iso = add(&mut tree, "ISO", downloads, 0, true);
        let big = add(&mut tree, "big.iso", iso, 5_000, false);
        let old = add(&mut tree, "Old", iso, 0, true);
        add(&mut tree, "old.bin", old, 800, false);
        let documents = add(&mut tree, "Documents", root, 0, true);
        add(&mut tree, "a.doc", documents, 100, false);
        let temp = add(&mut tree, "Temp", root, 0, true);
        add(&mut tree, "x.tmp", temp, 100, false);
        tree.finish(root);
        tree.side.folder_sequences = Keyed::from_unsorted(
            [root, downloads, iso, old, documents, temp]
                .into_iter()
                .map(|folder| (folder, 1))
                .collect(),
        );
        Moving {
            tree,
            downloads,
            iso,
            big,
            old,
            documents,
            temp,
        }
    }

    fn path(names: &[&str]) -> String {
        names.join(MAIN_SEPARATOR_STR)
    }

    /// `bytes` in files of 1 byte per cluster, as [`add`] makes them.
    fn totals(files: u64, bytes: u64) -> Totals {
        Totals {
            files,
            size: bytes,
            alloc: bytes * u64::from(CLUSTER),
        }
    }

    #[test]
    fn a_moved_folder_is_one_line_and_changes_no_folder_above_it() {
        let mut drive = moving_drive();
        let before = summary_of(&drive.tree);
        drive.tree.move_to(drive.iso, drive.documents);
        let changes = compare(&before, &summary_of(&drive.tree));
        assert_eq!(changes.matched_by, MatchedBy::Reference);
        assert_eq!(
            changes.moved,
            [MovedFolder {
                from: path(&["Downloads", "ISO"]),
                to: path(&["Documents", "ISO"]),
                totals: totals(2, 5_800),
            }]
        );
        assert!(
            changes.folders.is_empty(),
            "Downloads and Documents neither shrank nor grew: {:?}",
            changes.folders
        );
    }

    #[test]
    fn a_folder_moved_out_of_a_moved_folder_is_taken_off_once() {
        let mut drive = moving_drive();
        let before = summary_of(&drive.tree);
        drive.tree.move_to(drive.iso, drive.documents);
        drive.tree.move_to(drive.old, drive.temp);
        let changes = compare(&before, &summary_of(&drive.tree));
        let moved: Vec<(&str, &str)> = changes
            .moved
            .iter()
            .map(|m| (m.from.as_str(), m.to.as_str()))
            .collect();
        let (iso_from, iso_to) = (path(&["Downloads", "ISO"]), path(&["Documents", "ISO"]));
        let (old_from, old_to) = (path(&["Downloads", "ISO", "Old"]), path(&["Temp", "Old"]));
        assert_eq!(
            moved,
            [
                (iso_from.as_str(), iso_to.as_str()),
                (old_from.as_str(), old_to.as_str())
            ],
            "the largest first"
        );
        assert!(
            changes.folders.is_empty(),
            "no folder above either changed: {:?}",
            changes.folders
        );
    }

    #[test]
    fn a_moved_folder_that_grew_is_also_a_change_under_its_new_path() {
        let mut drive = moving_drive();
        let before = summary_of(&drive.tree);
        drive.tree.move_to(drive.iso, drive.documents);
        drive.tree.set_own(drive.big, 6_000, 6_000, 0, 0);
        let changes = compare(&before, &summary_of(&drive.tree));
        let rows: Vec<(&str, i64)> = changes
            .folders
            .iter()
            .map(|change| (change.key.as_str(), change.alloc_change()))
            .collect();
        let iso = path(&["Documents", "ISO"]);
        assert_eq!(rows, [(iso.as_str(), 1_000 * i64::from(CLUSTER))]);
        assert_eq!(changes.moved.len(), 1);
    }

    #[test]
    fn a_renamed_folder_keeps_its_new_name_and_is_not_moved() {
        let mut drive = moving_drive();
        let before = summary_of(&drive.tree);
        drive.tree.rename(drive.downloads, "Téléchargements");
        drive.tree.set_own(drive.big, 6_000, 6_000, 0, 0);
        let changes = compare(&before, &summary_of(&drive.tree));
        let keys: Vec<&str> = changes.folders.iter().map(|c| c.key.as_str()).collect();
        let iso = path(&["Téléchargements", "ISO"]);
        assert_eq!(keys, ["Téléchargements", iso.as_str()]);
        assert!(changes.moved.is_empty(), "{:?}", changes.moved);
    }

    #[test]
    fn a_summary_without_references_matches_by_path() {
        let mut drive = moving_drive();
        let before = summary_of(&drive.tree);
        drive.tree.move_to(drive.iso, drive.documents);
        // The newer scan walked the folders: no references, as a version 1 file.
        drive.tree.side.folder_sequences = Keyed::default();
        let changes = compare(&before, &summary_of(&drive.tree));
        assert_eq!(changes.matched_by, MatchedBy::Path);
        assert!(changes.moved.is_empty(), "{:?}", changes.moved);
        let (old, new) = (path(&["Downloads", "ISO"]), path(&["Documents", "ISO"]));
        let iso: Vec<(Option<Totals>, Option<Totals>)> = changes
            .folders
            .iter()
            .filter(|c| c.key == old || c.key == new)
            .map(|c| (c.before, c.after))
            .collect();
        assert_eq!(
            iso,
            [
                (Some(totals(2, 5_800)), None),
                (None, Some(totals(2, 5_800)))
            ],
            "shrunk here, grown there"
        );
    }
}
