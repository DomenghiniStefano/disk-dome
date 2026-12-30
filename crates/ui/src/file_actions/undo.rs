//! Undo of the file actions (`docs/screens.md` § 6.5 Undo): the last [`UNDO_STEPS`] actions of the session, each taken
//! back by Ctrl+Z on the drive shown or its notice's «Undo» as a job of the same queue, and forgotten when F5 reads
//! again the folder they point into (§ 6.17, rule 3).

use std::path::PathBuf;
use std::sync::{RwLock, Weak as TreeWeak};

use diskdome_core::{Clusters, NONE, Tree};
use diskdome_platform::file_ops::{Conflict, Recycled};

use super::{JobItem, STATE, launch};
use crate::explore_selection::covered;
use crate::explore_tree::read;
use crate::file_queue::{Act, Task, To};
use crate::generated::{MainWindow, NoticeWhat};
use crate::{navigation, notices, scan};

/// Undo keeps this many actions of the session (§ 6.5).
const UNDO_STEPS: usize = 10;

/// One item sent to the Recycle Bin, for Undo: its entry in the tree it was taken out of, the folder it was in, what
/// the bin recorded of it, and whether its clusters went to another name of the same file (a hard link, § 6.4
/// point 5): it comes back without them.
#[derive(Debug, Clone)]
pub struct Removed {
    pub entry: u32,
    pub parent: u32,
    pub recycled: Recycled,
    pub clusters: Clusters,
}

/// One item renamed, for Undo: its entry, its path now and the name it had.
#[derive(Debug, Clone)]
pub struct Renamed {
    pub entry: u32,
    pub path: PathBuf,
    pub old_name: String,
}

/// One item moved, for Undo: its entry (in the tree it moved in, or was taken out of when it left the scan), the folder
/// it left (its entry and its path), its path now, and the item «Replace» sent to the Recycle Bin in its place (its
/// entry taken out of the tree, `NONE` when none), which comes back with it.
#[derive(Debug, Clone)]
pub struct MovedItem {
    pub entry: u32,
    pub parent: u32,
    pub folder: PathBuf,
    pub path: PathBuf,
    pub replaced: Option<Recycled>,
    pub partner: u32,
}

/// What an action Undo can take back did (§ 6.5 Undo): items sent to the Recycle Bin (restored to their folder), a
/// rename (the old name back), items moved (each back into the folder it left; a folder merged into another cannot be
/// told apart from it, so it is not kept).
#[derive(Debug, Clone)]
pub enum UndoItems {
    Recycled(Vec<Removed>),
    Renamed(Vec<Renamed>),
    Moved(Vec<MovedItem>),
}

impl UndoItems {
    /// Whether an item, or the place one comes back into, is an entry `inside` accepts.
    fn points_into(&self, inside: &impl Fn(u32) -> bool) -> bool {
        match self {
            Self::Recycled(removed) => removed.iter().any(|item| inside(item.parent)),
            Self::Renamed(renamed) => renamed.iter().any(|item| inside(item.entry)),
            Self::Moved(moved) => moved
                .iter()
                .any(|item| inside(item.entry) || inside(item.parent)),
        }
    }

    /// What a job of `act` keeps for Undo, empty: an Undo itself keeps nothing (its kind's list stays empty).
    pub(super) fn of(act: Act) -> Self {
        match act {
            Act::Recycle | Act::Delete | Act::Restore => Self::Recycled(Vec::new()),
            Act::Rename | Act::RenameBack => Self::Renamed(Vec::new()),
            Act::Move | Act::MoveBack => Self::Moved(Vec::new()),
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        match self {
            Self::Recycled(items) => items.is_empty(),
            Self::Renamed(items) => items.is_empty(),
            Self::Moved(items) => items.is_empty(),
        }
    }
}

/// One action Undo can take back (§ 6.5): its id (the notice's «Undo» names it), its drive and root, the scan it
/// edited (gone once the drive is scanned again: the files still come back, the tree is not edited), and what it did.
#[derive(Debug, Clone)]
pub struct UndoStep {
    pub id: i32,
    pub drive: String,
    pub root: PathBuf,
    pub tree: TreeWeak<RwLock<Tree>>,
    pub items: UndoItems,
}

/// Keeps `step` for Undo, the newest last; the oldest goes past [`UNDO_STEPS`].
pub(super) fn push_undo(step: UndoStep) {
    STATE.with_borrow_mut(|state| {
        state.undo.push(step);
        if state.undo.len() > UNDO_STEPS {
            state.undo.remove(0);
        }
    });
}

/// Whether Undo has an action of `drive` to take back (Ctrl+Z acts on the drive shown).
pub fn can_undo(drive: &str) -> bool {
    STATE.with_borrow(|state| state.undo.iter().any(|step| step.drive == drive))
}

/// Ctrl+Z (§ 6.5): the last action of the drive shown that the Recycle Bin can take back.
pub(super) fn undo_shown(window: &MainWindow) {
    let Some(drive) = navigation::shown_drive(window) else {
        return;
    };
    let id = STATE.with_borrow(|state| {
        state
            .undo
            .iter()
            .rev()
            .find(|step| step.drive == drive.name.as_str())
            .map(|step| step.id)
    });
    if let Some(id) = id {
        undo(window, id);
    }
}

/// Undo of step `id` (Ctrl+Z, the notice's «Undo», § 6.5): its items come back as they were, each one into the tree
/// with its totals as it comes back: out of the Recycle Bin into its folder, its old name, or back into the folder it
/// left (and the item «Replace» recycled there out of the bin). Nothing when the step was taken back already; its
/// notice closes. Nothing while a folder of its drive is read again (F5): its items may be inside it.
pub fn undo(window: &MainWindow, id: i32) {
    let Some(step) = STATE.with_borrow_mut(|state| {
        let at = state.undo.iter().position(|step| step.id == id)?;
        if scan::rescanning(&state.undo[at].drive) {
            return None;
        }
        Some(state.undo.remove(at))
    }) else {
        return;
    };
    let shown = notices::shown(window);
    let undoable = matches!(
        shown.what,
        NoticeWhat::Recycled | NoticeWhat::Renamed | NoticeWhat::Moved
    );
    if undoable && shown.step == id {
        notices::withdraw(window);
    }
    let edited = step.tree.upgrade();
    // An entry's name and size in the scan the step edited (none once it was dropped).
    let facts = |entry: u32| {
        edited.as_ref().map_or((String::new(), 0), |tree| {
            let tree = read(tree);
            (
                tree.name(entry).to_owned(),
                tree.size.get(entry as usize).copied().unwrap_or(0),
            )
        })
    };
    let (act, pairs): (Act, Vec<(JobItem, Task)>) = match step.items {
        UndoItems::Recycled(removed) => (Act::Restore, restores(removed, facts)),
        UndoItems::Renamed(renamed) => (Act::RenameBack, renames_back(renamed, facts)),
        UndoItems::Moved(moved) => (Act::MoveBack, moves_back(moved, facts)),
    };
    let (items, tasks) = pairs.into_iter().unzip();
    launch(
        window,
        act,
        (step.drive, step.root, step.tree),
        items,
        tasks,
    );
}

/// The jobs' items and tasks of an Undo of the Recycle Bin: each item out of the bin, back where it was; `facts` gives
/// an entry's name and size.
fn restores(removed: Vec<Removed>, facts: impl Fn(u32) -> (String, u64)) -> Vec<(JobItem, Task)> {
    removed
        .into_iter()
        .map(|removed| {
            let (name, bytes) = facts(removed.entry);
            let path = removed.recycled.original.clone();
            let mut item =
                JobItem::new(removed.entry, removed.parent, name, path.clone(), To::Here);
            item.clusters = removed.clusters;
            let task = Task {
                path,
                bytes,
                recycled: Some(removed.recycled),
                to: To::Here,
            };
            (item, task)
        })
        .collect()
}

/// The jobs' items and tasks of an Undo of a rename: each item its old name.
fn renames_back(
    renamed: Vec<Renamed>,
    facts: impl Fn(u32) -> (String, u64),
) -> Vec<(JobItem, Task)> {
    renamed
        .into_iter()
        .map(|renamed| {
            let (name, bytes) = facts(renamed.entry);
            let to = To::Name(renamed.old_name);
            let item = JobItem::new(renamed.entry, NONE, name, renamed.path.clone(), to.clone());
            let task = Task {
                path: renamed.path,
                bytes,
                recycled: None,
                to,
            };
            (item, task)
        })
        .collect()
}

/// The jobs' items and tasks of an Undo of a move: each item back into the folder it left, with the item «Replace»
/// recycled in its place.
fn moves_back(moved: Vec<MovedItem>, facts: impl Fn(u32) -> (String, u64)) -> Vec<(JobItem, Task)> {
    moved
        .into_iter()
        .map(|moved| {
            let (name, bytes) = facts(moved.entry);
            // A place taken meanwhile leaves the item where it is: Undo says why (§ 6.5).
            let to = To::Folder {
                folder: moved.folder,
                choice: Conflict::Skip,
            };
            let mut item = JobItem::new(
                moved.entry,
                moved.parent,
                name,
                moved.path.clone(),
                to.clone(),
            );
            item.partner = moved.partner;
            let task = Task {
                path: moved.path,
                bytes,
                recycled: moved.replaced,
                to,
            };
            (item, task)
        })
        .collect()
}

/// Forgets what of `drive` points strictly below `folder` of `tree`, just before F5 swaps that folder's content
/// (§ 6.17): the Undo steps with an item or a place inside it, and the failures «Try again» would retry if one is
/// inside. Their entries are about to leave the tree, so taking them back would act on files the view no longer shows
/// (rule 3). How many Undo steps went; the shown notice's own goes with the notice F5 shows next.
pub fn forget_below(drive: &str, tree: &Tree, folder: u32) -> usize {
    let inside = |entry: u32| entry != folder && covered(tree, entry, &[folder]);
    STATE.with_borrow_mut(|state| {
        let before = state.undo.len();
        state
            .undo
            .retain(|step| step.drive != drive || !step.items.points_into(&inside));
        if state.failures.as_ref().is_some_and(|failures| {
            failures.drive == drive && failures.items.iter().any(|failure| inside(failure.entry))
        }) {
            state.failures = None;
        }
        before - state.undo.len()
    })
}
