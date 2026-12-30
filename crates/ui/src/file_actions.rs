//! Deleting from Explore (`docs/screens.md` § 6.4, § 6.5 Undo and «Partly done», § 6.13, § 6.14; rule 3): Move to the
//! Recycle Bin (Del, the bar's Bin, the menu) and Delete permanently (Shift+Del) through the command list, each asking
//! first in `ui/screens/delete-dialog.slint` over what `crate::delete_plan` sorts out, system items asking twice
//! (`delete-system-dialog.slint`; both in [`delete_dialogs`]); then a job of `crate::file_queue` on a worker, shown in
//! the status bar's ActionProgress, its rows `pending`, the tree and every folder's totals edited item by item as the
//! outcomes arrive (`Tree::remove`, then `explore::refresh_on`; the filters count the edited tree once, when the job
//! ends). Its notice says what was freed, with Undo for the Recycle Bin (the notice's own action, or Ctrl+Z on the
//! drive shown, up to 10 actions: [`undo`]), or what failed with its details (`action-details-dialog.slint`), «Try
//! again» and «Show in File Explorer» ([`failures`]); what failed stays selected. While a job works on a drive, that
//! drive is not scanned again and its deletes wait (§ 6.13); the window asks before closing (`close-dialog.slint`), and
//! the app waits for the item in hand before it exits ([`finish`]).
//!
//! Rule 3: nothing is deleted before the user confirms; a permanent delete's default is «Cancel»; items the filters hide
//! and system items are left out until ticked, and nothing is asked while the filters count what they hide. Rule 4:
//! every action runs with the user's own rights. The actions reach the file system through the [`FileOps`]
//! [`use_file_ops`] gave: the system's only from the app's own run, [`NoFileOps`] everywhere else.
//!
//! Rename and Move to… (`crate::rename_move`, § 6.5) ask in their own field and dialogs, then run here as jobs of the
//! same queue ([`rename`], [`move_into`]): the tree edited item by item (`Tree::rename`, `Tree::move_in`, or
//! `Tree::remove` for an item that left the scan), their notices with Undo on the same stack (Ctrl+Z puts the old name
//! back, or each item back into the folder it left), their failures in the same details.

mod delete_dialogs;
mod failures;
mod undo;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock, TryLockError, Weak as TreeWeak};

use diskdome_core::{Arrived, Clusters, NONE, Replaced, Returning, SharedTree, Tree};
use diskdome_platform::file_ops::{Conflict, FileError, Recycled};
use slint::{CloseRequestResponse, ComponentHandle, Timer, TimerMode, Weak};

pub(crate) use self::delete_dialogs::{LISTED, listed_items, rows_of};
pub use self::delete_dialogs::{delete_permanently, recycle};
use self::failures::Failures;
use self::undo::{MovedItem, Removed, Renamed, UndoItems, UndoStep};
pub use self::undo::{can_undo, forget_below};
pub(crate) use diskdome_core::file_name;

use crate::commands::{self, Command};
use crate::context_menu;
use crate::explore_tree::{in_tree, read};
use crate::file_queue::{self, Act, FileOps, NoFileOps, Outcome, Running, Task, To};
use crate::generated::{
    DeleteApi, MainWindow, NoticeData, NoticeRowAction, NoticeWhat, Operation, OperationKind,
    OperationState, ShellApi,
};
use crate::notices::{self, NoticeAction};
use crate::table_cells::{size_text, whole_count_text};
use crate::{explore, operations, scan, to_int};

/// One item of a job: its entry, the folder it is (or was) in (for a move back, the folder it goes back into), its
/// name, its path and where it goes.
struct JobItem {
    entry: u32,
    parent: u32,
    name: String,
    path: PathBuf,
    to: To,
    /// For a restore: whether it comes back without its clusters, another name of the file holding them.
    clusters: Clusters,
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
            clusters: Clusters::Own,
            partner: NONE,
        }
    }

    /// This item as a move back hands it to the tree: the folder it goes back into, by entry and by path.
    fn returning(&self) -> Returning<'_> {
        let folder = match &self.to {
            To::Folder { folder, .. } => Some(folder.as_path()),
            To::Here | To::Name(_) => None,
        };
        Returning {
            entry: self.entry,
            parent: self.parent,
            folder,
            partner: self.partner,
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

#[derive(Default)]
struct State {
    window: Option<Weak<MainWindow>>,
    asking: Option<delete_dialogs::Asking>,
    confirmed: Option<delete_dialogs::Confirmed>,
    too_large: Option<delete_dialogs::TooLarge>,
    jobs: Vec<Job>,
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
/// (`crate::operations`, installed first, which hands a job's «Stop» to [`stop`]). The actions reach [`NoFileOps`]
/// until `use_file_ops` gives another.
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
            if let Some((drive, entries)) = delete_dialogs::selected(window) {
                recycle(window, &drive, entries);
            }
        }),
    );
    commands::on(
        Command::DeletePermanently,
        Box::new(|window: &MainWindow| {
            if let Some((drive, entries)) = delete_dialogs::selected(window) {
                delete_permanently(window, &drive, entries);
            }
        }),
    );
    commands::on(Command::Undo, Box::new(undo::undo_shown));

    let api = window.global::<DeleteApi>();
    let weak = window.as_weak();
    api.on_include_toggled(move || {
        if let Some(window) = weak.upgrade() {
            delete_dialogs::ticked(&window);
        }
    });
    let weak = window.as_weak();
    api.on_answered(move |confirm| {
        if let Some(window) = weak.upgrade() {
            delete_dialogs::answered(&window, confirm);
        }
    });
    let weak = window.as_weak();
    api.on_too_large_requested(move || {
        if let Some(window) = weak.upgrade() {
            delete_dialogs::too_large_requested(&window);
        }
    });
    let weak = window.as_weak();
    api.on_closed(move || {
        if let Some(window) = weak.upgrade() {
            delete_dialogs::closed(&window);
        }
    });
    let weak = window.as_weak();
    api.on_system_answered(move |confirm| {
        if let Some(window) = weak.upgrade() {
            delete_dialogs::system_answered(&window, confirm);
        }
    });
    let weak = window.as_weak();
    api.on_retry_requested(move || {
        if let Some(window) = weak.upgrade() {
            failures::retry(&window);
        }
    });
    api.on_show_failed_requested(failures::show_failed);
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

/// Whether `tree` is the scan `drive`'s Explore shows: a job's entries name its slots, never those of a scan that
/// replaced it.
fn is_shown(drive: &str, tree: &TreeWeak<RwLock<Tree>>) -> bool {
    tree.upgrade().is_some_and(|tree| {
        explore::with_scan(drive, |shown, _| Arc::ptr_eq(shown, &tree)).unwrap_or(false)
    })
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

/// A move stopped before anything moved (§ 6.5 Move to…, § 6.14): the destination could not be read for one of the
/// items, so whether an item of the same name is there is unknown. Every item of the move comes in `refused` with its
/// cause and is said as the move's failure, its details and «Try again» kept as a job's end keeps them; «Try again»
/// moves them keeping both names if one is there by then (rule 3).
pub(crate) fn refuse_move(
    window: &MainWindow,
    (drive, root, tree): (String, PathBuf, &SharedTree),
    folder: &Path,
    dest: u32,
    refused: Vec<(u32, FileError)>,
) {
    let failed: Vec<Failure> = {
        let shown = read(tree);
        refused
            .into_iter()
            .filter(|&(entry, _)| in_tree(&shown, entry))
            .map(|(entry, error)| Failure {
                entry,
                name: shown.name(entry).to_owned(),
                path: context_menu::full_path(&root, &shown, entry),
                to: To::Folder {
                    folder: folder.to_path_buf(),
                    choice: Conflict::KeepBoth,
                },
                error,
            })
            .collect()
    };
    if failed.is_empty() {
        return;
    }
    let count = failed.len();
    let notice = NoticeData {
        what: NoticeWhat::MoveFailed,
        drive: drive.as_str().into(),
        place: folder.display().to_string().into(),
        count: to_int(count),
        count_text: whole_count_text(count as u64).into(),
        total_text: whole_count_text(count as u64).into(),
        ..NoticeData::default()
    };
    failures::show_failures(window, Act::Move, &failed);
    STATE.with_borrow_mut(|state| {
        state.failures = Some(Failures {
            act: Act::Move,
            drive,
            root,
            tree: Arc::downgrade(tree),
            dest,
            items: failed,
        });
    });
    notices::show(window, notice);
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
    // A rename has no row, but its id still names its job.
    let id = operations::new_id();
    STATE.with_borrow_mut(|state| {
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
        operations::push(Operation {
            id,
            kind,
            state: OperationState::Running,
            count: to_int(count),
            subject: drive.as_str().into(),
            total: total as f32,
            seconds_left: -1,
            ..Operation::default()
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
            show_progress(&job);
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
                let (freed, clusters) = edited
                    .as_mut()
                    .map_or((0, Clusters::Own), |t| t.recycle(item.entry));
                job.freed += freed;
                job.done += 1;
                if let UndoItems::Recycled(undo) = &mut job.undo {
                    undo.push(Removed {
                        entry: item.entry,
                        parent: item.parent,
                        recycled,
                        clusters,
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
                        moved_back(job, at, &path, not_restored, edited.as_deref_mut());
                    }
                    Act::Move => {
                        let arrived = Arrived {
                            path: &path,
                            merged,
                            kept_both: &kept_both,
                            replaced: replaced.is_some(),
                        };
                        let partner = edited.as_mut().map_or(NONE, |t| {
                            t.move_in(item.entry, &item.path, job.dest, &arrived)
                        });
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
                    let parent = t.folder_now(item.parent, item.path.parent(), &job.root);
                    let back = t.restore(item.entry, parent, item.clusters);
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
                    let gone = t.child_named(job.dest, &item.name);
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

/// Item `at` of a move back arrived at `path`: the tree edited (the item «Replace» had recycled in its place back too
/// when the queue restored it), the entry put back kept for the selection; that item left in the Recycle Bin is said in
/// the notice and its details.
fn moved_back(
    job: &mut Job,
    at: usize,
    path: &Path,
    not_restored: Option<(Recycled, FileError)>,
    edited: Option<&mut Tree>,
) {
    let Some(item) = job.items.get(at) else {
        return;
    };
    let replaced = if not_restored.is_none() {
        Replaced::Restored
    } else {
        Replaced::LeftInBin
    };
    let back = edited.map_or(NONE, |t| {
        t.move_back(&item.returning(), path, &job.root, replaced)
    });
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

/// `job`'s row in the status bar: the bytes done so far.
fn show_progress(job: &Job) {
    let done = job
        .running
        .progress
        .done
        .load(std::sync::atomic::Ordering::Relaxed);
    operations::update(job.id, |row| row.done = done as f32);
}

/// `job` ended: its row goes, what it sent to the Recycle Bin is kept for Undo, what failed stays selected and is kept
/// for its details, the filters count the edited tree, and its notice says the result. The selection changes only on
/// the scan the job edited.
fn end(window: &MainWindow, job: Job) {
    operations::remove(job.id);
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
        undo::push_undo(UndoStep {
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
            failures::failure_row(failure, act),
        ),
        Some(_) | None => false,
    };
    if keeps_details && !failed.is_empty() {
        failures::show_failures(window, act, &failed);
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
        (Act::MoveBack, false) if job.failed.iter().all(failures::left_in_bin) => {
            NoticeWhat::LeftInBin
        }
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

/// The notices' actions: «Undo» on a Recycle Bin's result (that action only); «Show details», «Try again» and «Show in
/// File Explorer» on a failure's, a verb's failure's «Show details» too (`crate::context_menu`).
fn notice_action(window: &MainWindow, notice: NoticeData, action: NoticeAction) {
    match (notice.what, action) {
        (NoticeWhat::Recycled | NoticeWhat::Renamed | NoticeWhat::Moved, NoticeAction::Main) => {
            undo::undo(window, notice.step);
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
        ) => failures::retry(window),
        (
            NoticeWhat::RecycleFailed | NoticeWhat::DeleteFailed | NoticeWhat::MoveFailed,
            NoticeAction::Row(NoticeRowAction::Show),
        ) => failures::show_failed(),
        (NoticeWhat::ShellFailed, NoticeAction::Main) => {
            window.global::<ShellApi>().set_details_shown(true);
        }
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
        (NoticeWhat::ShellFailed, NoticeAction::Row(_)) => {}
        (NoticeWhat::UndoFailed | NoticeWhat::LeftInBin, NoticeAction::Row(_)) => {}
    }
}

/// «Stop» on the status bar's row `id` (`crate::operations` sends a job's here): the job ends at its next item, the
/// rest staying where it is.
pub fn stop(id: i32) {
    let found = STATE.with_borrow(|state| {
        let job = state.jobs.iter().find(|job| job.id == id);
        if let Some(job) = job {
            job.running.stop();
        }
        job.is_some()
    });
    if found {
        operations::update(id, |row| row.state = OperationState::Stopping);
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
