//! The main window's scans (`docs/screens.md` § 2.2, § 6.17): «Scan» on a drive walks its folders
//! (`diskdome_scan_fs::scan`, the mode without administrator rights: the interface never runs elevated, rule 4) on a
//! worker thread of its own, so the interface stays free and several drives can scan at once, never one drive twice.
//! One timer reads every running walk's counters (`ScanProgress`) every `POLL` and feeds the drive's tab (its ring and
//! percentage), the progress view (`ScanApi.view`) and the status bar's operations (`OperationsApi`), and takes the
//! walks that ended from a channel, each tree already prepared for Explore by its worker (the passes over every entry
//! stay off the interface's thread). Per drive it keeps the last tree and when it was read: a stopped walk keeps what
//! it read, an error keeps the previous tree. What a walk says (stopped, an error, unreadable folders) is a code that
//! Slint words (`ScanLook`); paths only go to the log.
//!
//! Every piece of state lives on the interface's thread in one `Rc`; the workers own only their walk, its counters
//! and the sending end of the channel. A borrow of that state never spans a call into Slint, which may ask `view`.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak as RcWeak};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use diskdome_core::{ScanProgress, Tree};
use diskdome_scan_fs::{FolderScan, ScanError};
use slint::{ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel, Weak};

use crate::explore::Prepared;
use crate::generated::{
    Drive, DriveScanState, DrivesApi, MainWindow, Operation, OperationKind, OperationState,
    OperationsApi, ScanApi, ScanNotice, ScanView,
};
use crate::table_cells::{percent_text, size_text, whole_count_text};
use crate::{drives, model, operations, scan_time, to_int};

/// How a drive's folders are walked: `diskdome_scan_fs::scan` in the app, a fake walk in the tests.
pub type Walk = Arc<dyn Fn(&Path, &ScanProgress) -> Result<FolderScan, ScanError> + Send + Sync>;

/// How often the running walks' counters are read: often enough for numbers that visibly grow, rarely enough to cost
/// nothing next to the walk.
pub const POLL: Duration = Duration::from_millis(150);

/// The percentage waits at 99 % until the walk ends: its whole, the drive's used space from Windows, only estimates
/// what the walk will count.
const CAP_PER_MILLE: u64 = 990;
const PER_MILLE: u64 = 1000;

/// A walk's end, sent by its worker: the running scan's id and what the walk read, or its error.
type Ended = (i32, Result<Walked, ScanError>);

/// What a walk read, made ready for Explore on its worker (`explore::prepare`): the interface's thread only installs it.
struct Walked {
    tree: Arc<Tree>,
    prepared: Prepared,
    stopped: bool,
    unreadable: u64,
}

impl Walked {
    fn of(scan: FolderScan) -> Self {
        let tree = Arc::new(scan.tree);
        Self {
            prepared: crate::explore::prepare(tree.clone()),
            tree,
            stopped: scan.stopped,
            unreadable: scan.unreadable,
        }
    }
}

/// A walk running on its worker thread.
struct Running {
    id: i32,
    drive: SharedString,
    /// The drive's used space from Windows, the percentage's whole; 0 when Windows did not say.
    total: u64,
    progress: Arc<ScanProgress>,
    /// Where the walk starts («E:\»), for the log.
    root: PathBuf,
    /// The tab as it was before this walk, put back if the walk fails.
    before: (DriveScanState, f32, SharedString),
}

impl Running {
    /// The bytes counted, held under the cap until the walk ends.
    fn shown_bytes(&self) -> u64 {
        self.progress
            .bytes()
            .min(self.total.saturating_mul(CAP_PER_MILLE) / PER_MILLE)
    }

    /// The share of the drive counted, 0 to 1, and as the interface writes it («42.0%»).
    fn share(&self) -> (f32, SharedString) {
        if self.total == 0 {
            return (0.0, SharedString::default());
        }
        let shown = self.shown_bytes();
        (
            (shown as f64 / self.total as f64) as f32,
            percent_text(shown, self.total).into(),
        )
    }
}

/// What a drive's last walks left.
struct Record {
    drive: SharedString,
    tree: Option<Arc<Tree>>,
    /// What the worker prepared of `tree` for Explore, until Explore first shows it.
    prepared: Option<Prepared>,
    /// When `tree` was read, Unix seconds.
    scanned_at: i64,
    notice: ScanNotice,
    /// Folders the last walk could not list; 0 once the user closed the bar.
    unreadable: u64,
}

struct Scans {
    walk: Walk,
    running: Vec<Running>,
    records: Vec<Record>,
    next_id: i32,
}

impl Scans {
    fn record(&self, drive: &str) -> Option<&Record> {
        self.records.iter().find(|record| record.drive == drive)
    }

    fn record_mut(&mut self, drive: &SharedString) -> &mut Record {
        if let Some(at) = self
            .records
            .iter()
            .position(|record| record.drive == *drive)
        {
            return &mut self.records[at];
        }
        self.records.push(Record {
            drive: drive.clone(),
            tree: None,
            prepared: None,
            scanned_at: 0,
            notice: ScanNotice::None,
            unreadable: 0,
        });
        let last = self.records.len() - 1;
        &mut self.records[last]
    }
}

struct Shared {
    window: Weak<MainWindow>,
    scans: RefCell<Scans>,
    /// The status bar's operations: one model whose rows change, so a focused «Stop» keeps its place
    /// (`operations.rs`).
    operations: Rc<VecModel<Operation>>,
    timer: Timer,
    sender: Sender<Ended>,
    ended: Receiver<Ended>,
}

/// The window's scans, for what the rest of the window asks of them.
pub struct Scanner(Rc<Shared>);

impl Scanner {
    /// `drive`'s tab closed: its scan, its notice and its Explore are dropped, and its row says it is not scanned, unless
    /// a walk of it runs (a closed tab's drive keeps scanning in the «+» menu's list and keeps what that walk reads).
    pub fn forget(&self, drive: &str) {
        let Some(window) = self.0.window.upgrade() else {
            return;
        };
        {
            let mut scans = self.0.scans.borrow_mut();
            if scans.running.iter().any(|running| running.drive == drive) {
                return;
            }
            scans.records.retain(|record| record.drive != drive);
        }
        crate::explore::forget(drive);
        update_drive(&window, drive, |row| Drive {
            state: DriveScanState::NotScanned,
            has_scan: false,
            progress: 0.0,
            progress_text: SharedString::default(),
            ..row
        });
        changed(&self.0);
    }
}

/// Wires the window's scans: «Scan» on a drive (`DrivesApi.scan-requested`), the progress view and the info bars
/// (`ScanApi`), the status bar's «Stop» (`OperationsApi.stop-requested`). `walk` walks a drive's folders.
pub fn install(window: &MainWindow, walk: Walk) -> Scanner {
    let (sender, ended) = channel();
    let operations = Rc::new(VecModel::default());
    window
        .global::<OperationsApi>()
        .set_operations(ModelRc::from(operations.clone()));
    let shared = Rc::new(Shared {
        window: window.as_weak(),
        scans: RefCell::new(Scans {
            walk,
            running: Vec::new(),
            records: Vec::new(),
            next_id: 1,
        }),
        operations,
        timer: Timer::default(),
        sender,
        ended,
    });

    let api = window.global::<ScanApi>();
    let on = shared.clone();
    window
        .global::<DrivesApi>()
        .on_scan_requested(move |drive| start(&on, &drive));
    let on = shared.clone();
    api.on_view(move |drive, _tick| view(&on.scans.borrow(), &drive.name));
    let on = shared.clone();
    api.on_stop_requested(move |drive| stop(&on, |running| running.drive == drive.name));
    let on = shared.clone();
    api.on_unreadable_closed(move |drive| {
        on.scans.borrow_mut().record_mut(&drive.name).unreadable = 0;
        changed(&on);
    });
    let on = shared.clone();
    api.on_drive_shown(move |drive| show_tree(&on, &drive.name));
    let on = shared.clone();
    window
        .global::<OperationsApi>()
        .on_stop_requested(move |id| stop(&on, |running| running.id == id));
    // Last: the bindings that asked `view` before it was wired ask again.
    api.set_tick(api.get_tick() + 1);
    Scanner(shared)
}

/// «Scan» on a drive: its walk starts on a worker thread, unless one already runs for it. A drive of the «+» menu
/// gets its tab; from Start, the drive's tab becomes the current one (§ 6.16).
fn start(shared: &Rc<Shared>, drive: &Drive) {
    let Some(window) = shared.window.upgrade() else {
        return;
    };
    let progress = Arc::new(ScanProgress::default());
    let (id, has_scan, walk) = {
        let mut scans = shared.scans.borrow_mut();
        if scans
            .running
            .iter()
            .any(|running| running.drive == drive.name)
        {
            return;
        }
        let id = scans.next_id;
        scans.next_id += 1;
        let total = drive.used.max(0.0) as u64;
        scans.running.push(Running {
            id,
            drive: drive.name.clone(),
            total,
            progress: progress.clone(),
            root: root_of(drive),
            before: (drive.state, drive.progress, drive.progress_text.clone()),
        });
        let record = scans.record_mut(&drive.name);
        // A new walk says nothing of the last one's end.
        record.notice = ScanNotice::None;
        record.unreadable = 0;
        let has_scan = record.tree.is_some();
        (id, has_scan, scans.walk.clone())
    };

    let root = root_of(drive);
    // shortcut: the worker is detached; a window closed mid-walk lets it finish into a channel nobody reads.
    let sender = shared.sender.clone();
    let worker_progress = progress;
    std::thread::spawn(move || {
        let result = walk(&root, &worker_progress).map(Walked::of);
        if sender.send((id, result)).is_err() {
            eprintln!(
                "scan: the window closed before the walk of {} ended",
                root.display()
            );
        }
    });

    open_tab(&window, drive);
    update_drive(&window, &drive.name, |row| Drive {
        state: DriveScanState::Scanning,
        has_scan,
        progress: 0.0,
        progress_text: SharedString::default(),
        ..row
    });
    shared.operations.push(Operation {
        id,
        kind: OperationKind::Scan,
        state: OperationState::Running,
        subject: drive.name.clone(),
        total: drive.used.max(0.0),
        seconds_left: -1,
        ..Default::default()
    });
    if !shared.timer.running() {
        let weak = Rc::downgrade(shared);
        shared
            .timer
            .start(TimerMode::Repeated, POLL, move || poll(&weak));
    }
    changed(shared);
}

/// Where the walk starts: the drive's root as Windows names it («E:\»).
fn root_of(drive: &Drive) -> PathBuf {
    if drive.path.is_empty() {
        PathBuf::from(format!("{}{}", drive.name, std::path::MAIN_SEPARATOR))
    } else {
        PathBuf::from(drive.path.as_str())
    }
}

/// A drive scanned from the «+» menu's list gets its tab (closable, as a drive opened from there); from Start, the
/// scanned drive's tab becomes the current one, where its progress shows.
fn open_tab(window: &MainWindow, drive: &Drive) {
    let api = window.global::<DrivesApi>();
    let mut tabs = drives::rows(&api.get_tabs());
    let mut at = tabs.iter().position(|tab| tab.name == drive.name);
    if at.is_none() {
        let mut picker = drives::rows(&api.get_picker_drives());
        if let Some(from) = picker.iter().position(|row| row.name == drive.name) {
            drives::open_picked(&mut tabs, &mut picker, from);
            at = Some(tabs.len() - 1);
            api.set_picker_drives(model(picker));
            api.set_tabs(model(tabs));
        }
    }
    if let Some(at) = at
        && api.get_current_index() == 0
    {
        api.set_current_index(to_int(at + 1));
    }
}

/// Every `POLL` while a walk runs: the walks that ended, then the counters of the others; the timer stops with the
/// last walk.
fn poll(weak: &RcWeak<Shared>) {
    let Some(shared) = weak.upgrade() else {
        return;
    };
    let Some(window) = shared.window.upgrade() else {
        return;
    };
    let ended: Vec<Ended> = shared.ended.try_iter().collect();
    for (id, result) in ended {
        end(&shared, &window, id, result);
    }
    let figures: Vec<(i32, SharedString, f32, SharedString, f32)> = shared
        .scans
        .borrow()
        .running
        .iter()
        .map(|running| {
            let (ratio, text) = running.share();
            (
                running.id,
                running.drive.clone(),
                ratio,
                text,
                running.shown_bytes() as f32,
            )
        })
        .collect();
    for (id, drive, ratio, text, done) in &figures {
        update_drive(&window, drive, |row| Drive {
            progress: *ratio,
            progress_text: text.clone(),
            ..row
        });
        update_operation(&shared, *id, |operation| Operation {
            done: *done,
            ..operation
        });
    }
    if figures.is_empty() {
        shared.timer.stop();
    }
    changed(&shared);
}

/// A walk ended: its tree is kept (all of it, or what a stopped walk read) and shown if its tab is the current one; an
/// error leaves the previous tree and the tab as they were, with the error's notice.
fn end(shared: &Shared, window: &MainWindow, id: i32, result: Result<Walked, ScanError>) {
    let running = {
        let mut scans = shared.scans.borrow_mut();
        let Some(at) = scans.running.iter().position(|running| running.id == id) else {
            return;
        };
        scans.running.remove(at)
    };
    if let Some(at) = shared
        .operations
        .iter()
        .position(|operation| operation.id == id)
    {
        shared.operations.remove(at);
    }
    match result {
        Ok(scan) => {
            let (ratio, text) = if scan.stopped {
                running.share()
            } else {
                (1.0, percent_text(1, 1).into())
            };
            {
                let mut scans = shared.scans.borrow_mut();
                let record = scans.record_mut(&running.drive);
                record.tree = Some(scan.tree);
                record.prepared = Some(scan.prepared);
                record.scanned_at = scan_time::now();
                record.unreadable = scan.unreadable;
                record.notice = if scan.stopped {
                    ScanNotice::Stopped
                } else {
                    ScanNotice::None
                };
            }
            // The tree just replaced leaves memory now, not when its tab is opened again; the current tab shows the
            // new one below.
            crate::explore::forget(&running.drive);
            update_drive(window, &running.drive, |row| Drive {
                state: if scan.stopped {
                    DriveScanState::Stopped
                } else {
                    DriveScanState::Scanned
                },
                has_scan: true,
                progress: ratio,
                progress_text: text.clone(),
                ..row
            });
            if is_current(window, &running.drive) {
                show_tree(shared, &running.drive);
            }
        }
        Err(error) => {
            eprintln!(
                "scan: the walk of {} could not start: {error:?}",
                running.root.display()
            );
            shared.scans.borrow_mut().record_mut(&running.drive).notice = notice_of(error);
            let (state, progress, text) = running.before.clone();
            update_drive(window, &running.drive, |row| Drive {
                state,
                progress,
                progress_text: text.clone(),
                ..row
            });
        }
    }
}

/// The engine's code as the info bar's notice.
fn notice_of(error: ScanError) -> ScanNotice {
    match error {
        // A drive's root is always a folder: a root that is a file is a drive that is not there as expected.
        ScanError::RootNotFound | ScanError::RootNotFolder => ScanNotice::NotFound,
        ScanError::RootDenied => ScanNotice::Denied,
    }
}

/// «Stop» on the walks `which` picks: each stops at its next check and keeps what it read; its operation says
/// «Stopping…» until then.
fn stop(shared: &Shared, which: impl Fn(&Running) -> bool) {
    let ids: Vec<i32> = shared
        .scans
        .borrow()
        .running
        .iter()
        .filter(|running| which(running))
        .map(|running| {
            running.progress.request_stop();
            running.id
        })
        .collect();
    for id in ids {
        update_operation(shared, id, |operation| Operation {
            state: OperationState::Stopping,
            ..operation
        });
    }
}

/// Hands the drive's tree to Explore, which shows the drive as it was left when it has shown this tree before; the
/// first time, with what the worker prepared of it.
fn show_tree(shared: &Shared, drive: &str) {
    let Some(window) = shared.window.upgrade() else {
        return;
    };
    let scan = shared
        .scans
        .borrow_mut()
        .records
        .iter_mut()
        .find(|record| record.drive == drive)
        .and_then(|record| Some((record.tree.clone()?, record.prepared.take())));
    if let Some((tree, prepared)) = scan {
        crate::explore::show(&window, drive, tree, prepared);
    }
}

/// Whether `drive` is the current tab's.
fn is_current(window: &MainWindow, drive: &str) -> bool {
    let api = window.global::<DrivesApi>();
    let tabs = drives::rows(&api.get_tabs());
    drives::tab_at(&tabs, api.get_current_index()).is_some_and(|at| tabs[at].name == drive)
}

/// What the screens show of `drive`'s scans now.
fn view(scans: &Scans, drive: &str) -> ScanView {
    let mut view = ScanView::default();
    if let Some(running) = scans.running.iter().find(|running| running.drive == drive) {
        view.files_text = whole_count_text(running.progress.files()).into();
        view.folders_text = whole_count_text(running.progress.folders()).into();
        view.space_text = size_text(running.progress.bytes() as f64).into();
        view.figures = operations::figures(running.shown_bytes() as f64, running.total as f64);
    }
    if let Some(record) = scans.record(drive) {
        view.notice = record.notice;
        view.unreadable = i32::try_from(record.unreadable).unwrap_or(i32::MAX);
        if record.tree.is_some() {
            let offset = diskdome_platform::clock::local_offset_seconds();
            let at = scan_time::local_time(record.scanned_at, offset);
            view.scanned = true;
            view.scanned_today = at.same_day(&scan_time::local_time(scan_time::now(), offset));
            view.scanned_date = at.date_text().into();
            view.scanned_time = at.time_text().into();
        }
    }
    view
}

/// The screens ask `view` again.
fn changed(shared: &Shared) {
    if let Some(window) = shared.window.upgrade() {
        let api = window.global::<ScanApi>();
        api.set_tick(api.get_tick().wrapping_add(1));
    }
}

/// Changes `drive`'s row wherever it is, a tab or the «+» menu's list (a closed tab's drive keeps scanning there).
fn update_drive(window: &MainWindow, drive: &str, change: impl Fn(Drive) -> Drive) {
    let api = window.global::<DrivesApi>();
    for rows in [api.get_tabs(), api.get_picker_drives()] {
        if let Some(at) = rows.iter().position(|row| row.name == drive)
            && let Some(row) = rows.row_data(at)
        {
            rows.set_row_data(at, change(row));
        }
    }
}

fn update_operation(shared: &Shared, id: i32, change: impl Fn(Operation) -> Operation) {
    if let Some(at) = shared
        .operations
        .iter()
        .position(|operation| operation.id == id)
        && let Some(operation) = shared.operations.row_data(at)
    {
        shared.operations.set_row_data(at, change(operation));
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use diskdome_core::ScanProgress;
    use diskdome_scan_fs::ScanError;

    use super::{Running, notice_of};
    use crate::generated::{DriveScanState, ScanNotice};

    /// A walk of a drive with 1000 bytes used that has counted `bytes`.
    fn running(bytes: u64) -> Running {
        let progress = Arc::new(ScanProgress::default());
        progress.add(0, 0, bytes);
        Running {
            id: 1,
            drive: "E:".into(),
            total: 1000,
            progress,
            root: PathBuf::from("E:\\"),
            before: (DriveScanState::NotScanned, 0.0, "".into()),
        }
    }

    #[test]
    fn the_share_is_the_bytes_counted_of_the_drives_used_space() {
        let (ratio, text) = running(420).share();
        assert!((ratio - 0.42).abs() < 1e-6);
        assert_eq!(text, "42.0%");
    }

    #[test]
    fn the_share_waits_at_99_percent_until_the_walk_ends() {
        for bytes in [995, 1000, 5000] {
            let walk = running(bytes);
            assert_eq!(walk.shown_bytes(), 990, "{bytes} counted");
            assert_eq!(walk.share().1, "99.0%");
        }
    }

    #[test]
    fn a_drive_without_a_used_space_has_no_share() {
        let walk = Running {
            total: 0,
            ..running(420)
        };
        assert_eq!(walk.share(), (0.0, "".into()));
    }

    #[test]
    fn each_error_code_has_its_notice() {
        assert_eq!(notice_of(ScanError::RootNotFound), ScanNotice::NotFound);
        assert_eq!(notice_of(ScanError::RootNotFolder), ScanNotice::NotFound);
        assert_eq!(notice_of(ScanError::RootDenied), ScanNotice::Denied);
    }
}
