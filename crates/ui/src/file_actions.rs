//! Deleting from Explore (`docs/screens.md` § 6.4, § 6.5 Undo and «Partly done», § 6.13, § 6.14; rule 3): Move to the
//! Recycle Bin (Del, the bar's Bin, the menu) and Delete permanently (Shift+Del) through the command list, each asking
//! first in `ui/screens/delete-dialog.slint` over what `crate::delete_plan` sorts out, system items asking twice
//! (`delete-system-dialog.slint`); then a job of `crate::file_queue` on a worker, shown in the status bar's
//! ActionProgress, its rows `pending`, the tree and every folder's totals edited item by item as the outcomes arrive
//! (`Tree::remove`, then `explore::refresh_on`; the filters count the edited tree once, when the job ends). Its notice
//! says what was freed, with Undo for the Recycle Bin (the notice's own action, or Ctrl+Z on the drive shown, up to 10
//! actions), or what failed with its details (`action-details-dialog.slint`), «Try again» and «Show in File
//! Explorer»; what failed stays selected. While a job works on a drive, that drive is not scanned again and its deletes
//! wait (§ 6.13); the window asks before closing (`close-dialog.slint`), and the app waits for the item in hand before
//! it exits ([`finish`]).
//!
//! Rule 3: nothing is deleted before the user confirms; a permanent delete's default is «Cancel»; items the filters hide
//! and system items are left out until ticked, and nothing is asked while the filters count what they hide. Rule 4:
//! every action runs with the user's own rights. The actions reach the file system through the [`FileOps`]
//! [`use_file_ops`] gave: the system's only from the app's own run, [`NoFileOps`] everywhere else.
//!
//! Rename and Move to… (`crate::rename_move`, § 6.5) ask in their own field and dialogs, then run here as jobs of the
//! same queue ([`rename`], [`move_into`]): the tree edited item by item (`Tree::rename`, `Tree::move_to`, or `Tree::remove`
//! for an item that left the scan), their notices with Undo on the same stack (Ctrl+Z puts the old name back, or each
//! item back into the folder it left), their failures in the same details.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock, TryLockError, Weak as TreeWeak};

use diskdome_core::paths::{find, same_name};
use diskdome_core::protected::{SystemPlaces, is_locked};
use diskdome_core::{Entry, NONE, SharedTree, Tree, flag};
use diskdome_platform::file_ops::{Conflict, FileError, Recycled};
use slint::{CloseRequestResponse, ComponentHandle, Model, Timer, TimerMode, VecModel, Weak};

use crate::commands::{self, Command};
use crate::context_menu;
use crate::delete_plan::{Include, Plan, special};
use crate::explore_selection::{covered, top_level};
use crate::explore_tree::{in_tree, read};
use crate::file_queue::{self, Act, FileOps, NoFileOps, Outcome, Running, Task, To};
use crate::generated::{
    ActionFailure, ActionKind, ActionProblem, CheckboxState, DeleteApi, DeleteBlock, DeleteKind,
    DeleteRow, DeleteSpecial, ListedItems, MainWindow, NoticeData, NoticeRowAction, NoticeWhat,
    Operation, OperationKind, OperationState, OperationsApi,
};
use crate::notices::{self, NoticeAction};
use crate::table_cells::{size_text, whole_count_text};
use crate::{explore, filters, model, navigation, scan, to_int};

/// Undo keeps this many actions of the session (§ 6.5).
const UNDO_STEPS: usize = 10;
/// A dialog lists this many items, then «and 12 more» (§ 6.4 point 1, § 6.5 Move to…).
pub(crate) const LISTED: usize = 5;

/// One item sent to the Recycle Bin, for Undo: its entry in the tree it was taken out of, the folder it was in, what
/// the bin recorded of it, and whether its clusters went to another name of the same file (a hard link, § 6.4
/// point 5): it comes back without them.
#[derive(Debug, Clone)]
pub struct Removed {
    pub entry: u32,
    pub parent: u32,
    pub recycled: Recycled,
    pub clusters_handed: bool,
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
    fn of(act: Act) -> Self {
        match act {
            Act::Recycle | Act::Delete | Act::Restore => Self::Recycled(Vec::new()),
            Act::Rename | Act::RenameBack => Self::Renamed(Vec::new()),
            Act::Move | Act::MoveBack => Self::Moved(Vec::new()),
        }
    }

    fn is_empty(&self) -> bool {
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

/// The confirmation open now, and its boxes.
struct Asking {
    drive: String,
    root: PathBuf,
    tree: SharedTree,
    places: SystemPlaces,
    plan: Plan,
    include: Include,
}

/// An action confirmed once, waiting for the system items' second answer (§ 6.4 point 3).
struct Confirmed {
    act: Act,
    drive: String,
    root: PathBuf,
    tree: SharedTree,
    entries: Vec<u32>,
}

/// The items too large for the Recycle Bin, asked again as a permanent delete once the first confirmation has closed
/// (§ 6.4 point 1).
struct TooLarge {
    drive: String,
    root: PathBuf,
    tree: SharedTree,
    entries: Vec<u32>,
}

/// One item of a job: its entry, the folder it is (or was) in (for a move back, the folder it goes back into), its
/// name, its path and where it goes.
struct JobItem {
    entry: u32,
    parent: u32,
    name: String,
    path: PathBuf,
    to: To,
    /// For a restore: it comes back without its clusters, another name of the file holds them.
    clusters_handed: bool,
    /// For a move back: the entry «Replace» took out of the tree in its place, put back beside it; `NONE` for none.
    partner: u32,
}

impl JobItem {
    /// `entry`, in folder `parent`, named `name`, at `path`, going `to`.
    fn new(entry: u32, parent: u32, name: String, path: PathBuf, to: To) -> Self {
        Self {
            entry,
            parent,
            name,
            path,
            to,
            clusters_handed: false,
            partner: NONE,
        }
    }
}

/// An item a job could not do, why, and where it was going («Try again» sends it there again).
struct Failure {
    entry: u32,
    name: String,
    path: PathBuf,
    to: To,
    error: FileError,
}

/// A job running on its worker, and what it has done so far.
struct Job {
    /// Its row in the status bar's ActionProgress.
    id: i32,
    act: Act,
    drive: String,
    root: PathBuf,
    tree: TreeWeak<RwLock<Tree>>,
    items: Vec<JobItem>,
    running: Running,
    /// Outcomes read while the tree was locked by a reader: edited at the next poll.
    waiting: Vec<(usize, Outcome)>,
    done: usize,
    /// The space on disk freed, bytes.
    freed: u64,
    /// A move's destination: its path as the notice says it, and its folder in the tree (`NONE` outside the scan).
    place: String,
    dest: u32,
    undo: UndoItems,
    /// The entries a restore or a move back put back.
    back: Vec<u32>,
    failed: Vec<Failure>,
}

/// What the last delete could not do: its details, «Try again» and «Show in File Explorer».
struct Failures {
    act: Act,
    drive: String,
    root: PathBuf,
    tree: TreeWeak<RwLock<Tree>>,
    /// A move's destination folder in the tree, for «Try again».
    dest: u32,
    items: Vec<Failure>,
}

#[derive(Default)]
struct State {
    window: Option<Weak<MainWindow>>,
    asking: Option<Asking>,
    confirmed: Option<Confirmed>,
    too_large: Option<TooLarge>,
    jobs: Vec<Job>,
    /// The last job's id in the status bar's operations, counted down from 0: the scans' count up from 1
    /// (`crate::scan`), so one «Stop» reaches its own.
    last_id: i32,
    /// The last Undo step's id, counted up from 0: a notice's step 0 is none.
    last_step: i32,
    failures: Option<Failures>,
    undo: Vec<UndoStep>,
}

thread_local! {
    static OPS: RefCell<Arc<dyn FileOps>> = RefCell::new(no_ops());
    static STATE: RefCell<State> = RefCell::default();
    static TIMER: Timer = Timer::default();
}

/// Makes `ops` the file actions every later job reaches, on this thread.
pub fn use_file_ops(ops: Arc<dyn FileOps>) {
    OPS.set(ops);
}

pub(crate) fn ops() -> Arc<dyn FileOps> {
    OPS.with_borrow(Arc::clone)
}

/// What every path but the app's own run reaches: nothing is touched.
fn no_ops() -> Arc<dyn FileOps> {
    Arc::new(NoFileOps)
}

/// Opens the Recycle Bin's confirmation for `entries` of `drive`'s scan (§ 6.4 point 1); nothing is touched before the
/// answer.
pub fn recycle(window: &MainWindow, drive: &str, entries: Vec<u32>) {
    ask(window, drive, entries, DeleteKind::Recycle);
}

/// Opens the permanent delete's confirmation for `entries` of `drive`'s scan (§ 6.4 point 2), «Cancel» its default.
pub fn delete_permanently(window: &MainWindow, drive: &str, entries: Vec<u32>) {
    ask(window, drive, entries, DeleteKind::Permanent);
}

/// Keeps `step` for Undo, the newest last; the oldest goes past [`UNDO_STEPS`].
fn push_undo(step: UndoStep) {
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
fn undo_shown(window: &MainWindow) {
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
        UndoItems::Recycled(removed) => {
            let pairs = removed
                .into_iter()
                .map(|removed| {
                    let (name, bytes) = facts(removed.entry);
                    let path = removed.recycled.original.clone();
                    let mut item =
                        JobItem::new(removed.entry, removed.parent, name, path.clone(), To::Here);
                    item.clusters_handed = removed.clusters_handed;
                    let task = Task {
                        path,
                        bytes,
                        recycled: Some(removed.recycled),
                        to: To::Here,
                    };
                    (item, task)
                })
                .collect();
            (Act::Restore, pairs)
        }
        UndoItems::Renamed(renamed) => {
            let pairs = renamed
                .into_iter()
                .map(|renamed| {
                    let (name, bytes) = facts(renamed.entry);
                    let to = To::Name(renamed.old_name);
                    let item =
                        JobItem::new(renamed.entry, NONE, name, renamed.path.clone(), to.clone());
                    let task = Task {
                        path: renamed.path,
                        bytes,
                        recycled: None,
                        to,
                    };
                    (item, task)
                })
                .collect();
            (Act::RenameBack, pairs)
        }
        UndoItems::Moved(moved) => {
            let pairs = moved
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
                .collect();
            (Act::MoveBack, pairs)
        }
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

/// Whether a file action runs now: closing the window asks first (§ 6.13).
pub fn running() -> bool {
    STATE.with_borrow(|state| !state.jobs.is_empty())
}

/// Whether a file action works on `drive` now: its scan and its deletes wait (§ 6.13).
pub fn running_on(drive: &str) -> bool {
    STATE.with_borrow(|state| state.jobs.iter().any(|job| job.drive == drive))
}

/// The app exits: every job ends at its next item, and the app waits for the item in hand, never leaving one half
/// done. `main_window::run` calls it after the event loop.
pub fn finish() {
    TIMER.with(Timer::stop);
    let jobs = STATE.with_borrow_mut(|state| std::mem::take(&mut state.jobs));
    for job in &jobs {
        job.running.stop();
    }
    for job in jobs {
        job.running.join();
    }
}

/// The window's close button, the window menu's Close and Alt+F4: while a file action runs, the question; else the
/// window closes.
pub fn close_requested(window: &MainWindow) {
    if running() {
        window.global::<DeleteApi>().set_close_shown(true);
    } else {
        close(window);
    }
}

fn close(window: &MainWindow) {
    if let Err(error) = window.hide() {
        eprintln!("window: could not close: {error}");
    }
}

/// Wires the delete commands (after `commands::install`, which clears the handlers), the dialogs' answers, the
/// notices' actions and the question before closing; the jobs' rows join the scans' in the status bar's operations
/// (after `scan::install`, which sets them and hands each «Stop» to `stop`). The actions reach [`NoFileOps`] until
/// `use_file_ops` gives another.
pub fn install(window: &MainWindow) {
    use_file_ops(no_ops());
    STATE.set(State {
        window: Some(window.as_weak()),
        ..State::default()
    });
    TIMER.with(Timer::stop);

    commands::on(
        Command::Recycle,
        Box::new(|window: &MainWindow| {
            if let Some((drive, entries)) = selected(window) {
                recycle(window, &drive, entries);
            }
        }),
    );
    commands::on(
        Command::DeletePermanently,
        Box::new(|window: &MainWindow| {
            if let Some((drive, entries)) = selected(window) {
                delete_permanently(window, &drive, entries);
            }
        }),
    );
    commands::on(Command::Undo, Box::new(undo_shown));

    let api = window.global::<DeleteApi>();
    let weak = window.as_weak();
    api.on_include_toggled(move || {
        if let Some(window) = weak.upgrade() {
            ticked(&window);
        }
    });
    let weak = window.as_weak();
    api.on_answered(move |confirm| {
        if let Some(window) = weak.upgrade() {
            answered(&window, confirm);
        }
    });
    let weak = window.as_weak();
    api.on_too_large_requested(move || {
        if let Some(window) = weak.upgrade() {
            too_large_requested(&window);
        }
    });
    let weak = window.as_weak();
    api.on_closed(move || {
        if let Some(window) = weak.upgrade() {
            closed(&window);
        }
    });
    let weak = window.as_weak();
    api.on_system_answered(move |confirm| {
        if let Some(window) = weak.upgrade() {
            system_answered(&window, confirm);
        }
    });
    let weak = window.as_weak();
    api.on_retry_requested(move || {
        if let Some(window) = weak.upgrade() {
            retry(&window);
        }
    });
    api.on_show_failed_requested(show_failed);
    let weak = window.as_weak();
    api.on_close_answered(move |answer| {
        if answer && let Some(window) = weak.upgrade() {
            stop_all();
            close(&window);
        }
    });
    notices::on_action(window, notice_action);
    let weak = window.as_weak();
    window.window().on_close_requested(move || {
        if !running() {
            return CloseRequestResponse::HideWindow;
        }
        if let Some(window) = weak.upgrade() {
            window.global::<DeleteApi>().set_close_shown(true);
        }
        CloseRequestResponse::KeepWindowShown
    });
}

/// The drive shown and its selected entries; none before a scan is shown.
fn selected(window: &MainWindow) -> Option<(String, Vec<u32>)> {
    let drive = navigation::shown_drive(window)?.name.to_string();
    let entries = explore::selection(&drive);
    Some((drive, entries))
}

/// Whether `tree` is the scan `drive`'s Explore shows: a job's entries name its slots, never those of a scan that
/// replaced it.
fn is_shown(drive: &str, tree: &TreeWeak<RwLock<Tree>>) -> bool {
    tree.upgrade().is_some_and(|tree| {
        explore::with_scan(drive, |shown, _| Arc::ptr_eq(shown, &tree)).unwrap_or(false)
    })
}

/// Opens the first confirmation of `kind` for `entries` of the scan `drive`'s Explore shows.
fn ask(window: &MainWindow, drive: &str, entries: Vec<u32>, kind: DeleteKind) {
    let Some(row) = navigation::drive_row(window, drive) else {
        return;
    };
    let Some(tree) = explore::with_scan(drive, |tree, _| tree.clone()) else {
        return;
    };
    ask_on(window, drive, scan::root_of(&row), tree, entries, kind);
}

/// Opens the first confirmation of `kind` for `entries` of `tree`, `drive`'s scan below `root`: nested ones counted
/// once, the root and the items a file action already works on left out, the folders it works inside listed as
/// waiting. Rule 3: never while the filters count what they hide, nor on a scan no longer shown.
fn ask_on(
    window: &MainWindow,
    drive: &str,
    root: PathBuf,
    tree: SharedTree,
    entries: Vec<u32>,
    kind: DeleteKind,
) {
    if filters::counting(drive) || !is_shown(drive, &Arc::downgrade(&tree)) {
        return;
    }
    let entries = explore::without_pending(drive, &entries);
    let places = diskdome_platform::places::system_places(&root.display().to_string());
    let plan = {
        let shown = read(&tree);
        let kept: Vec<u32> = entries
            .into_iter()
            .filter(|&entry| entry != shown.root && in_tree(&shown, entry))
            .collect();
        let items = top_level(&shown, &kept);
        let mut hidden = filters::hidden_selected(drive, &items);
        hidden.sort_unstable();
        let busy = explore::pending_below(drive, &items);
        let fits = recycle_bin_fits(kind, &root, &shown, &items);
        Plan::new(kind, &shown, &items, &places, &hidden, &busy, fits)
    };
    if plan.items.is_empty() {
        return;
    }
    STATE.with_borrow_mut(|state| {
        state.asking = Some(Asking {
            drive: drive.to_owned(),
            root,
            tree,
            places,
            plan,
            include: Include::default(),
        });
    });
    let api = window.global::<DeleteApi>();
    api.set_include_system(CheckboxState::Unchecked);
    api.set_include_hidden(CheckboxState::Unchecked);
    show_asking(window);
    api.set_shown(true);
}

/// Whether the Recycle Bin takes an entry of `tree` (§ 6.4 point 1): its limit read once for the drive of `items`, then
/// each entry's size compared with it. Every entry fits a permanent delete.
fn recycle_bin_fits<'a>(
    kind: DeleteKind,
    root: &Path,
    tree: &'a Tree,
    items: &[u32],
) -> impl Fn(u32) -> bool + use<'a> {
    let limit = match (kind, items.first()) {
        (DeleteKind::Recycle, Some(&first)) => {
            ops().recycle_bin_limit(&context_menu::full_path(root, tree, first))
        }
        (DeleteKind::Recycle | DeleteKind::Permanent, _) => Some(u64::MAX),
    };
    move |entry| {
        let bytes = tree.size.get(entry as usize).copied().unwrap_or(0);
        limit.is_some_and(|max| bytes <= max)
    }
}

/// What the first confirmation shows for its items and boxes now.
struct AskView {
    count: usize,
    rows: Vec<DeleteRow>,
    more: usize,
    total: u64,
    block: DeleteBlock,
    others: bool,
    asks_twice: bool,
    system: usize,
    hidden: usize,
    hidden_name: String,
    hidden_size: u64,
    busy: usize,
    too_large: Vec<u32>,
    special: Option<(DeleteSpecial, String)>,
}

/// The confirmation's content: the items the action takes, or with none those the boxes decide on, or with none of
/// those every item; and what it leaves out.
fn view_of(asking: &Asking) -> AskView {
    let tree = read(&asking.tree);
    let plan = &asking.plan;
    let chosen = plan.chosen(asking.include);
    let hidden = plan.hidden();
    let listed = if chosen.is_empty() {
        let waiting: Vec<u32> = plan
            .items
            .iter()
            .filter(|item| !item.too_large && !item.busy)
            .map(|item| item.entry)
            .collect();
        if waiting.is_empty() {
            plan.items.iter().map(|item| item.entry).collect()
        } else {
            waiting
        }
    } else {
        chosen.clone()
    };
    let size = |entry: u32| tree.size.get(entry as usize).copied().unwrap_or(0);
    AskView {
        count: listed.len(),
        rows: rows_of(&tree, &listed, &hidden),
        more: listed.len().saturating_sub(LISTED),
        total: listed.iter().map(|&entry| size(entry)).sum(),
        block: plan.block(asking.include),
        others: !chosen.is_empty() && chosen.len() < plan.items.len(),
        asks_twice: plan.asks_twice(asking.include),
        system: plan.system().len(),
        hidden: hidden.len(),
        hidden_name: hidden
            .first()
            .map(|&entry| tree.name(entry).to_owned())
            .unwrap_or_default(),
        hidden_size: hidden.first().map_or(0, |&entry| size(entry)),
        busy: plan.busy().len(),
        too_large: plan.too_large(),
        special: special(&tree, &listed).map(|(kind, entry)| (kind, tree.name(entry).to_owned())),
    }
}

/// The first [`LISTED`] of `entries` as a dialog lists them, those in `hidden` with their badge (Move to… lists its
/// items with it too).
pub(crate) fn rows_of(tree: &Tree, entries: &[u32], hidden: &[u32]) -> Vec<DeleteRow> {
    let mut hidden = hidden.to_vec();
    hidden.sort_unstable();
    entries
        .iter()
        .take(LISTED)
        .map(|&entry| DeleteRow {
            name: tree.name(entry).into(),
            size_text: size_text(tree.size.get(entry as usize).copied().unwrap_or(0) as f64).into(),
            folder: tree.is_dir(entry),
            hidden: hidden.binary_search(&entry).is_ok(),
        })
        .collect()
}

/// What a dialog lists of `count` items: `rows` (the first [`LISTED`]), how many more, and their size together.
pub(crate) fn listed_items(
    count: usize,
    rows: Vec<DeleteRow>,
    more: usize,
    total: u64,
) -> ListedItems {
    ListedItems {
        count: to_int(count),
        count_text: whole_count_text(count as u64).into(),
        rows: model(rows),
        more: to_int(more),
        more_text: whole_count_text(more as u64).into(),
        total_text: size_text(total as f64).into(),
    }
}

/// Shows the open confirmation as its items and boxes are now.
fn show_asking(window: &MainWindow) {
    let Some((view, kind, names)) = STATE.with_borrow(|state| {
        state.asking.as_ref().map(|asking| {
            let view = view_of(asking);
            let tree = read(&asking.tree);
            let names = filters::listed_in(
                window,
                view.too_large
                    .iter()
                    .map(|&entry| tree.name(entry).to_owned()),
            );
            (view, asking.plan.kind, names)
        })
    }) else {
        return;
    };
    let api = window.global::<DeleteApi>();
    api.set_kind(kind);
    api.set_items(listed_items(view.count, view.rows, view.more, view.total));
    api.set_block(view.block);
    api.set_others(view.others);
    api.set_asks_twice(view.asks_twice);
    api.set_system(to_int(view.system));
    api.set_hidden(to_int(view.hidden));
    api.set_hidden_name(view.hidden_name.into());
    api.set_hidden_size_text(size_text(view.hidden_size as f64).into());
    api.set_busy(to_int(view.busy));
    api.set_too_large(to_int(view.too_large.len()));
    api.set_too_large_names(names.into());
    let (special, name) = view.special.unwrap_or((DeleteSpecial::None, String::new()));
    api.set_special(special);
    api.set_special_name(name.into());
}

/// A box was ticked or unticked: the items are counted again.
fn ticked(window: &MainWindow) {
    let api = window.global::<DeleteApi>();
    let include = Include {
        system: api.get_include_system() == CheckboxState::Checked,
        hidden: api.get_include_hidden() == CheckboxState::Checked,
    };
    STATE.with_borrow_mut(|state| {
        if let Some(asking) = state.asking.as_mut() {
            asking.include = include;
        }
    });
    show_asking(window);
}

/// What a confirmation of `kind` starts.
fn act_of(kind: DeleteKind) -> Act {
    match kind {
        DeleteKind::Recycle => Act::Recycle,
        DeleteKind::Permanent => Act::Delete,
    }
}

/// The first confirmation's answer: the chosen items go, or the system items are asked about first.
fn answered(window: &MainWindow, confirm: bool) {
    let Some(asking) = STATE.with_borrow_mut(|state| state.asking.take()) else {
        return;
    };
    let chosen = asking.plan.chosen(asking.include);
    if !confirm || chosen.is_empty() {
        return;
    }
    let act = act_of(asking.plan.kind);
    if asking.plan.asks_twice(asking.include) {
        let mut sorted = chosen.clone();
        sorted.sort_unstable();
        let system: Vec<u32> = asking
            .plan
            .system()
            .into_iter()
            .filter(|entry| sorted.binary_search(entry).is_ok())
            .collect();
        show_system(window, &asking.tree, &asking.places, &system);
        STATE.with_borrow_mut(|state| {
            state.confirmed = Some(Confirmed {
                act,
                drive: asking.drive,
                root: asking.root,
                tree: asking.tree,
                entries: chosen,
            });
        });
        window.global::<DeleteApi>().set_system_shown(true);
        return;
    }
    start(
        window,
        act,
        asking.drive,
        asking.root,
        &asking.tree,
        here(chosen),
    );
}

/// The second dialog's list: the system items alone, and whether one is a page file at the drive's root (locked while
/// Windows runs, shrunk in its own settings, § 6.4 point 3).
fn show_system(window: &MainWindow, tree: &SharedTree, places: &SystemPlaces, system: &[u32]) {
    let tree = read(tree);
    let api = window.global::<DeleteApi>();
    api.set_system_count(to_int(system.len()));
    api.set_system_count_text(whole_count_text(system.len() as u64).into());
    api.set_system_rows(model(rows_of(&tree, system, &[])));
    let more = system.len().saturating_sub(LISTED);
    api.set_system_more(to_int(more));
    api.set_system_more_text(whole_count_text(more as u64).into());
    api.set_locked_files(system.iter().any(|&entry| is_locked(&tree, entry, places)));
}

/// The second dialog's answer: only «Delete system files» starts the action.
fn system_answered(window: &MainWindow, confirm: bool) {
    let Some(confirmed) = STATE.with_borrow_mut(|state| state.confirmed.take()) else {
        return;
    };
    if confirm {
        start(
            window,
            confirmed.act,
            confirmed.drive,
            confirmed.root,
            &confirmed.tree,
            here(confirmed.entries),
        );
    }
}

/// The InfoBar's «Delete these permanently…»: the dialog closes, and once it has closed ([`closed`]) opens again as the
/// permanent delete of the items too large for the Recycle Bin, read on the scan it asked about, «Cancel» its default.
fn too_large_requested(window: &MainWindow) {
    let Some(asking) = STATE.with_borrow_mut(|state| state.asking.take()) else {
        return;
    };
    let entries = asking.plan.too_large();
    STATE.with_borrow_mut(|state| {
        state.too_large = Some(TooLarge {
            drive: asking.drive,
            root: asking.root,
            tree: asking.tree,
            entries,
        });
    });
    window.global::<DeleteApi>().set_shown(false);
}

/// The first confirmation has closed. Opened again at once, before the dialog saw it close, it would keep the buttons
/// and the focus of the first one: the permanent delete «Delete these permanently…» asked for opens only now.
fn closed(window: &MainWindow) {
    let Some(too_large) = STATE.with_borrow_mut(|state| state.too_large.take()) else {
        return;
    };
    ask_on(
        window,
        &too_large.drive,
        too_large.root,
        too_large.tree,
        too_large.entries,
        DeleteKind::Permanent,
    );
}

/// `entries` staying where they are, as the Recycle Bin and a permanent delete take them.
fn here(entries: Vec<u32>) -> Vec<(u32, To)> {
    entries.into_iter().map(|entry| (entry, To::Here)).collect()
}

/// Starts `act` on `entries` of `tree`, those still in it, each going where its `To` says.
fn start(
    window: &MainWindow,
    act: Act,
    drive: String,
    root: PathBuf,
    tree: &SharedTree,
    entries: Vec<(u32, To)>,
) -> bool {
    let (items, tasks): (Vec<JobItem>, Vec<Task>) = {
        let shown = read(tree);
        entries
            .into_iter()
            .filter(|&(entry, _)| in_tree(&shown, entry))
            .map(|(entry, to)| {
                let path = context_menu::full_path(&root, &shown, entry);
                let item = JobItem::new(
                    entry,
                    shown.parent[entry as usize],
                    shown.name(entry).to_owned(),
                    path.clone(),
                    to.clone(),
                );
                let task = Task {
                    path,
                    bytes: shown.size[entry as usize],
                    recycled: None,
                    to,
                };
                (item, task)
            })
            .unzip()
    };
    launch(
        window,
        act,
        (drive, root, Arc::downgrade(tree)),
        items,
        tasks,
    )
}

/// Where a job acts: its drive, the drive's root, the scan it edits.
type Place = (String, PathBuf, TreeWeak<RwLock<Tree>>);

/// Renames `entry` of `tree` to `name` (§ 6.5 Rename): the name was checked already (`rename_move::name_problem`); the
/// job edits the tree once Windows has renamed it, and its notice offers Undo.
pub(crate) fn rename(
    window: &MainWindow,
    (drive, root, tree): (String, PathBuf, &SharedTree),
    entry: u32,
    name: String,
) {
    start(
        window,
        Act::Rename,
        drive,
        root,
        tree,
        vec![(entry, To::Name(name))],
    );
}

/// Moves `entries` of `tree` into `folder` (§ 6.5 Move to…), each conflict there settled by its choice; `dest` is the
/// folder's entry in the tree (`NONE` outside the scan: the items leave it).
pub(crate) fn move_into(
    window: &MainWindow,
    (drive, root, tree): (String, PathBuf, &SharedTree),
    folder: &Path,
    dest: u32,
    entries: Vec<(u32, Conflict)>,
) {
    let entries = entries
        .into_iter()
        .map(|(entry, choice)| {
            let to = To::Folder {
                folder: folder.to_path_buf(),
                choice,
            };
            (entry, to)
        })
        .collect();
    if start(window, Act::Move, drive, root, tree, entries) {
        // The job just launched is the last: the tree's edits put its items into `dest`.
        STATE.with_borrow_mut(|state| {
            if let Some(job) = state.jobs.last_mut() {
                job.dest = dest;
            }
        });
    }
}

/// Runs `tasks` on a worker, `items` pending in Explore, a row in the status bar (none for a rename, done at once), the
/// poll reading the outcomes.
fn launch(
    window: &MainWindow,
    act: Act,
    place: Place,
    items: Vec<JobItem>,
    tasks: Vec<Task>,
) -> bool {
    if items.is_empty() {
        return false;
    }
    let (drive, root, tree) = place;
    let entries: Vec<u32> = items.iter().map(|item| item.entry).collect();
    let total: u64 = tasks.iter().map(|task| task.bytes).sum();
    let count = items.len();
    let shown = is_shown(&drive, &tree);
    // A move's notice names its destination (a move back's, the first folder its items go back into).
    let place = match items.first().map(|item| &item.to) {
        Some(To::Folder { folder, .. }) => folder.display().to_string(),
        Some(To::Here | To::Name(_)) | None => String::new(),
    };
    let running = file_queue::start(ops(), act, tasks);
    let id = STATE.with_borrow_mut(|state| {
        state.last_id -= 1;
        let id = state.last_id;
        state.jobs.push(Job {
            id,
            act,
            drive: drive.clone(),
            root,
            tree,
            items,
            running,
            waiting: Vec::new(),
            done: 0,
            freed: 0,
            place,
            dest: NONE,
            undo: UndoItems::of(act),
            back: Vec::new(),
            failed: Vec::new(),
        });
        id
    });
    if act != Act::Restore && shown {
        explore::set_pending(window, &drive, &entries, true);
    }
    let kind = match act {
        Act::Recycle => Some(OperationKind::Recycle),
        Act::Delete => Some(OperationKind::Delete),
        Act::Restore => Some(OperationKind::Restore),
        Act::Move | Act::MoveBack => Some(OperationKind::Move),
        Act::Rename | Act::RenameBack => None,
    };
    if let Some(kind) = kind {
        with_rows(window, |rows| {
            rows.push(Operation {
                id,
                kind,
                state: OperationState::Running,
                count: to_int(count),
                subject: drive.as_str().into(),
                total: total as f32,
                seconds_left: -1,
                ..Operation::default()
            });
        });
    }
    // The drive's scan and deletes wait for the job (§ 6.13).
    commands::refresh(window);
    context_menu::refresh(window);
    TIMER.with(|timer| {
        if !timer.running() {
            timer.start(TimerMode::Repeated, scan::POLL, poll);
        }
    });
    true
}

/// Every `scan::POLL` while a job runs: each job's outcomes edit the tree and the screen, its row moves on, and a job
/// whose worker ended and whose outcomes are all edited says its result; the timer stops with the last job, or with
/// the window.
fn poll() {
    let Some(window) = STATE.with_borrow(|state| state.window.as_ref().and_then(Weak::upgrade))
    else {
        TIMER.with(Timer::stop);
        return;
    };
    let jobs = STATE.with_borrow_mut(|state| std::mem::take(&mut state.jobs));
    let mut kept = Vec::new();
    for mut job in jobs {
        // Read before the outcomes: a worker that ended after this read has sent them all by the next poll.
        let finished = job.running.finished();
        let mut outcomes = std::mem::take(&mut job.waiting);
        outcomes.extend(job.running.outcomes());
        if !outcomes.is_empty() {
            job.waiting = take(&window, &mut job, outcomes);
        }
        if finished && job.waiting.is_empty() {
            end(&window, job);
        } else {
            show_progress(&window, &job);
            kept.push(job);
        }
    }
    let idle = STATE.with_borrow_mut(|state| {
        kept.append(&mut state.jobs);
        state.jobs = kept;
        state.jobs.is_empty()
    });
    if idle {
        TIMER.with(Timer::stop);
    }
}

/// `outcomes` of `job`: each item done leaves the tree and lowers every folder above it, or comes back into it; the
/// rows settle and Explore shows the edited tree, the filters' count waiting for the job's end. While a reader holds
/// the tree (a filter count, a view's numbers), nothing waits for it: the outcomes are given back for the next poll.
/// Nothing is edited once the drive's scan was dropped.
fn take(
    window: &MainWindow,
    job: &mut Job,
    outcomes: Vec<(usize, Outcome)>,
) -> Vec<(usize, Outcome)> {
    let tree = job.tree.upgrade();
    let mut edited = match tree.as_ref().map(|tree| tree.try_write()) {
        None => None,
        Some(Ok(guard)) => Some(guard),
        Some(Err(TryLockError::Poisoned(poisoned))) => Some(poisoned.into_inner()),
        Some(Err(TryLockError::WouldBlock)) => return outcomes,
    };
    let mut settled = Vec::new();
    for (at, outcome) in outcomes {
        let Some(item) = job.items.get(at) else {
            continue;
        };
        settled.push(item.entry);
        match outcome {
            Outcome::Recycled(recycled) => {
                let (freed, clusters_handed) = edited
                    .as_mut()
                    .map_or((0, false), |t| removed_from(t, item.entry));
                job.freed += freed;
                job.done += 1;
                if let UndoItems::Recycled(undo) = &mut job.undo {
                    undo.push(Removed {
                        entry: item.entry,
                        parent: item.parent,
                        recycled,
                        clusters_handed,
                    });
                }
            }
            Outcome::Renamed(path) => {
                job.done += 1;
                if let Some(t) = edited.as_mut() {
                    t.rename(item.entry, &file_name(&path));
                }
                if let (Act::Rename, UndoItems::Renamed(undo)) = (job.act, &mut job.undo) {
                    undo.push(Renamed {
                        entry: item.entry,
                        path,
                        old_name: item.name.clone(),
                    });
                }
            }
            Outcome::Moved {
                path,
                replaced,
                merged,
                kept_both,
                not_restored,
            } => {
                job.done += 1;
                match job.act {
                    Act::MoveBack => {
                        let restored = not_restored.is_none();
                        let back = edited
                            .as_mut()
                            .map_or(NONE, |t| moved_back(t, item, &path, &job.root, restored));
                        if back != NONE {
                            job.back.push(back);
                        }
                        // The item «Replace» had recycled stays in the bin: said in the notice and its details.
                        if let Some((recycled, cause)) = not_restored {
                            job.failed.push(Failure {
                                entry: NONE,
                                name: file_name(&recycled.original),
                                path: recycled.original.clone(),
                                to: To::Here,
                                error: FileError::AfterReplace {
                                    cause: Box::new(cause),
                                    replaced: recycled,
                                },
                            });
                        }
                    }
                    Act::Move => {
                        let moved = Arrived {
                            path: &path,
                            merged,
                            kept_both: &kept_both,
                            replaced: replaced.is_some(),
                        };
                        let partner = edited
                            .as_mut()
                            .map_or(NONE, |t| moved_into(t, item, job.dest, &moved));
                        // A merged folder is mixed with the one it went into: nothing to take back (§ 6.5).
                        if !merged && let UndoItems::Moved(undo) = &mut job.undo {
                            undo.push(MovedItem {
                                entry: item.entry,
                                parent: item.parent,
                                folder: item
                                    .path
                                    .parent()
                                    .map(Path::to_path_buf)
                                    .unwrap_or_default(),
                                path,
                                replaced,
                                partner,
                            });
                        }
                    }
                    Act::Recycle | Act::Delete | Act::Restore | Act::Rename | Act::RenameBack => {}
                }
            }
            Outcome::Deleted => {
                job.freed += edited.as_mut().map_or(0, |t| t.remove(item.entry).alloc);
                job.done += 1;
            }
            Outcome::Restored => {
                job.done += 1;
                if let Some(t) = edited.as_mut() {
                    let parent = parent_now(t, item, &job.root);
                    let back = put_back(t, item.entry, parent, item.clusters_handed);
                    if back != NONE {
                        job.back.push(back);
                    }
                }
            }
            Outcome::Failed(error) => {
                // Windows deleted it for good instead of recycling it: it is gone, and said so.
                if error == FileError::NotRecycled {
                    job.freed += edited.as_mut().map_or(0, |t| t.remove(item.entry).alloc);
                }
                // The same for the existing item «Replace» sent to the bin: it leaves the tree, the moved item stays.
                if let (FileError::NotReplaced { cause }, Some(t)) = (&error, edited.as_mut())
                    && **cause == FileError::NotRecycled
                {
                    let gone = child_named(t, job.dest, &item.name);
                    if gone != NONE {
                        t.remove(gone);
                    }
                }
                eprintln!("file actions: {} not done: {error:?}", item.path.display());
                job.failed.push(Failure {
                    entry: item.entry,
                    name: item.name.clone(),
                    path: item.path.clone(),
                    to: item.to.clone(),
                    error,
                });
            }
        }
    }
    drop(edited);
    if tree.is_none() || !is_shown(&job.drive, &job.tree) {
        return Vec::new();
    }
    if job.act != Act::Restore {
        explore::set_pending(window, &job.drive, &settled, false);
    }
    explore::refresh_on(window, &job.drive);
    Vec::new()
}

/// Takes `entry` out of `tree`: the space on disk freed, bytes, and whether a file's clusters went to another of its
/// names instead (`Tree::remove`), so that Undo brings it back without them.
fn removed_from(tree: &mut Tree, entry: u32) -> (u64, bool) {
    let own = !tree.is_dir(entry)
        && tree.flags[entry as usize] & flag::EXTRA_LINK == 0
        && tree.alloc[entry as usize] != 0;
    let freed = tree.remove(entry).alloc;
    (freed, own && freed == 0)
}

/// The folder an item comes back into: the one it was taken out of, or, when that folder was taken out and put back
/// since (into a new slot), the folder now at the item's path; `NONE` when there is none.
fn parent_now(tree: &Tree, item: &JobItem, root: &Path) -> u32 {
    folder_now(tree, item.parent, item.path.parent(), root)
}

/// The last part of `path`, as the tree names an entry.
pub(crate) fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The child of folder `folder` named `name`, case ignored as Windows does; `NONE` when there is none.
fn child_named(tree: &Tree, folder: u32, name: &str) -> u32 {
    if !in_tree(tree, folder) {
        return NONE;
    }
    tree.children(folder)
        .iter()
        .copied()
        .find(|&child| in_tree(tree, child) && same_name(tree.name(child), name))
        .unwrap_or(NONE)
}

/// Where a moved item arrived, as its outcome says: its path, whether it merged into the folder of its name, the items
/// inside kept both on the way, and whether «Replace» recycled an item in its place.
struct Arrived<'a> {
    path: &'a Path,
    merged: bool,
    kept_both: &'a [(PathBuf, PathBuf)],
    replaced: bool,
}

/// Edits `tree` for `item` moved to `moved.path` in folder `dest` (`NONE`: outside the scan, the item leaves it): the
/// item «Replace» recycled there taken out first (its entry, for Undo), then the item moved in with the name it got (a
/// numbered one for «Keep both»). A folder merged into the folder of its name hands its children over as the disk named
/// them ([`merge_into_tree`]) and goes.
fn moved_into(tree: &mut Tree, item: &JobItem, dest: u32, moved: &Arrived<'_>) -> u32 {
    if !in_tree(tree, dest) {
        tree.remove(item.entry);
        return NONE;
    }
    let name = file_name(moved.path);
    if moved.merged {
        let existing = child_named(tree, dest, &name);
        if existing != NONE {
            merge_into_tree(tree, item.entry, existing, &item.path, moved.kept_both);
        }
        tree.remove(item.entry);
        return NONE;
    }
    let partner = if moved.replaced {
        child_named(tree, dest, &name)
    } else {
        NONE
    };
    if partner != NONE {
        tree.remove(partner);
    }
    tree.move_to(item.entry, dest);
    if tree.name(item.entry) != name {
        tree.rename(item.entry, &name);
    }
    partner
}

/// The tree's side of a merge: each child of folder `from` (at `from_path` on disk) goes into folder `into` with the
/// name the disk gave it: the numbered one `kept_both` says, else its own; two folders of one name merge again. An
/// entry the tree still shows at a name the disk gave a child (the tree is older than the disk) leaves the tree, the
/// child takes its place: no two entries of a folder share a name and no entry names what the disk does not have there
/// (rule 3).
fn merge_into_tree(
    tree: &mut Tree,
    from: u32,
    into: u32,
    from_path: &Path,
    kept_both: &[(PathBuf, PathBuf)],
) {
    for child in tree.children(from).to_vec() {
        if !in_tree(tree, child) {
            continue;
        }
        let old_path = from_path.join(tree.name(child));
        let numbered = kept_both
            .iter()
            .find(|(old, _)| same_name(&old.to_string_lossy(), &old_path.to_string_lossy()))
            .map(|(_, new)| file_name(new));
        let name = numbered
            .clone()
            .unwrap_or_else(|| tree.name(child).to_owned());
        let met = child_named(tree, into, &name);
        if met != NONE && numbered.is_none() && tree.is_dir(child) && tree.is_dir(met) {
            merge_into_tree(tree, child, met, &old_path, kept_both);
            continue;
        }
        // The disk is the truth: an entry the tree still shows at that name is gone from it (deleted or renamed outside
        // DiskDome since the scan), since the disk put this child there. Kept, it would name the moved item.
        if met != NONE {
            tree.remove(met);
        }
        tree.move_to(child, into);
        if numbered.is_some() {
            tree.rename(child, &name);
        }
    }
}

/// Edits `tree` for `item` moved back to `path`, in the folder it had left: moved there in the tree, or put back when
/// it had left the scan, with the name it has now; the item «Replace» had recycled in its place comes back too when the
/// queue `restored` it. The entry put back, `NONE` when it only moved.
fn moved_back(tree: &mut Tree, item: &JobItem, path: &Path, root: &Path, restored: bool) -> u32 {
    let folder = match &item.to {
        To::Folder { folder, .. } => Some(folder.as_path()),
        To::Here | To::Name(_) => None,
    };
    let parent = folder_now(tree, item.parent, folder, root);
    let name = file_name(path);
    let partner_parent = tree
        .parent
        .get(item.entry as usize)
        .copied()
        .unwrap_or(NONE);
    let back = if in_tree(tree, item.entry) {
        tree.move_to(item.entry, parent);
        if tree.name(item.entry) != name {
            tree.rename(item.entry, &name);
        }
        NONE
    } else {
        let back = put_back(tree, item.entry, parent, false);
        if back != NONE && tree.name(back) != name {
            tree.rename(back, &name);
        }
        back
    };
    // The item «Replace» had recycled comes back only when the queue restored it: else it stays in the bin, out of the
    // tree and its totals.
    if restored && item.partner != NONE && in_tree(tree, partner_parent) {
        put_back(tree, item.partner, partner_parent, false);
    }
    back
}

/// Folder `parent` when it is still in `tree`, else the folder now at path `folder`; `NONE` when there is none.
fn folder_now(tree: &Tree, parent: u32, folder: Option<&Path>, root: &Path) -> u32 {
    if in_tree(tree, parent) {
        return parent;
    }
    let Some(names) = folder
        .and_then(|folder| folder.strip_prefix(root).ok())
        .map(|below| {
            below
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<String>>()
        })
    else {
        return NONE;
    };
    find(tree, &names).unwrap_or(NONE)
}

/// Puts entry `entry`, taken out of `tree` with its content, back into folder `parent` with every folder's totals:
/// a copy in new slots, since what was removed is unlinked. A file whose clusters another name took comes back as an
/// extra name without them. Its new entry; `NONE` when the folder is gone too.
fn put_back(tree: &mut Tree, entry: u32, parent: u32, clusters_handed: bool) -> u32 {
    if parent == NONE {
        return NONE;
    }
    let k = entry as usize;
    let copy = tree.is_dir(entry).then(|| copy_of(tree, entry));
    let name = tree.name(entry).to_owned();
    let name_off = tree.names.push(name.as_bytes());
    let mut flags =
        tree.flags[k] & (flag::DIR | flag::EXTRA_LINK | flag::HARD_LINKS | flag::FRAGMENTED);
    let mut alloc = tree.alloc[k];
    if clusters_handed {
        flags |= flag::EXTRA_LINK;
        alloc = 0;
    }
    let restored = Entry {
        name_off,
        name_len: tree.name_len[k],
        parent,
        size: tree.size[k],
        alloc,
        mtime: tree.mtime[k],
        ctime: tree.ctime[k],
        flags,
        attrs: tree.attrs[k],
        security: tree.security[k],
    };
    let back = tree.insert(parent, restored);
    if back != NONE
        && let Some(copy) = copy
    {
        tree.replace_subtree(back, &copy, copy.root);
    }
    back
}

/// Folder `top` and everything below it as a finished tree of its own, `top` its root: what `Tree::replace_subtree`
/// takes. A removed folder keeps its own list of children (`Tree::remove`), so its content is read as it was.
fn copy_of(tree: &Tree, top: u32) -> Tree {
    let mut copy = Tree {
        cluster_size: tree.cluster_size,
        ..Tree::default()
    };
    // The root is the first entry pushed, its own parent.
    let mut stack = vec![(top, 0u32)];
    while let Some((node, parent)) = stack.pop() {
        let k = node as usize;
        let name = tree.name(node);
        let dir = tree.is_dir(node);
        let name_off = copy.names.push(name.as_bytes());
        let at = copy.push(Entry {
            name_off,
            name_len: u16::try_from(name.len()).unwrap_or(u16::MAX),
            parent,
            size: if dir { 0 } else { tree.size[k] },
            alloc: if dir { 0 } else { tree.alloc[k] },
            mtime: tree.mtime[k],
            ctime: tree.ctime[k],
            flags: (tree.flags[k] & !flag::LINKED) | flag::PRESENT,
            attrs: tree.attrs[k],
            security: tree.security[k],
        });
        if dir {
            stack.extend(tree.children(node).iter().map(|&child| (child, at)));
        }
    }
    copy.finish(0);
    copy
}

/// `job`'s row in the status bar: the bytes done so far.
fn show_progress(window: &MainWindow, job: &Job) {
    let done = job
        .running
        .progress
        .done
        .load(std::sync::atomic::Ordering::Relaxed);
    with_row(window, job.id, |row| row.done = done as f32);
}

/// Changes the status bar's operations, the scans' and the jobs' in one model (`scan::install` sets it).
fn with_rows(window: &MainWindow, change: impl FnOnce(&VecModel<Operation>)) {
    let operations = window.global::<OperationsApi>().get_operations();
    if let Some(rows) = operations.as_any().downcast_ref::<VecModel<Operation>>() {
        change(rows);
    }
}

/// Where the row of operation `id` is in `rows`.
fn row_at(rows: &VecModel<Operation>, id: i32) -> Option<usize> {
    rows.iter().position(|row| row.id == id)
}

/// Changes the status bar's row of operation `id`, if it has one.
fn with_row(window: &MainWindow, id: i32, change: impl FnOnce(&mut Operation)) {
    with_rows(window, |rows| {
        if let Some(at) = row_at(rows, id)
            && let Some(mut row) = rows.row_data(at)
        {
            change(&mut row);
            rows.set_row_data(at, row);
        }
    });
}

/// `job` ended: its row goes, what it sent to the Recycle Bin is kept for Undo, what failed stays selected and is kept
/// for its details, the filters count the edited tree, and its notice says the result. The selection changes only on
/// the scan the job edited.
fn end(window: &MainWindow, job: Job) {
    with_rows(window, |rows| {
        if let Some(at) = row_at(rows, job.id) {
            rows.remove(at);
        }
    });
    let shown = is_shown(&job.drive, &job.tree);
    if shown {
        if job.act != Act::Restore {
            let entries: Vec<u32> = job.items.iter().map(|item| item.entry).collect();
            explore::set_pending(window, &job.drive, &entries, false);
        }
        explore::refresh(window, &job.drive);
    }
    let step = (!job.undo.is_empty()).then(|| {
        STATE.with_borrow_mut(|state| {
            state.last_step += 1;
            state.last_step
        })
    });
    let mut notice = notice_of(&job);
    notice.step = step.unwrap_or(0);
    let Job {
        act,
        drive,
        root,
        tree,
        dest,
        undo,
        back,
        failed,
        ..
    } = job;
    if let Some(id) = step {
        push_undo(UndoStep {
            id,
            drive: drive.clone(),
            root: root.clone(),
            tree: tree.clone(),
            items: undo,
        });
    }
    // § 6.1 «After an action»: what failed stays selected (what Windows deleted for good is gone).
    let kept: Vec<u32> = failed
        .iter()
        .filter(|failure| failure.error != FileError::NotRecycled && failure.entry != NONE)
        .map(|failure| failure.entry)
        .collect();
    if shown && !back.is_empty() {
        explore::select(window, &drive, &back);
    } else if shown && !kept.is_empty() {
        explore::select(window, &drive, &kept);
    }
    let keeps_details = matches!(
        act,
        Act::Recycle | Act::Delete | Act::Rename | Act::RenameBack | Act::Move | Act::MoveBack
    );
    // § 6.5: a rename that failed after Enter says so in an InfoBar under its row, the old name back; the notice only
    // where no row shows it (the Map layout).
    let under_row = match failed.first() {
        Some(failure) if shown && act == Act::Rename => crate::rename_move::rename_failed(
            window,
            &drive,
            failure.entry,
            failure_row(failure, act),
        ),
        Some(_) | None => false,
    };
    if keeps_details && !failed.is_empty() {
        show_failures(window, act, &failed);
        STATE.with_borrow_mut(|state| {
            state.failures = Some(Failures {
                act,
                drive,
                root,
                tree,
                dest,
                items: failed,
            });
        });
    }
    commands::refresh(window);
    context_menu::refresh(window);
    if !under_row {
        notices::show(window, notice);
    }
}

/// Whether `failure` is only an Undo's item «Replace» had recycled, left in the Recycle Bin: the item itself went back.
fn left_in_bin(failure: &Failure) -> bool {
    matches!(failure.error, FileError::AfterReplace { .. })
}

/// The notice of `job`'s end (§ 6.4 point 6, § 6.5, § 6.14): a rename's names the new name (the old one when it
/// failed or was taken back), a move's its destination.
fn notice_of(job: &Job) -> NoticeData {
    let failed = job.failed.len();
    let what = match (job.act, failed == 0) {
        (Act::Recycle, true) => NoticeWhat::Recycled,
        (Act::Recycle, false) => NoticeWhat::RecycleFailed,
        (Act::Delete, true) => NoticeWhat::Deleted,
        (Act::Delete, false) => NoticeWhat::DeleteFailed,
        (Act::Restore, true) => NoticeWhat::Restored,
        (Act::Restore, false) => NoticeWhat::RestoreFailed,
        (Act::Rename, true) => NoticeWhat::Renamed,
        (Act::Rename, false) => NoticeWhat::RenameFailed,
        (Act::RenameBack, true) => NoticeWhat::RenameUndone,
        (Act::Move, true) => NoticeWhat::Moved,
        (Act::Move, false) => NoticeWhat::MoveFailed,
        (Act::MoveBack, true) => NoticeWhat::MoveUndone,
        (Act::MoveBack, false) if job.failed.iter().all(left_in_bin) => NoticeWhat::LeftInBin,
        (Act::RenameBack | Act::MoveBack, false) => NoticeWhat::UndoFailed,
    };
    let count = if failed == 0 { job.done } else { failed };
    let name = job
        .items
        .first()
        .map_or_else(String::new, |item| match (&item.to, failed) {
            (To::Name(name), 0) => name.clone(),
            (To::Name(_) | To::Here | To::Folder { .. }, _) => item.name.clone(),
        });
    NoticeData {
        what,
        drive: job.drive.as_str().into(),
        name: name.into(),
        place: job.place.as_str().into(),
        count: to_int(count),
        count_text: whole_count_text(count as u64).into(),
        second_count: to_int(job.done),
        second_count_text: whole_count_text(job.done as u64).into(),
        total_text: whole_count_text((job.done + failed) as u64).into(),
        size_text: size_text(job.freed as f64).into(),
        ..NoticeData::default()
    }
}

/// The details dialog's list: each item that failed and why (§ 6.14).
fn show_failures(window: &MainWindow, act: Act, failed: &[Failure]) {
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
fn failure_row(failure: &Failure, act: Act) -> ActionFailure {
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
fn retry(window: &MainWindow) {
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
fn show_failed() {
    let paths: Vec<PathBuf> = STATE.with_borrow(|state| {
        state.failures.as_ref().map_or_else(Vec::new, |failures| {
            failures
                .items
                .iter()
                .map(|failure| failure.path.clone())
                .collect()
        })
    });
    if !paths.is_empty() {
        context_menu::show_paths(&paths);
    }
}

/// The notices' actions: «Undo» on a Recycle Bin's result (that action only); «Show details», «Try again» and «Show in
/// File Explorer» on a failure's.
fn notice_action(window: &MainWindow, notice: NoticeData, action: NoticeAction) {
    match (notice.what, action) {
        (NoticeWhat::Recycled | NoticeWhat::Renamed | NoticeWhat::Moved, NoticeAction::Main) => {
            undo(window, notice.step);
        }
        (NoticeWhat::SavedFilterDeleted, NoticeAction::Main) => crate::saved_filters::undo(window),
        (NoticeWhat::SummaryDeleted, NoticeAction::Main) => crate::saved_summaries::undo(window),
        (
            NoticeWhat::RecycleFailed
            | NoticeWhat::DeleteFailed
            | NoticeWhat::RenameFailed
            | NoticeWhat::MoveFailed
            | NoticeWhat::UndoFailed
            | NoticeWhat::LeftInBin,
            NoticeAction::Main,
        ) => {
            window.global::<DeleteApi>().set_details_shown(true);
        }
        (
            NoticeWhat::RecycleFailed | NoticeWhat::DeleteFailed | NoticeWhat::MoveFailed,
            NoticeAction::Row(NoticeRowAction::Retry),
        ) => retry(window),
        (
            NoticeWhat::RecycleFailed | NoticeWhat::DeleteFailed | NoticeWhat::MoveFailed,
            NoticeAction::Row(NoticeRowAction::Show),
        ) => show_failed(),
        (
            NoticeWhat::None
            | NoticeWhat::ScanDone
            | NoticeWhat::RowsCopied
            | NoticeWhat::HiddenByFilters
            | NoticeWhat::HiddenBySearch
            | NoticeWhat::Recycled
            | NoticeWhat::Deleted
            | NoticeWhat::Restored
            | NoticeWhat::RestoreFailed
            | NoticeWhat::SavedFilterDeleted
            | NoticeWhat::SummaryDeleted
            | NoticeWhat::Renamed
            | NoticeWhat::RenameFailed
            | NoticeWhat::RenameUndone
            | NoticeWhat::Moved
            | NoticeWhat::MoveUndone
            | NoticeWhat::Rescanned
            | NoticeWhat::RescanFailed,
            NoticeAction::Main | NoticeAction::Row(_),
        ) => {}
        (NoticeWhat::UndoFailed | NoticeWhat::LeftInBin, NoticeAction::Row(_)) => {}
    }
}

/// «Stop» on the status bar's row `id` (`scan::install` hands each one here too): the job ends at its next item, the
/// rest staying where it is. Nothing for a scan's row.
pub fn stop(window: &MainWindow, id: i32) {
    let found = STATE.with_borrow(|state| {
        let job = state.jobs.iter().find(|job| job.id == id);
        if let Some(job) = job {
            job.running.stop();
        }
        job.is_some()
    });
    if found {
        with_row(window, id, |row| row.state = OperationState::Stopping);
    }
}

/// The window closes during a job: every job ends at its next item ([`finish`] waits for it).
fn stop_all() {
    STATE.with_borrow(|state| {
        for job in &state.jobs {
            job.running.stop();
        }
    });
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use diskdome_platform::file_ops::Conflict;

    use super::{JobItem, child_named, merge_into_tree, moved_back};
    use crate::explore_tree::in_tree;
    use crate::file_queue::To;
    use crate::test_tree::{add, empty};

    /// § 6.5 Undo: the item «Replace» had recycled comes back into the tree beside the item moved back only when the
    /// queue restored it; one left in the Recycle Bin stays out of the tree and its totals.
    #[test]
    fn an_undo_puts_back_the_replaced_item_only_once_restored() {
        for restored in [true, false] {
            let mut tree = empty();
            let root = add(&mut tree, "C:\\", 0, 0, true);
            let work = add(&mut tree, "work", root, 0, true);
            let archive = add(&mut tree, "archive", root, 0, true);
            let moved = add(&mut tree, "a.txt", archive, 3, false);
            let replaced = add(&mut tree, "a.txt", archive, 5, false);
            tree.finish(root);
            tree.remove(replaced);
            let work_path = Path::new("C:\\").join("work");
            let item = JobItem {
                partner: replaced,
                ..JobItem::new(
                    moved,
                    work,
                    "a.txt".to_owned(),
                    Path::new("C:\\").join("archive").join("a.txt"),
                    To::Folder {
                        folder: work_path.clone(),
                        choice: Conflict::Skip,
                    },
                )
            };
            moved_back(
                &mut tree,
                &item,
                &work_path.join("a.txt"),
                Path::new("C:\\"),
                restored,
            );
            assert_eq!(tree.parent[moved as usize], work, "restored: {restored}");
            // The restored item comes back as a new entry, so it is looked for by its place and name.
            let back_in_archive = (0..tree.parent.len() as u32).any(|entry| {
                entry != moved
                    && in_tree(&tree, entry)
                    && tree.parent[entry as usize] == archive
                    && tree.name(entry) == "a.txt"
            });
            assert_eq!(back_in_archive, restored, "restored: {restored}");
        }
    }

    /// § 6.5, rule 3: after a merge the moved files carry the names the disk gave them (a kept-both one its numbered
    /// name); where the tree still showed an entry at a name the disk gave a moved file (the tree older than the disk),
    /// the old entry leaves and the moved file stays: no folder holds two entries of one name, and none names what the
    /// disk does not have.
    #[test]
    fn a_merge_names_the_items_as_the_disk_does() {
        let mut tree = empty();
        let root = add(&mut tree, "C:\\", 0, 0, true);
        let from = add(&mut tree, "photos", root, 0, true);
        let a = add(&mut tree, "a.jpg", from, 3, false);
        let b = add(&mut tree, "b.jpg", from, 4, false);
        let c = add(&mut tree, "c.jpg", from, 6, false);
        let archive = add(&mut tree, "archive", root, 0, true);
        let into = add(&mut tree, "photos", archive, 0, true);
        let old_a = add(&mut tree, "a.jpg", into, 5, false);
        let old_c = add(&mut tree, "c.jpg", into, 7, false);
        tree.finish(root);
        let from_path = Path::new("C:\\").join("photos");
        let numbered = Path::new("C:\\")
            .join("archive")
            .join("photos")
            .join("a (2).jpg");
        merge_into_tree(
            &mut tree,
            from,
            into,
            &from_path,
            &[(from_path.join("a.jpg"), numbered)],
        );
        assert_eq!(tree.name(a), "a (2).jpg");
        assert_eq!(tree.parent[a as usize], into);
        assert_eq!(tree.parent[b as usize], into);
        assert_eq!(
            child_named(&tree, into, "a.jpg"),
            old_a,
            "the one there keeps its name"
        );
        assert_eq!(tree.parent[c as usize], into, "the moved file stays");
        assert!(!in_tree(&tree, old_c), "the old entry at its name leaves");
    }
}
