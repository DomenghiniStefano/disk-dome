//! The main window's scans (`docs/screens.md` § 2.2, § 6.7, § 6.17): «Scan» on a drive reads it on a worker thread of
//! its own, so the interface stays free and several drives can scan at once, never one drive twice. In the drive's-index
//! mode (`ScanMode.index`, offered only when the app runs from a protected folder) an NTFS drive's `$MFT` is read by the
//! elevated scanner (`diskdome_platform::elevated::scan_volume`, a UAC prompt owned by the window); otherwise, and for
//! every other drive, its folders are walked (`diskdome_scan_fs::scan`, without administrator rights: the interface never
//! runs elevated, rule 4). One timer reads every running scan's counters (`ScanProgress`) every `POLL` and feeds the
//! drive's tab (its ring and percentage), the progress view (`ScanApi.view`) and the status bar's operations
//! (`OperationsApi`), and takes the scans that ended from a channel, each tree already prepared for Explore by its worker
//! (the passes over every entry stay off the interface's thread). Per drive it keeps the last tree and when it was read:
//! a stopped walk keeps what it read, a stopped index read or an error keeps the previous tree. What a scan says
//! (stopped, an error, unreadable folders) is a code that Slint words (`ScanLook`); paths only go to the log. A drive read to
//! its end leaves its summary (§ 4.8), written by its worker once the window has the tree (`Engines.save`). A scan that
//! gives a tree tells `crate::navigation`, which chooses the section its tab opens on (§ 6.11).
//!
//! F5 (`rescan`, § 6.17 «Rescan this folder») walks one folder of the drive shown again on a worker, whatever mode read
//! the drive: with the user's own rights (rule 4), so on a drive read by its index it may read less, which the «folders
//! not read» bar says. Its tree is swapped into the scan (`Tree::replace_subtree` under the write lock, taken only when
//! no reader holds it, so the interface's thread never waits) and the notice says the folder's change in size. While
//! it runs the drive is not scanned again and its file actions wait (`rescanning`, `crate::commands`).
//!
//! Every piece of state lives on the interface's thread in one `Rc`; the workers own only their scan, its counters
//! and the sending end of the channel. A borrow of that state never spans a call into Slint, which may ask `view`.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak as RcWeak};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, RwLock, TryLockError};
use std::time::{Duration, Instant};

use diskdome_core::{ScanProgress, SharedTree, Summary, Tree};
use diskdome_platform::elevated::{ElevatedError, Owner};
use diskdome_scan_fs::{FolderScan, ScanError};
use raw_window_handle::HasWindowHandle;
use slint::{ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel, Weak};

use crate::delete_plan::special;
use crate::explore::Prepared;
use crate::explore_selection::top_level;
use crate::generated::{
    DeleteSpecial, Drive, DriveKind, DriveScanState, DrivesApi, MainWindow, NoticeData, NoticeWhat,
    Operation, OperationKind, OperationState, OperationsApi, ScanApi, ScanMode, ScanNotice,
    ScanPhase, ScanView,
};
use crate::table_cells::{percent_text, size_text, whole_count_text};
use crate::{drives, model, navigation, notices, operations, scan_time, settings, to_int};

/// How a drive's folders are walked: `diskdome_scan_fs::scan` in the app, a fake walk in the tests.
pub type Walk = Arc<dyn Fn(&Path, &ScanProgress) -> Result<FolderScan, ScanError> + Send + Sync>;

/// How a drive's index is read in the drive's-index mode: `diskdome_platform::elevated::scan_volume` in the app (the UAC
/// prompt owned by the window, when it has one), a fake in the tests: never a prompt in a test.
pub type IndexScan =
    Arc<dyn Fn(char, Option<Owner>, &ScanProgress) -> Result<Tree, ElevatedError> + Send + Sync>;

/// What a drive read to its end leaves (`docs/screens.md` § 4.8): its summary, saved by [`save_summary`] in the app,
/// recorded in the tests, which never write into the user's folders. Called on the scan's worker with the drive's root.
pub type Save = Arc<dyn Fn(&Path, &Summary) + Send + Sync>;

/// How the window scans: its two ways, whether the drive's index may be read (`ScanApi.index-offered`), which also
/// makes it the mode at launch, and how a finished scan's summary is saved.
pub struct Engines {
    pub walk: Walk,
    pub index: IndexScan,
    pub index_offered: bool,
    pub save: Save,
}

/// How often the running walks' counters are read: often enough for numbers that visibly grow, rarely enough to cost
/// nothing next to the walk.
pub const POLL: Duration = Duration::from_millis(150);

/// The percentage waits at 99 % until the scan ends: a walk's whole, the drive's used space from Windows, only estimates
/// what the walk will count, and the index's records read leave the tree to build and hand over.
const CAP_PER_MILLE: u64 = 990;
const PER_MILLE: u64 = 1000;
const BYTES_PER_MB: f64 = 1024.0 * 1024.0;
/// The signs of a folder's change in size (§ 6.17 «+1.2 GB since last time»): the true minus, not a hyphen.
const GREW: &str = "+";
const SHRANK: &str = "\u{2212}";

/// A scan's end, sent by its worker: the running scan's id and what it read, or why it read nothing.
type Ended = (i32, Result<Done, Failure>);

/// What a worker read: a drive (or a folder's tab), ready for Explore, or a folder of a scan read again (F5).
enum Done {
    Drive(Walked),
    // Boxed: a walk's tree is held inline, a drive's behind its `Arc`.
    Folder(Box<FolderScan>),
}

/// Why a scan gave no tree: the engine's code, worded by Slint (`notice_of`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Failure {
    Walk(ScanError),
    Index(ElevatedError),
}

/// What a scan read, made ready for Explore on its worker (`explore::prepare`): the interface's thread only installs it.
struct Walked {
    tree: SharedTree,
    prepared: Prepared,
    /// How it was read in the end: an index read of a drive that is not NTFS walks its folders.
    mode: ScanMode,
    stopped: bool,
    unreadable: u64,
}

impl Walked {
    fn of(scan: FolderScan) -> Self {
        let tree = Arc::new(RwLock::new(scan.tree));
        Self {
            prepared: crate::explore::prepare(tree.clone()),
            tree,
            mode: ScanMode::Folders,
            stopped: scan.stopped,
            unreadable: scan.unreadable,
        }
    }

    /// A drive's whole index: it is all or nothing, never stopped half-way, every folder read.
    fn of_index(tree: Tree) -> Self {
        let walked = Self::of(FolderScan {
            tree,
            stopped: false,
            unreadable: 0,
        });
        Self {
            mode: ScanMode::Index,
            ..walked
        }
    }
}

/// A scan running on its worker thread.
struct Running {
    id: i32,
    drive: SharedString,
    /// The drive's used space from Windows, the percentage's whole; 0 when Windows did not say.
    total: u64,
    progress: Arc<ScanProgress>,
    /// Where the scan starts («E:\»), for the log.
    root: PathBuf,
    /// When the scan was asked for, for the log.
    started: Instant,
    /// The tab as it was before this scan, put back if the scan fails.
    before: (DriveScanState, f32, SharedString),
    /// The drive's index is read, not its folders.
    index: bool,
    /// When the first records of the index were seen read, and how many: the pace of the time left starts there.
    first_read: Option<(Instant, u64)>,
    /// The time left to read the index, seconds, from the last poll.
    seconds_left: Option<u64>,
    /// A network drive or path: a root that cannot be found is a server that does not answer (§ 6.14).
    network: bool,
    /// Its tab closed while it ran: asked to stop, and what it returns is dropped (§ 6.13, card #254).
    dropped: bool,
    /// A folder of the drive's scan read again (F5), not the drive.
    rescan: Option<Rescan>,
}

/// A folder read again (F5, § 6.17): the scan it goes into, its entry there, its name for the notice, and its size
/// before, the percentage's whole and what the notice compares the new one with.
struct Rescan {
    tree: SharedTree,
    entry: u32,
    name: SharedString,
    before: u64,
}

impl Running {
    /// What the scan has read, as bytes of the drive's used space, held under the cap until the scan ends: the index's
    /// records read of all it holds once its size is known, else the bytes counted.
    fn shown_bytes(&self) -> u64 {
        let records = self.progress.records_total();
        let read = if records > 0 {
            let share = self.progress.records_read().min(records) as f64 / records as f64;
            (self.total as f64 * share) as u64
        } else {
            self.progress.bytes()
        };
        read.min(self.total.saturating_mul(CAP_PER_MILLE) / PER_MILLE)
    }

    /// The share of the drive read, 0 to 1, and as the interface writes it («42.0%»).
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

    /// What the scan is doing now.
    fn phase(&self) -> ScanPhase {
        if !self.index {
            ScanPhase::Folders
        } else if self.progress.records_total() == 0 {
            // shortcut: a drive that turns out not NTFS walks its folders (`run`) but still says the index here; Windows
            // called it NTFS (`Drive.fast`), so it is rare.
            ScanPhase::Permission
        } else {
            ScanPhase::Index
        }
    }

    /// Reads the index's pace at `now` and keeps the time left it gives.
    fn measure(&mut self, now: Instant) {
        let read = self.progress.records_read();
        let Some((since, read_then)) = self.first_read else {
            if read > 0 {
                self.first_read = Some((now, read));
            }
            return;
        };
        self.seconds_left = seconds_left(
            read - read_then.min(read),
            now.saturating_duration_since(since),
            self.progress.records_total().saturating_sub(read),
        );
    }
}

/// Seconds left to read `left` more records at the pace of `read` records in `elapsed`, rounded up; `None` until a
/// pace is known.
fn seconds_left(read: u64, elapsed: Duration, left: u64) -> Option<u64> {
    if read == 0 || elapsed.is_zero() {
        return None;
    }
    let per_second = read as f64 / elapsed.as_secs_f64();
    Some((left as f64 / per_second).ceil() as u64)
}

/// What a drive's last walks left.
struct Record {
    drive: SharedString,
    tree: Option<SharedTree>,
    /// What the worker prepared of `tree` for Explore, until Explore first shows it.
    prepared: Option<Prepared>,
    /// When `tree` was read, Unix seconds.
    scanned_at: i64,
    /// How long the scan that gave `tree` took, whole seconds; 0 when it is not known.
    took_seconds: i32,
    notice: ScanNotice,
    /// Folders the last walk could not list; 0 once the user closed the bar.
    unreadable: u64,
}

struct Scans {
    walk: Walk,
    index: IndexScan,
    save: Save,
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
            took_seconds: 0,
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
    /// Folders read again whose tree waits for the scan's readers to let go before it is swapped in (`end_rescan`).
    waiting: RefCell<Vec<Ended>>,
}

thread_local! {
    // The main window's scans, one per thread (each test runs its own), for F5 and the commands' states.
    static SCANNER: RefCell<RcWeak<Shared>> = const { RefCell::new(RcWeak::new()) };
}

/// The window's scans, for what the rest of the window asks of them.
pub struct Scanner(Rc<Shared>);

impl Scanner {
    /// `drive`'s tab closed: its scan, its notice and its Explore are dropped, and its row says it is not scanned. A scan
    /// of it that runs is asked to stop (§ 6.13 «Close tab»: it stops a scan) and what it returns is dropped, its tree
    /// freed: no tab waits for it.
    pub fn forget(&self, drive: &str) {
        let Some(window) = self.0.window.upgrade() else {
            return;
        };
        stop(&self.0, |running| running.drive == drive);
        {
            let mut scans = self.0.scans.borrow_mut();
            for running in scans
                .running
                .iter_mut()
                .filter(|running| running.drive == drive)
            {
                running.dropped = true;
            }
            scans.records.retain(|record| record.drive != drive);
        }
        crate::explore::forget(drive);
        crate::filters::forget(drive);
        crate::overview::forget(drive);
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
/// (`ScanApi`), the status bar's «Stop» (`OperationsApi.stop-requested`). `engines` read the drives; the mode starts as
/// the settings keep it, the drive's index only where it is offered (§ 6.7, `settings::mode_of`).
pub fn install(window: &MainWindow, engines: Engines) -> Scanner {
    let (sender, ended) = channel();
    let operations = Rc::new(VecModel::default());
    window
        .global::<OperationsApi>()
        .set_operations(ModelRc::from(operations.clone()));
    let shared = Rc::new(Shared {
        window: window.as_weak(),
        scans: RefCell::new(Scans {
            walk: engines.walk,
            index: engines.index,
            save: engines.save,
            running: Vec::new(),
            records: Vec::new(),
            next_id: 1,
        }),
        operations,
        timer: Timer::default(),
        sender,
        ended,
        waiting: RefCell::default(),
    });
    SCANNER.set(Rc::downgrade(&shared));

    let api = window.global::<ScanApi>();
    api.set_index_offered(engines.index_offered);
    api.set_mode(settings::mode_of(
        settings::current(window).scan_mode,
        engines.index_offered,
    ));
    let on = shared.clone();
    window
        .global::<DrivesApi>()
        .on_scan_requested(move |drive| start(&on, &drive, Way::AsChosen));
    let on = shared.clone();
    api.on_walk_requested(move |drive| start(&on, &drive, Way::Folders));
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
        .on_stop_requested(move |id| {
            stop(&on, |running| running.id == id);
            // The file actions' rows share the model (`crate::file_actions`, their ids below 1).
            if let Some(window) = on.window.upgrade() {
                crate::file_actions::stop(&window, id);
            }
        });
    // Last: the bindings that asked `view` before it was wired ask again.
    api.set_tick(api.get_tick() + 1);
    Scanner(shared)
}

/// Which way a «Scan» reads its drive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// The mode chosen (`ScanApi.mode`): the index of an NTFS drive in the drive's-index mode, else its folders.
    AsChosen,
    /// Its folders, whatever the mode: «Scan folder by folder» on an info bar about the index.
    Folders,
}

/// What a worker reads: an NTFS drive's index by its letter, or the folders under its root.
enum Read {
    Index(char, Option<Owner>),
    Folders,
}

/// «Scan» on a drive: its scan starts on a worker thread, unless one already runs for it. A drive of the «+» menu
/// gets its tab; from Start, the drive's tab becomes the current one (§ 6.16).
fn start(shared: &Rc<Shared>, drive: &Drive, way: Way) {
    let Some(window) = shared.window.upgrade() else {
        return;
    };
    // A FAT, exFAT or network drive has no index to read (`Drive.fast`): it always walks, with no message.
    let read = if way == Way::AsChosen
        && window.global::<ScanApi>().get_mode() == ScanMode::Index
        && drive.fast
        && let Some(letter) = letter_of(drive)
    {
        Read::Index(letter, owner_of(&window))
    } else {
        Read::Folders
    };
    // Summaries are kept per volume: a folder or a network path leaves none (§ 4.8).
    let whole_drive = letter_of(drive).is_some();
    let progress = Arc::new(ScanProgress::default());
    let (id, has_scan, walk, index, save) = {
        let mut scans = shared.scans.borrow_mut();
        // A drive's scan of a closed tab still stopping counts too: two reads of one drive never run together (§ 6.17).
        // A folder's or a network path's does not: its walk may hang on a server for minutes, and its tab opened again
        // (or another folder of the same name) is a new scan, whose end the dropped one's never takes.
        if scans
            .running
            .iter()
            .any(|running| running.drive == drive.name && (whole_drive || !running.dropped))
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
            started: Instant::now(),
            before: (drive.state, drive.progress, drive.progress_text.clone()),
            index: matches!(read, Read::Index(..)),
            first_read: None,
            seconds_left: None,
            network: drive.kind == DriveKind::Network,
            dropped: false,
            rescan: None,
        });
        let record = scans.record_mut(&drive.name);
        // A new scan says nothing of the last one's end.
        record.notice = ScanNotice::None;
        record.unreadable = 0;
        let has_scan = record.tree.is_some();
        (
            id,
            has_scan,
            scans.walk.clone(),
            scans.index.clone(),
            scans.save.clone(),
        )
    };

    let root = root_of(drive);
    // shortcut: the worker is detached; a window closed mid-scan lets it finish into a channel nobody reads.
    let sender = shared.sender.clone();
    let worker_progress = progress;
    std::thread::spawn(move || {
        // Here, not on the interface's thread: it opens the root; the tree is shown only after this worker sends.
        diskdome_platform::places::resolve_system_places(&root.display().to_string());
        let walked =
            |progress: &ScanProgress| walk(&root, progress).map(Walked::of).map_err(Failure::Walk);
        let result = match read {
            Read::Index(letter, owner) => match index(letter, owner, &worker_progress) {
                Ok(tree) => Ok(Walked::of_index(tree)),
                // Not NTFS after all: its folders are walked, with no message (§ 6.14 says it only for a drive the
                // user chose to read by its index; here Windows itself called it NTFS).
                Err(ElevatedError::NotNtfs) => walked(&worker_progress),
                Err(error) => Err(Failure::Index(error)),
            },
            Read::Folders => walked(&worker_progress),
        };
        // A stopped walk is not the drive: only a scan read to its end leaves a summary.
        let finished = match &result {
            Ok(walked) if whole_drive && !walked.stopped => {
                Some((walked.tree.clone(), walked.prepared.stats().clone()))
            }
            Ok(_) | Err(_) => None,
        };
        if sender.send((id, result.map(Done::Drive))).is_err() {
            eprintln!(
                "scan: the window closed before the scan of {} ended",
                root.display()
            );
        }
        // After the hand-over: the window shows the tree while the summary is written.
        if let Some((tree, stats)) = finished {
            let space = diskdome_platform::volume_space(&root.to_string_lossy())
                .map(|space| (space.capacity, space.free));
            let time = u64::try_from(scan_time::now()).unwrap_or(0);
            save(
                &root,
                &Summary::of(&crate::explore_tree::read(&tree), &stats, time, space),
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
    start_polling(shared);
    changed(shared);
}

/// The poll timer runs, if it did not.
fn start_polling(shared: &Rc<Shared>) {
    if !shared.timer.running() {
        let weak = Rc::downgrade(shared);
        shared
            .timer
            .start(TimerMode::Repeated, POLL, move || poll(&weak));
    }
}

/// Whether a folder of `drive` is being read again (F5): its file actions and its scans wait (§ 6.13).
pub fn rescanning(drive: &str) -> bool {
    SCANNER.with_borrow(RcWeak::upgrade).is_some_and(|shared| {
        shared
            .scans
            .borrow()
            .running
            .iter()
            .any(|running| running.drive == drive && running.rescan.is_some() && !running.dropped)
    })
}

/// F5 (§ 6.17): the selected folder of the drive shown, or the selected file's folder, is walked again on a worker,
/// unless a scan of the drive runs. A link, junction or mount point is walked as its folder: its content is another
/// place's, which the scan does not count (rule 3: grafted in, the view would lie). Its root is the drive's own scan
/// again, as Ctrl+F5 (`DrivesApi.scan-requested`).
pub fn rescan(window: &MainWindow) {
    let Some(shared) = SCANNER.with_borrow(RcWeak::upgrade) else {
        return;
    };
    let Some(drive) = navigation::shown_drive(window) else {
        return;
    };
    let Some(tree) = crate::explore::with_scan(&drive.name, |tree, _| tree.clone()) else {
        return;
    };
    let (rescan, root) = {
        let read = crate::explore_tree::read(&tree);
        let Some(&item) = top_level(&read, &crate::explore::selection(&drive.name)).first() else {
            return;
        };
        let link = matches!(special(&read, &[item]), Some((DeleteSpecial::Link, _)));
        let folder = if read.is_dir(item) && !link {
            item
        } else {
            read.parent[item as usize]
        };
        if folder == read.root {
            drop(read);
            window.global::<DrivesApi>().invoke_scan_requested(drive);
            return;
        }
        let path = crate::context_menu::full_path(&root_of(&drive), &read, folder);
        (
            Rescan {
                tree: tree.clone(),
                entry: folder,
                name: read.name(folder).into(),
                before: read.size[folder as usize],
            },
            path,
        )
    };
    start_rescan(&shared, &drive, rescan, root);
}

/// Walks the folder at `root` again on a worker thread, its row in the status bar with «Stop», unless a scan of the
/// drive already runs.
fn start_rescan(shared: &Rc<Shared>, drive: &Drive, rescan: Rescan, root: PathBuf) {
    let progress = Arc::new(ScanProgress::default());
    let entry = rescan.entry;
    let operation = Operation {
        kind: OperationKind::Scan,
        state: OperationState::Running,
        subject: rescan.name.clone(),
        total: rescan.before as f32,
        seconds_left: -1,
        ..Default::default()
    };
    let (id, walk) = {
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
        scans.running.push(Running {
            id,
            drive: drive.name.clone(),
            total: rescan.before,
            progress: progress.clone(),
            root: root.clone(),
            started: Instant::now(),
            before: (drive.state, drive.progress, drive.progress_text.clone()),
            index: false,
            first_read: None,
            seconds_left: None,
            network: drive.kind == DriveKind::Network,
            dropped: false,
            rescan: Some(rescan),
        });
        (id, scans.walk.clone())
    };
    let sender = shared.sender.clone();
    // shortcut: detached as a drive's walk; a window closed meanwhile lets it finish into a channel nobody reads.
    std::thread::spawn(move || {
        let result = walk(&root, &progress)
            .map(|scan| Done::Folder(Box::new(scan)))
            .map_err(Failure::Walk);
        if sender.send((id, result)).is_err() {
            eprintln!(
                "scan: the window closed before {} was read again",
                root.display()
            );
        }
    });
    shared.operations.push(Operation { id, ..operation });
    if let Some(window) = shared.window.upgrade() {
        crate::explore::set_reading(&window, &drive.name, Some((entry, 0.0, "")));
    }
    start_polling(shared);
    changed(shared);
}

/// A folder's change in size as the notice says it (§ 6.17): its new size against the old, signed, as § 4.1 writes a
/// size («+1.2 GB», «−300 MB»); empty when it is the same to the byte («no difference since last time»).
pub fn size_change_text(before: u64, after: u64) -> String {
    match after.cmp(&before) {
        Ordering::Greater => format!("{GREW}{}", size_text((after - before) as f64)),
        Ordering::Less => format!("{SHRANK}{}", size_text((before - after) as f64)),
        Ordering::Equal => String::new(),
    }
}

/// Saves `summary` of the drive at `root` among its volume's summaries (`%LOCALAPPDATA%\DiskDome\scans\<volume
/// serial>\`, § 4.8), never over an existing file, then deletes the ones no longer kept; a failure goes to the log only.
pub fn save_summary(root: &Path, summary: &Summary) {
    let saved = diskdome_platform::summaries::scans_folder(&root.to_string_lossy())
        .map_err(|error| error.to_string())
        .and_then(|folder| {
            std::fs::File::create_new(folder.join(summary.file_name()))
                .map_err(|error| error.to_string())
                .and_then(|file| summary.write_to(file).map_err(|error| format!("{error:?}")))
                .map(|()| folder)
        });
    match saved {
        Ok(folder) => {
            if let Err(error) = diskdome_platform::summaries::prune(&folder) {
                eprintln!(
                    "scan: old summaries of {} were not deleted: {error}",
                    root.display()
                );
            }
        }
        Err(error) => eprintln!(
            "scan: the summary of {} was not saved: {error}",
            root.display()
        ),
    }
}

/// A drive's letter, from its name («C:»); none for a folder or a network path.
fn letter_of(drive: &Drive) -> Option<char> {
    let mut chars = drive.name.chars();
    if let (Some(letter), Some(':'), None) = (chars.next(), chars.next(), chars.next())
        && letter.is_ascii_alphabetic()
    {
        Some(letter)
    } else {
        None
    }
}

/// The window the UAC prompt belongs to; none off screen (the tests), where no prompt ever shows.
pub(crate) fn owner_of(window: &MainWindow) -> Option<Owner> {
    let handle = window.window().window_handle();
    let raw = handle.window_handle().ok()?.as_raw();
    Owner::of(raw)
}

/// Where the walk starts: the drive's root as Windows names it («E:\»); the path its scan's entries are below.
pub(crate) fn root_of(drive: &Drive) -> PathBuf {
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
    let ended: Vec<Ended> = shared
        .waiting
        .take()
        .into_iter()
        .chain(shared.ended.try_iter())
        .collect();
    for (id, result) in ended {
        if let Some(back) = end(&shared, &window, id, result) {
            shared.waiting.borrow_mut().push(back);
        }
    }
    let now = Instant::now();
    let readings: Vec<Reading> = shared
        .scans
        .borrow_mut()
        .running
        .iter_mut()
        // A dropped scan keeps the timer running for its end, but no row shows it any more.
        .filter(|running| !running.dropped)
        .map(|running| {
            running.measure(now);
            let (ratio, text) = running.share();
            Reading {
                id: running.id,
                drive: running.drive.clone(),
                ratio,
                text,
                done: running.shown_bytes() as f32,
                seconds_left: seconds_or_unknown(running.seconds_left),
                folder: running.rescan.as_ref().map(|rescan| rescan.entry),
            }
        })
        .collect();
    for reading in &readings {
        // A folder read again shows in its row and its box, and leaves its drive's tab as it is.
        match reading.folder {
            Some(entry) => crate::explore::set_reading(
                &window,
                &reading.drive,
                Some((entry, reading.ratio, reading.text.as_str())),
            ),
            None => update_drive(&window, &reading.drive, |row| Drive {
                progress: reading.ratio,
                progress_text: reading.text.clone(),
                ..row
            }),
        }
        update_operation(&shared, reading.id, |operation| Operation {
            done: reading.done,
            seconds_left: reading.seconds_left,
            ..operation
        });
    }
    if shared.scans.borrow().running.is_empty() {
        shared.timer.stop();
    }
    changed(&shared);
}

/// One running scan as a poll read it, for its tab and its operation.
struct Reading {
    id: i32,
    drive: SharedString,
    ratio: f32,
    text: SharedString,
    done: f32,
    seconds_left: i32,
    /// The folder read again, for a rescan (F5) rather than the drive's scan.
    folder: Option<u32>,
}

/// The time left as Slint takes it: -1 while it is not known.
fn seconds_or_unknown(seconds: Option<u64>) -> i32 {
    seconds.map_or(-1, |seconds| i32::try_from(seconds).unwrap_or(i32::MAX))
}

/// A scan ended: its tree is kept (all of it, or what a stopped walk read) and shown if its tab is the current one; an
/// error or a stopped index read leaves the previous tree and the tab as they were, with the error's notice. A folder
/// read again goes to `end_rescan`; given back when its tree must wait for the scan's readers.
fn end(
    shared: &Shared,
    window: &MainWindow,
    id: i32,
    result: Result<Done, Failure>,
) -> Option<Ended> {
    let result = match result {
        Ok(Done::Folder(scan)) => {
            return end_rescan(shared, window, id, scan)
                .err()
                .map(|scan| (id, Ok(Done::Folder(scan))));
        }
        Ok(Done::Drive(walked)) => Ok(walked),
        Err(error) => Err(error),
    };
    let running = {
        let mut scans = shared.scans.borrow_mut();
        let at = scans.running.iter().position(|running| running.id == id)?;
        scans.running.remove(at)
    };
    remove_operation(shared, id);
    if running.dropped {
        // Its tab is gone: the tree (or the error) leaves memory here, unseen.
        return None;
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
            crate::filters::forget_scan(&running.drive);
            crate::overview::forget(&running.drive);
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
            crate::navigation::scan_ended(
                window,
                &running.drive,
                crate::navigation::ScanEnd {
                    stopped: scan.stopped,
                    files: running.progress.files(),
                    folders: running.progress.folders(),
                },
            );
            if is_current(window, &running.drive) {
                show_tree(shared, &running.drive);
            }
            // After the hand-over, so the time includes what Explore does with the tree.
            let took = running.started.elapsed();
            shared
                .scans
                .borrow_mut()
                .record_mut(&running.drive)
                .took_seconds = whole_seconds(took);
            eprintln!(
                "{}",
                scan_log_line(
                    &running.root,
                    scan.mode,
                    scan.stopped,
                    took,
                    running.progress.files() + running.progress.folders(),
                    // Committed memory, the figure `docs/architecture.md` gives for a scan.
                    diskdome_platform::memory().map(|memory| memory.peak_private),
                )
            );
        }
        Err(error) => {
            eprintln!("scan: {} was not read: {error:?}", running.root.display());
            if let Some(rescan) = running.rescan {
                crate::explore::set_reading(window, &running.drive, None);
                notices::show(
                    window,
                    NoticeData {
                        what: NoticeWhat::RescanFailed,
                        drive: running.drive,
                        name: rescan.name,
                        ..NoticeData::default()
                    },
                );
                return None;
            }
            shared.scans.borrow_mut().record_mut(&running.drive).notice =
                notice_of(error, running.network);
            let (state, progress, text) = running.before.clone();
            update_drive(window, &running.drive, |row| Drive {
                state,
                progress,
                progress_text: text.clone(),
                ..row
            });
        }
    }
    None
}

/// A folder read again ended (F5, § 6.17): read to its end, its tree replaces the folder's content in the scan, under
/// the write lock taken only if no reader holds it (else `scan` is given back for the next poll), Explore shows the
/// edited tree and the notice says the change in size; its unreadable folders take the old content's place in the
/// drive's «folders not read» count, and the Undo steps pointing inside it go with that content. Stopped (even while
/// it waited for the lock) or dropped (its tab closed), the folder stays as it was.
fn end_rescan(
    shared: &Shared,
    window: &MainWindow,
    id: i32,
    scan: Box<FolderScan>,
) -> Result<(), Box<FolderScan>> {
    let (running, swapped) = {
        let mut scans = shared.scans.borrow_mut();
        let Some(at) = scans.running.iter().position(|running| running.id == id) else {
            return Ok(());
        };
        let running = &scans.running[at];
        let stopped = scan.stopped || running.progress.stop_requested();
        let swapped = match &running.rescan {
            Some(rescan) if !running.dropped && !stopped => {
                let mut tree = match rescan.tree.try_write() {
                    Ok(tree) => tree,
                    Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
                    Err(TryLockError::WouldBlock) => return Err(scan),
                };
                let unreadable_before = tree.unreadable_below(rescan.entry);
                let forgotten =
                    crate::file_actions::forget_below(&running.drive, &tree, rescan.entry);
                tree.replace_subtree(rescan.entry, &scan.tree, scan.tree.root);
                Some(Swap {
                    after: tree.size[rescan.entry as usize],
                    unreadable_before,
                    forgotten,
                })
            }
            Some(_) | None => None,
        };
        (scans.running.remove(at), swapped)
    };
    remove_operation(shared, id);
    crate::explore::set_reading(window, &running.drive, None);
    let (Some(rescan), Some(swap)) = (running.rescan, swapped) else {
        return Ok(());
    };
    {
        let mut scans = shared.scans.borrow_mut();
        let record = scans.record_mut(&running.drive);
        record.unreadable =
            record.unreadable.saturating_sub(swap.unreadable_before) + scan.unreadable;
    }
    crate::explore::refresh(window, &running.drive);
    notices::show(
        window,
        NoticeData {
            what: NoticeWhat::Rescanned,
            drive: running.drive,
            name: rescan.name,
            size_text: size_change_text(rescan.before, swap.after).into(),
            time: scan_time::local_at(scan_time::now()).time_text().into(),
            count: to_int(swap.forgotten),
            ..NoticeData::default()
        },
    );
    changed(shared);
    Ok(())
}

/// What swapping a folder read again changed: its new size, the unreadable folders its old content counted, and the
/// Undo steps dropped with that content.
struct Swap {
    after: u64,
    unreadable_before: u64,
    forgotten: usize,
}

/// Takes the status bar's row of operation `id` away.
fn remove_operation(shared: &Shared, id: i32) {
    if let Some(at) = shared
        .operations
        .iter()
        .position(|operation| operation.id == id)
    {
        shared.operations.remove(at);
    }
}

/// A scan's duration as the status bar says it: the nearest second, never «0 s» (0 means not known).
fn whole_seconds(took: Duration) -> i32 {
    took.as_secs_f64().round().max(1.0) as i32
}

/// The log's line for a scan that gave a tree: what to compare between runs. `peak_bytes` is this process's since its
/// launch, `None` where it is not measured; the elevated scanner's memory is not in it.
fn scan_log_line(
    root: &Path,
    mode: ScanMode,
    stopped: bool,
    elapsed: Duration,
    entries: u64,
    peak_bytes: Option<u64>,
) -> String {
    let end = if stopped { "stopped after" } else { "done in" };
    let mode = match mode {
        ScanMode::Folders => "walk",
        ScanMode::Index => "index",
    };
    let peak = peak_bytes.map_or_else(
        || "not measured".to_owned(),
        |bytes| format!("{:.0} MB", bytes as f64 / BYTES_PER_MB),
    );
    format!(
        "scan: {} {end} {:.2} s ({mode}), {entries} entries, peak {peak}",
        root.display(),
        elapsed.as_secs_f64(),
    )
}

/// The engine's code as the info bar's notice (§ 6.14); on a `network` drive or path, a root not found is a server that
/// does not answer (`NetworkUnreachable`).
fn notice_of(failure: Failure, network: bool) -> ScanNotice {
    match failure {
        Failure::Walk(ScanError::RootNotFound) if network => ScanNotice::Unreachable,
        // A drive's root is always a folder: a root that is a file is a drive that is not there as expected.
        Failure::Walk(ScanError::RootNotFound | ScanError::RootNotFolder) => ScanNotice::NotFound,
        Failure::Walk(ScanError::RootDenied) => ScanNotice::Denied,
        Failure::Index(ElevatedError::Declined) => ScanNotice::Declined,
        Failure::Index(ElevatedError::ScannerMissing) => ScanNotice::ScannerMissing,
        Failure::Index(ElevatedError::CallerRejected) => ScanNotice::NeedsAdmin,
        // An index read is all or nothing: stopped, the previous scan stays and nothing needs saying (§ 6.17).
        Failure::Index(ElevatedError::Stopped) => ScanNotice::None,
        Failure::Index(
            ElevatedError::LaunchFailed
            | ElevatedError::ScannerFailed
            | ElevatedError::NotNtfs
            | ElevatedError::BadHandOver
            | ElevatedError::BadDrive
            | ElevatedError::Unsupported,
        ) => ScanNotice::IndexFailed,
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
    let mut view = ScanView {
        seconds_left: seconds_or_unknown(None),
        ..ScanView::default()
    };
    if let Some(running) = scans
        .running
        .iter()
        .find(|running| running.drive == drive && !running.dropped && running.rescan.is_none())
    {
        view.phase = running.phase();
        view.seconds_left = seconds_or_unknown(running.seconds_left);
        view.files_text = whole_count_text(running.progress.files()).into();
        view.folders_text = whole_count_text(running.progress.folders()).into();
        view.space_text = size_text(running.progress.bytes() as f64).into();
        view.figures = operations::figures(running.shown_bytes() as f64, running.total as f64);
    }
    if let Some(record) = scans.record(drive) {
        view.notice = record.notice;
        view.unreadable = i32::try_from(record.unreadable).unwrap_or(i32::MAX);
        if record.tree.is_some() {
            let at = scan_time::local_at(record.scanned_at);
            view.scanned = true;
            view.scanned_today = at.same_day(&scan_time::local_time(
                scan_time::now(),
                diskdome_platform::clock::local_offset_seconds(),
            ));
            view.scanned_date = at.date_text().into();
            view.scanned_time = at.time_text().into();
            view.took_seconds = record.took_seconds;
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
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use diskdome_core::ScanProgress;
    use diskdome_platform::elevated::ElevatedError;
    use diskdome_scan_fs::ScanError;

    use super::{Failure, Running, notice_of, scan_log_line, seconds_left, size_change_text};
    use crate::generated::{DriveScanState, ScanMode, ScanNotice, ScanPhase};
    use crate::table_cells::{GIB, size_text};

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
            started: Instant::now(),
            before: (DriveScanState::NotScanned, 0.0, "".into()),
            index: false,
            first_read: None,
            seconds_left: None,
            network: false,
            dropped: false,
            rescan: None,
        }
    }

    /// A read of a drive's index of `total` records, with 1000 bytes used, that has read `read` of them.
    fn reading_index(read: u64, total: u64) -> Running {
        let index = Running {
            index: true,
            ..running(0)
        };
        index.progress.expect_records(total);
        index.progress.read_records(read);
        index
    }

    /// § 2.2: the index's percentage is its records read of all it holds, held at 99 % until the tree arrives.
    #[test]
    fn the_index_share_is_its_records_read() {
        assert_eq!(reading_index(250, 1000).share().1, "25.0%");
        assert_eq!(reading_index(1000, 1000).share().1, "99.0%");
    }

    /// Before the index's size is known the scan waits for Windows' permission; a walk always reads folders.
    #[test]
    fn the_phase_follows_what_the_scan_knows() {
        assert_eq!(running(0).phase(), ScanPhase::Folders);
        assert_eq!(reading_index(0, 0).phase(), ScanPhase::Permission);
        assert_eq!(reading_index(0, 1000).phase(), ScanPhase::Index);
    }

    /// The time left: the records still to read at the pace since the first ones were seen, rounded up.
    #[test]
    fn the_time_left_follows_the_pace_so_far() {
        assert_eq!(seconds_left(100, Duration::from_secs(1), 250), Some(3));
        assert_eq!(
            seconds_left(0, Duration::from_secs(1), 250),
            None,
            "no pace yet"
        );
        assert_eq!(seconds_left(100, Duration::ZERO, 250), None);

        let mut index = reading_index(100, 1000);
        let start = Instant::now();
        index.measure(start);
        assert_eq!(index.seconds_left, None, "one reading gives no pace");
        index.progress.read_records(300);
        index.measure(start + Duration::from_secs(3));
        assert_eq!(
            index.seconds_left,
            Some(6),
            "100 records a second, 600 left"
        );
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
    fn the_log_line_gives_the_time_the_entries_and_the_peak() {
        let line = |mode, stopped, peak| {
            let elapsed = Duration::from_millis(31_420);
            scan_log_line(Path::new("C:\\"), mode, stopped, elapsed, 3_412_345, peak)
        };
        assert_eq!(
            line(ScanMode::Folders, false, Some(412 * 1024 * 1024)),
            "scan: C:\\ done in 31.42 s (walk), 3412345 entries, peak 412 MB"
        );
        assert_eq!(
            line(ScanMode::Index, true, None),
            "scan: C:\\ stopped after 31.42 s (index), 3412345 entries, peak not measured"
        );
    }

    #[test]
    fn each_error_code_has_its_notice() {
        let walk = |error| notice_of(Failure::Walk(error), false);
        assert_eq!(walk(ScanError::RootNotFound), ScanNotice::NotFound);
        assert_eq!(walk(ScanError::RootNotFolder), ScanNotice::NotFound);
        assert_eq!(walk(ScanError::RootDenied), ScanNotice::Denied);
    }

    /// § 6.14 `NetworkUnreachable`: a network path whose root cannot be reached says its server does not answer.
    #[test]
    fn a_network_root_not_found_does_not_answer() {
        let network = |error| notice_of(Failure::Walk(error), true);
        assert_eq!(network(ScanError::RootNotFound), ScanNotice::Unreachable);
        assert_eq!(network(ScanError::RootDenied), ScanNotice::Denied);
    }

    /// § 6.14 and card #250: each way an index read fails has its words; a stop has none (the previous scan stays).
    #[test]
    fn each_index_error_has_its_notice() {
        let index = |error| notice_of(Failure::Index(error), false);
        assert_eq!(index(ElevatedError::Declined), ScanNotice::Declined);
        assert_eq!(
            index(ElevatedError::ScannerMissing),
            ScanNotice::ScannerMissing
        );
        assert_eq!(index(ElevatedError::CallerRejected), ScanNotice::NeedsAdmin);
        assert_eq!(index(ElevatedError::Stopped), ScanNotice::None);
        for error in [
            ElevatedError::LaunchFailed,
            ElevatedError::ScannerFailed,
            ElevatedError::BadHandOver,
            ElevatedError::Unsupported,
        ] {
            assert_eq!(index(error), ScanNotice::IndexFailed, "{error:?}");
        }
    }

    /// § 6.17: «+1.2 GB since last time», «−…» with the true minus when it shrank, nothing when it is the same to the
    /// byte (the notice then says «no difference»).
    #[test]
    fn a_folders_change_in_size_is_signed_and_empty_when_none() {
        let gib = GIB as u64;
        let grown = size_text(1.2 * GIB);
        assert_eq!(
            size_change_text(gib, gib + gib * 6 / 5),
            format!("+{grown}")
        );
        assert_eq!(
            size_change_text(gib + gib * 6 / 5, gib),
            format!("\u{2212}{grown}")
        );
        assert_eq!(size_change_text(gib, gib), "");
        assert_eq!(size_change_text(0, 1), format!("+{}", size_text(1.0)));
    }
}
