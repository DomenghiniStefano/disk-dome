//! Rename (F2) and Move to… (`docs/screens.md` § 6.5 Rename, Move to…, Conflicts, «Partly done»; § 6.13; § 6.14
//! NameTaken / NameInvalid / NoSpace; rule 3). The rules they are checked with, written once and tested here: a new name
//! as Windows checks it and against the names of its folder ([`name_problem`]), where a destination is in the scan
//! ([`folder_at`]), why «Move» cannot go now ([`move_block`]) and what a conflict's answer asks of the engine
//! ([`conflict_of`]).

use std::path::{Path, PathBuf};

use diskdome_core::protected::{find, same_name};
use diskdome_core::{NONE, Tree};
use diskdome_platform::file_ops::{Conflict, NameProblem, check_name};

use crate::generated::{ConflictChoice, MoveBlock, RenameProblem};

/// What is wrong with `typed` as entry `entry`'s new name (§ 6.5): Windows' rules first (`check_name`), then a name its
/// folder already holds, case ignored, the entry's own name in another case being no conflict. With the character
/// Windows refuses, for its words.
pub fn name_problem(tree: &Tree, entry: u32, typed: &str) -> (RenameProblem, Option<char>) {
    if let Err(problem) = check_name(typed) {
        return match problem {
            NameProblem::Empty => (RenameProblem::Empty, None),
            NameProblem::Character(c) => (RenameProblem::Character, Some(c)),
            NameProblem::Reserved => (RenameProblem::Reserved, None),
            NameProblem::TrailingDotOrSpace => (RenameProblem::TrailingDotOrSpace, None),
            NameProblem::TooLong => (RenameProblem::TooLong, None),
        };
    }
    let parent = tree.parent.get(entry as usize).copied().unwrap_or(NONE);
    let taken = parent != NONE
        && parent != entry
        && tree
            .children(parent)
            .iter()
            .any(|&other| other != entry && same_name(tree.name(other), typed));
    let problem = if taken {
        RenameProblem::Taken
    } else {
        RenameProblem::None
    };
    (problem, None)
}

/// `path`'s parts below `root`, compared as Windows compares names; `None` when `path` is neither `root` nor below it.
fn below(root: &Path, path: &Path) -> Option<Vec<String>> {
    let parts = |path: &Path| -> Vec<String> {
        path.components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect()
    };
    let (root, path) = (parts(root), parts(path));
    let within = path.len() >= root.len() && root.iter().zip(&path).all(|(a, b)| same_name(a, b));
    within.then(|| path[root.len()..].to_vec())
}

/// Whether `path` is `folder` or below it, names compared as Windows does.
pub fn inside(path: &Path, folder: &Path) -> bool {
    below(folder, path).is_some()
}

/// The folder of `tree`, a scan of `root`, at `path`: a move into it edits the tree in place (§ 6.5 «Moves and copies
/// too update the model»). `None` when the scan does not hold it (another drive, a folder not scanned).
pub fn folder_at(tree: &Tree, root: &Path, path: &Path) -> Option<u32> {
    find(tree, &below(root, path)?)
}

/// What a destination is, read off the interface's thread (`FileOps::is_folder`, `same_volume`, `free_space`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Destination {
    pub folder: bool,
    /// On the items' volume: the move is a rename and needs no room.
    pub same_volume: bool,
    /// The bytes this user may write there; `None` when Windows cannot say.
    pub free: Option<u64>,
}

/// Whether the item at `path` is already in `folder`.
fn already_in(path: &Path, folder: &Path) -> bool {
    path.parent().is_some_and(|parent| {
        below(folder, parent).is_some_and(|rest| rest.is_empty())
    })
}

/// The bytes a move of `items` (each item's path and size) into `into` copies: those not already there.
pub fn need(items: &[(PathBuf, u64)], into: &Path) -> u64 {
    items
        .iter()
        .filter(|(path, _)| !already_in(path, into))
        .map(|&(_, bytes)| bytes)
        .sum()
}

/// Why a move of `items` (each item's path and size; the system items not included already left out) into `into`
/// cannot go now (§ 6.5, § 6.14 NoSpace), `destination` being what `into` is (`None` while it is read). `none` when it
/// can.
pub fn move_block(
    items: &[(PathBuf, u64)],
    into: &Path,
    destination: Option<Destination>,
) -> MoveBlock {
    if into.as_os_str().is_empty() {
        return MoveBlock::NoFolder;
    }
    if items.is_empty() {
        return MoveBlock::OnlySystem;
    }
    let Some(destination) = destination else {
        return MoveBlock::Checking;
    };
    if !destination.folder {
        return MoveBlock::NotFolder;
    }
    if items.iter().any(|(path, _)| inside(into, path)) {
        return MoveBlock::IntoItself;
    }
    if items.iter().all(|(path, _)| already_in(path, into)) {
        return MoveBlock::AlreadyThere;
    }
    let short = destination
        .free
        .is_some_and(|free| free < need(items, into));
    if !destination.same_volume && short {
        return MoveBlock::NoSpace;
    }
    MoveBlock::None
}

/// The engine's choice for a conflict answered `choice` (§ 6.5 Conflicts): «Replace» is «Merge» when both items are
/// folders. `None` for «Cancel all».
pub fn conflict_of(choice: ConflictChoice, folders: bool) -> Option<Conflict> {
    match choice {
        ConflictChoice::KeepBoth => Some(Conflict::KeepBoth),
        ConflictChoice::Replace if folders => Some(Conflict::Merge),
        ConflictChoice::Replace => Some(Conflict::Replace),
        ConflictChoice::Skip => Some(Conflict::Skip),
        ConflictChoice::CancelAll => None,
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use diskdome_platform::file_ops::Conflict;

    use super::{Destination, conflict_of, folder_at, move_block, name_problem, need};
    use crate::generated::{ConflictChoice, MoveBlock, RenameProblem};
    use crate::test_tree::{add, empty};

    /// The drive's root as the scans name it, and paths below it joined as the app joins them.
    const ROOT: &str = "C:\\";

    fn at(parts: &[&str]) -> PathBuf {
        parts.iter().fold(PathBuf::from(ROOT), |path, part| path.join(part))
    }

    /// § 6.5: Windows' rules, a name its folder holds in any case, and the entry's own name in another case.
    #[test]
    fn a_new_name_is_checked_as_windows_does_and_against_its_folder() {
        let mut tree = empty();
        let root = add(&mut tree, ROOT, 0, 0, true);
        let report = add(&mut tree, "Report.pdf", root, 10, false);
        add(&mut tree, "notes.txt", root, 10, false);
        tree.finish(root);
        let cases: [(&str, RenameProblem, Option<char>); 7] = [
            ("Budget.pdf", RenameProblem::None, None),
            ("report.PDF", RenameProblem::None, None),
            ("NOTES.txt", RenameProblem::Taken, None),
            ("a:b", RenameProblem::Character, Some(':')),
            ("COM1.txt", RenameProblem::Reserved, None),
            ("draft.", RenameProblem::TrailingDotOrSpace, None),
            ("", RenameProblem::Empty, None),
        ];
        for (typed, problem, character) in cases {
            assert_eq!(
                name_problem(&tree, report, typed),
                (problem, character),
                "{typed:?}"
            );
        }
    }

    /// A destination inside the scan is found by its names in any case; one outside it is not.
    #[test]
    fn a_destination_in_the_scan_is_found_by_its_names() {
        let mut tree = empty();
        let root = add(&mut tree, ROOT, 0, 0, true);
        let users = add(&mut tree, "Users", root, 0, true);
        let archive = add(&mut tree, "Archive", users, 0, true);
        tree.finish(root);
        let root_path = Path::new(ROOT);
        assert_eq!(
            folder_at(&tree, root_path, &at(&["users", "ARCHIVE"])),
            Some(archive)
        );
        assert_eq!(folder_at(&tree, root_path, root_path), Some(root));
        assert_eq!(folder_at(&tree, root_path, Path::new("D:\\Archive")), None);
        assert_eq!(folder_at(&tree, root_path, &at(&["Users", "Missing"])), None);
    }

    /// § 6.5, § 6.14: no destination, a folder being read or missing, into itself, already there, and the room another
    /// drive needs (the same drive needs none).
    #[test]
    fn move_waits_for_a_folder_that_can_take_the_items() {
        let items = vec![(at(&["Videos", "film.mkv"]), 50), (at(&["Videos", "Clips"]), 30)];
        let other = |free| {
            Some(Destination {
                folder: true,
                same_volume: false,
                free: Some(free),
            })
        };
        let same = Some(Destination {
            folder: true,
            same_volume: true,
            free: Some(0),
        });
        let archive = Path::new("D:\\Archive");
        assert_eq!(move_block(&items, Path::new(""), same), MoveBlock::NoFolder);
        assert_eq!(move_block(&[], archive, same), MoveBlock::OnlySystem);
        assert_eq!(move_block(&items, archive, None), MoveBlock::Checking);
        let missing = Some(Destination {
            folder: false,
            same_volume: false,
            free: None,
        });
        assert_eq!(move_block(&items, archive, missing), MoveBlock::NotFolder);
        assert_eq!(
            move_block(&items, &at(&["Videos", "clips", "2024"]), same),
            MoveBlock::IntoItself
        );
        assert_eq!(
            move_block(&items, &at(&["videos"]), same),
            MoveBlock::AlreadyThere
        );
        assert_eq!(move_block(&items, archive, other(79)), MoveBlock::NoSpace);
        assert_eq!(move_block(&items, archive, other(80)), MoveBlock::None);
        assert_eq!(move_block(&items, &at(&["Archive"]), same), MoveBlock::None);
        assert_eq!(need(&items, archive), 80);
    }

    /// § 6.5 Conflicts: «Replace» is «Merge» for two folders; «Cancel all» asks for nothing.
    #[test]
    fn a_conflicts_answer_is_the_engines_choice() {
        assert_eq!(
            conflict_of(ConflictChoice::KeepBoth, true),
            Some(Conflict::KeepBoth)
        );
        assert_eq!(
            conflict_of(ConflictChoice::Replace, false),
            Some(Conflict::Replace)
        );
        assert_eq!(
            conflict_of(ConflictChoice::Replace, true),
            Some(Conflict::Merge)
        );
        assert_eq!(conflict_of(ConflictChoice::Skip, false), Some(Conflict::Skip));
        assert_eq!(conflict_of(ConflictChoice::CancelAll, false), None);
    }
}
