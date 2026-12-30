//! What changed between two summaries (`docs/screens.md` § 4.8 «Comparing with a saved scan»): per folder, per
//! extension and per category, what grew and what shrank, the largest change first. A pure function: what Compare,
//! History and `diskdome-cli summary-compare` show is worded elsewhere.
//!
//! Folders match by their MFT file reference when both summaries hold one for every folder (a drive read by its index):
//! a folder moved to another parent is one [`MovedFolder`], and the move itself changes no folder (what grew inside it
//! shows on it and on the folders above it now); a renamed folder keeps its new path. Otherwise (a walk, a version 1
//! file) they match by path, and a moved folder shows as one shrunk and one grown ([`MatchedBy::Path`], which the
//! interface says).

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
/// newest path, and the folders moved to another parent, the largest first. The older summary is compared as if each
/// moved folder had already been where the newer one has it ([`Relocation`]). So the move itself changes no folder,
/// what grew inside it shows on it and on every folder above it now, and the rows add up to the drive's change.
fn by_reference(before: &Summary, after: &Summary) -> (Vec<Change<String>>, Vec<MovedFolder>) {
    let (before_paths, after_paths) = (before.paths(MAIN_SEPARATOR), after.paths(MAIN_SEPARATOR));
    let sides = Sides::new(before, after);
    let moves = sides.moves();
    let relocation = Relocation::new(&sides, &moves);
    // The newer path wins: a renamed folder keeps its new name.
    let mut path_of: HashMap<u64, &String> = HashMap::with_capacity(after.folders.len());
    path_of.extend(sides.before_refs.iter().copied().zip(&before_paths));
    path_of.extend(sides.after_refs.iter().copied().zip(&after_paths));
    let folders = changes(sides.rows_before(relocation), sides.rows_after())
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

/// Which of the two summaries a folder index is read in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum When {
    Before,
    After,
}

/// Two summaries whose every folder holds a reference: the references in the order of `folders`, and where each is.
struct Sides<'a> {
    before: &'a Summary,
    after: &'a Summary,
    before_refs: Vec<u64>,
    after_refs: Vec<u64>,
    at_before: HashMap<u64, usize>,
    at_after: HashMap<u64, usize>,
}

impl<'a> Sides<'a> {
    fn new(before: &'a Summary, after: &'a Summary) -> Self {
        let refs = |summary: &Summary| -> Vec<u64> {
            summary.folders.iter().filter_map(|f| f.reference).collect()
        };
        let at = |refs: &[u64]| -> HashMap<u64, usize> {
            refs.iter().enumerate().map(|(i, &r)| (r, i)).collect()
        };
        let (before_refs, after_refs) = (refs(before), refs(after));
        Self {
            before,
            after,
            at_before: at(&before_refs),
            at_after: at(&after_refs),
            before_refs,
            after_refs,
        }
    }

    /// (index before, index after) of each folder in both whose parent changed; the root never moves.
    fn moves(&self) -> Vec<(usize, usize)> {
        let parent =
            |summary: &Summary, refs: &[u64], i: usize| refs[summary.folders[i].parent as usize];
        (1..self.after.folders.len())
            .filter_map(|a| {
                let &b = self.at_before.get(&self.after_refs[a])?;
                let moved = parent(self.before, &self.before_refs, b)
                    != parent(self.after, &self.after_refs, a);
                (b != 0 && moved).then_some((b, a))
            })
            .collect()
    }

    /// The older summary's folders below the root as `relocation` moves them, then the folders above a new place that
    /// it does not list, as rows of nothing moved.
    fn rows_before(&self, relocation: Relocation) -> Vec<(u64, Totals)> {
        let Relocation {
            taken,
            given,
            unlisted,
        } = relocation;
        let moved = |reference: u64, totals: Totals| {
            let mut out = totals;
            if let Some(&plus) = given.get(&reference) {
                out.merge(plus);
            }
            let minus = taken.get(&reference).copied().unwrap_or_default();
            Totals {
                files: out.files.saturating_sub(minus.files),
                size: out.size.saturating_sub(minus.size),
                alloc: out.alloc.saturating_sub(minus.alloc),
            }
        };
        self.before_refs
            .iter()
            .zip(&self.before.folders)
            .skip(1)
            .map(|(&reference, folder)| (reference, folder.totals))
            .chain(
                unlisted
                    .into_iter()
                    .map(|reference| (reference, Totals::default())),
            )
            .map(|(reference, totals)| (reference, moved(reference, totals)))
            .collect()
    }

    /// The newer summary's folders below the root, as they are.
    fn rows_after(&self) -> Vec<(u64, Totals)> {
        self.after_refs
            .iter()
            .zip(&self.after.folders)
            .skip(1)
            .map(|(&reference, folder)| (reference, folder.totals))
            .collect()
    }

    /// The references of the folders above folder `i` of the summary `when`, up to the root. Past the first step, a
    /// folder the newer summary lists is followed to its parent there: the places every move leads to, so the chains
    /// of nested moves meet.
    fn above(&self, mut when: When, mut i: usize) -> Vec<u64> {
        let mut out = Vec::new();
        // Every folder's parent comes before it (the file's reader checks it), so this reaches the root; a summary
        // built otherwise, with a reference twice, stops at this many steps instead of looping.
        let most = self.before_refs.len() + self.after_refs.len();
        while out.len() < most {
            let (summary, refs) = match when {
                When::After => (self.after, &self.after_refs),
                When::Before => (self.before, &self.before_refs),
            };
            let Some(parent) = summary
                .folders
                .get(i)
                .map(|f| f.parent as usize)
                .filter(|&parent| parent < i)
            else {
                break;
            };
            let reference = refs[parent];
            out.push(reference);
            (when, i) = match self.at_after.get(&reference) {
                Some(&j) => (When::After, j),
                None => (When::Before, parent),
            };
        }
        out
    }
}

/// What the moves shift in the older summary: each moved folder's older totals taken off the folders above its old
/// place and given to those above its new place.
struct Relocation {
    taken: HashMap<u64, Totals>,
    given: HashMap<u64, Totals>,
    /// Folders above a new place that the older summary does not list: rows of their own, in the order met.
    unlisted: Vec<u64>,
}

impl Relocation {
    fn new(sides: &Sides, moves: &[(usize, usize)]) -> Self {
        let mut out = Relocation {
            taken: HashMap::new(),
            given: HashMap::new(),
            unlisted: Vec::new(),
        };
        for &(b, a) in moves {
            let amount = sides.before.folders[b].totals;
            for reference in sides.above(When::Before, b) {
                out.taken.entry(reference).or_default().merge(amount);
            }
            for reference in sides.above(When::After, a) {
                out.given.entry(reference).or_default().merge(amount);
                let listed =
                    sides.at_before.contains_key(&reference) || reference == sides.after_refs[0];
                if !listed && !out.unlisted.contains(&reference) {
                    out.unlisted.push(reference);
                }
            }
        }
        out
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

    use super::{Comparison, MatchedBy, MovedFolder, compare};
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
        old_bin: u32,
        documents: u32,
        temp: u32,
    }

    /// Each folder change's path and size on disk gained, in order.
    fn rows(changes: &Comparison) -> Vec<(&str, i64)> {
        changes
            .folders
            .iter()
            .map(|change| (change.key.as_str(), change.alloc_change()))
            .collect()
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
        let old_bin = add(&mut tree, "old.bin", old, 800, false);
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
            old_bin,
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
    fn a_folder_moved_between_siblings_that_grew_shows_on_it_and_its_new_parents() {
        let mut drive = moving_drive();
        let before = summary_of(&drive.tree);
        drive.tree.move_to(drive.iso, drive.documents);
        drive.tree.set_own(drive.big, 6_000, 6_000, 0, 0);
        let after = summary_of(&drive.tree);
        let changes = compare(&before, &after);
        let rows = rows(&changes);
        let iso = path(&["Documents", "ISO"]);
        let grown = 1_000 * i64::from(CLUSTER);
        assert_eq!(
            rows,
            [("Documents", grown), (iso.as_str(), grown)],
            "Downloads, the old parent, did not change"
        );
        assert_eq!(changes.moved.len(), 1);
        let top: i64 = rows
            .iter()
            .filter(|(key, _)| !key.contains(MAIN_SEPARATOR_STR))
            .map(|(_, change)| change)
            .sum();
        let drive_change = after.folders[0].totals.alloc - before.folders[0].totals.alloc;
        assert_eq!(
            top, drive_change as i64,
            "the top rows add up to the drive's change"
        );
    }

    #[test]
    fn a_folder_moved_inside_one_folder_that_grew_shows_on_it_and_that_folder() {
        let mut drive = moving_drive();
        let before = summary_of(&drive.tree);
        // Downloads\ISO\Old to Downloads\Old, its file 800 → 1,800 bytes.
        drive.tree.move_to(drive.old, drive.downloads);
        drive.tree.set_own(drive.old_bin, 1_800, 1_800, 0, 0);
        let changes = compare(&before, &summary_of(&drive.tree));
        let old = path(&["Downloads", "Old"]);
        let grown = 1_000 * i64::from(CLUSTER);
        assert_eq!(
            rows(&changes),
            [("Downloads", grown), (old.as_str(), grown)],
            "ISO, the old parent, did not change"
        );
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
