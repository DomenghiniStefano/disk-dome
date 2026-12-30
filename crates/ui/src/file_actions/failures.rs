//! What the last file action could not do (`docs/screens.md` § 6.14, § 6.5 «Partly done»): its details
//! (`ui/screens/action-details-dialog.slint`), «Try again» without asking again, and «Show in File Explorer».

use std::path::PathBuf;
use std::sync::{RwLock, Weak as TreeWeak};

use diskdome_core::Tree;
use diskdome_platform::file_ops::FileError;
use slint::ComponentHandle;

use super::{Failure, STATE, is_shown, start};
use crate::file_queue::Act;
use crate::generated::{ActionFailure, ActionKind, ActionProblem, DeleteApi, MainWindow};
use crate::{context_menu, explore, model, scan};

/// What the last delete could not do: its details, «Try again» and «Show in File Explorer».
pub(super) struct Failures {
    pub(super) act: Act,
    pub(super) drive: String,
    pub(super) root: PathBuf,
    pub(super) tree: TreeWeak<RwLock<Tree>>,
    /// A move's destination folder in the tree, for «Try again».
    pub(super) dest: u32,
    pub(super) items: Vec<Failure>,
}

/// Whether `failure` is only an Undo's item «Replace» had recycled, left in the Recycle Bin: the item itself went back.
pub(super) fn left_in_bin(failure: &Failure) -> bool {
    matches!(failure.error, FileError::AfterReplace { .. })
}

/// The details dialog's list: each item that failed and why (§ 6.14).
pub(super) fn show_failures(window: &MainWindow, act: Act, failed: &[Failure]) {
    let api = window.global::<DeleteApi>();
    api.set_details_kind(match act {
        Act::Delete => ActionKind::Permanent,
        Act::Rename | Act::RenameBack => ActionKind::Rename,
        Act::Move | Act::MoveBack => ActionKind::Move,
        Act::Recycle | Act::Restore => ActionKind::Recycle,
    });
    api.set_details_retry(can_retry(act));
    api.set_failures(model(
        failed
            .iter()
            .map(|failure| failure_row(failure, act))
            .collect(),
    ));
}

/// One failure of `act` as the details list it: its name, its reason, the program holding it. An Undo's item «Replace»
/// had recycled that stays in the bin is said as such: nothing else failed.
pub(super) fn failure_row(failure: &Failure, act: Act) -> ActionFailure {
    let (problem, by) = match (&failure.error, act) {
        (FileError::AfterReplace { .. }, Act::MoveBack) => {
            (ActionProblem::LeftInBin, String::new())
        }
        (error, _) => problem_of(error),
    };
    ActionFailure {
        name: failure.name.as_str().into(),
        problem,
        by: by.into(),
    }
}

/// The engine's code as the interface words it, and the program holding the item when Windows can tell.
fn problem_of(error: &FileError) -> (ActionProblem, String) {
    let problem = match error {
        FileError::InUse { by } => return (ActionProblem::InUse, by.clone().unwrap_or_default()),
        FileError::AccessDenied => ActionProblem::AccessDenied,
        FileError::TooLargeForBin => ActionProblem::TooLarge,
        FileError::PathTooLong => ActionProblem::PathTooLong,
        FileError::VolumeGone => ActionProblem::Gone,
        FileError::NotFound => ActionProblem::NotFound,
        FileError::Changed => ActionProblem::Changed,
        FileError::Unchecked => ActionProblem::Unchecked,
        FileError::Stopped => ActionProblem::Stopped,
        FileError::NotRecycled => ActionProblem::NotRecycled,
        FileError::NoSpace { .. } => ActionProblem::NoSpace,
        FileError::NameTaken => ActionProblem::NameTaken,
        FileError::NameInvalid(_) => ActionProblem::NameInvalid,
        FileError::AfterReplace { .. } => ActionProblem::AfterReplace,
        FileError::IntoItself => ActionProblem::IntoItself,
        FileError::CannotTell => ActionProblem::CannotTell,
        // «Replace» refused or failed on the item already there: said by its own cause where that has its own words.
        FileError::NotReplaced { cause } => match **cause {
            FileError::NotRecycled => ActionProblem::ReplacedDeleted,
            FileError::IntoItself => ActionProblem::IntoItself,
            FileError::CannotTell => ActionProblem::CannotTell,
            FileError::InUse { .. }
            | FileError::AccessDenied
            | FileError::NoSpace { .. }
            | FileError::TooLargeForBin
            | FileError::NameTaken
            | FileError::NameInvalid(_)
            | FileError::PathTooLong
            | FileError::VolumeGone
            | FileError::NotFound
            | FileError::Changed
            | FileError::Unchecked
            | FileError::Stopped
            | FileError::AfterReplace { .. }
            | FileError::NotReplaced { .. }
            | FileError::Other(_) => ActionProblem::NotReplaced,
        },
        FileError::Other(_) => ActionProblem::Other,
    };
    (problem, String::new())
}

/// Whether the details of `act` offer «Try again»: an Undo's task is rebuilt from its item and place alone, without
/// the item «Replace» had sent to the Recycle Bin, so trying it again would leave that one there unsaid (rule 3).
fn can_retry(act: Act) -> bool {
    match act {
        Act::Recycle | Act::Delete | Act::Restore | Act::Rename | Act::Move => true,
        Act::RenameBack | Act::MoveBack => false,
    }
}

/// «Try again» (the details, the notice): the same action on what failed and is still in the tree, without asking
/// again: the user confirmed it already. Nothing once the drive was scanned again: its entries name another scan.
pub(super) fn retry(window: &MainWindow) {
    // While a folder of its drive is read again (F5) the items wait: they may be inside it.
    let Some(failures) = STATE.with_borrow_mut(|state| {
        let rescanning = state
            .failures
            .as_ref()
            .is_some_and(|failures| scan::rescanning(&failures.drive));
        if rescanning {
            None
        } else {
            state.failures.take()
        }
    }) else {
        return;
    };
    if !can_retry(failures.act) {
        return;
    }
    if !is_shown(&failures.drive, &failures.tree) {
        return;
    }
    let Some(tree) = failures.tree.upgrade() else {
        return;
    };
    let entries: Vec<u32> = failures.items.iter().map(|failure| failure.entry).collect();
    let free = explore::without_pending(&failures.drive, &entries);
    // Each item goes where it was going (a move's destination and conflict choice, a rename's name).
    let entries = failures
        .items
        .into_iter()
        .filter(|failure| free.contains(&failure.entry))
        .map(|failure| (failure.entry, failure.to))
        .collect();
    let dest = failures.dest;
    if start(
        window,
        failures.act,
        failures.drive,
        failures.root,
        &tree,
        entries,
    ) && failures.act == Act::Move
    {
        STATE.with_borrow_mut(|state| {
            if let Some(job) = state.jobs.last_mut() {
                job.dest = dest;
            }
        });
    }
}

/// «Show in File Explorer» (the details, the notice): the items that failed, selected in their folders.
pub(super) fn show_failed() {
    let paths: Vec<PathBuf> = STATE.with_borrow(|state| {
        state.failures.as_ref().map_or_else(Vec::new, |failures| {
            failures
                .items
                .iter()
                .map(|failure| failure.path.clone())
                .collect()
        })
    });
    // A failure here stays in the log: the action's notice, with its «Try again», keeps its place (§ 6.14), and its
    // details already list each item with why it failed.
    if !paths.is_empty()
        && let Err(error) = context_menu::show_paths(&paths)
    {
        eprintln!(
            "file actions: File Explorer did not show what failed: {:?} {}",
            error.cause,
            error.message()
        );
    }
}
