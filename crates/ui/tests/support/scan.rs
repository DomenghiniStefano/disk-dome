//! The main window over a fake PC whose scans read fake drives (`diskdome_ui::scan::Engines`), for the tests of what
//! follows a scan: the sections and Back (`navigation_headless.rs`), the notices (`notices_headless.rs`), the selection
//! (`selection_headless.rs`) and deleting (`delete_headless.rs`), with its selection and small scans shown. A walk finds
//! a small tree at once, unless the test holds the walks (`Walks::hold`) to see the window while one runs; a test can
//! also make the walks fail (`Walks::fail`) or find folders they cannot list (`Walks::set_unreadable`); nothing is
//! read from the disk or written to it.

// Each test file that includes this module uses only part of it.
#![allow(dead_code)]

use std::cell::RefCell;
use std::ops::Deref;
use std::path::{MAIN_SEPARATOR, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use diskdome_core::{ScanProgress, Summary, Tree};
use diskdome_platform::elevated::{ElevatedError, Owner};
use diskdome_platform::volumes::VolumeSpace;
use diskdome_platform::volumes::{Volume, VolumeKind};
use diskdome_scan_fs::{FolderScan, ScanError};
use diskdome_ui::generated::{Drive, DriveScanState, DrivesApi, MainWindow};
use diskdome_ui::{explore, main_window, scan};
use dome_ui_headless::Headless;
use dome_ui_headless::waits::PAST_BASE;
use slint::{ComponentHandle, Model};

use super::gate::Gate;
use super::tree::{add, empty};

pub use super::table::{HEIGHT, WIDTH};

/// What every fake walk counts, which the end notice says (§ 6.11).
pub const FILES: u64 = 3_789_066;
pub const FOLDERS: u64 = 270_761;

pub use diskdome_core::GIB;
/// Each fake drive: 100 GB, 60 used and 40 free.
pub const CAPACITY: u64 = 100 * GIB;
pub const FREE: u64 = 40 * GIB;

/// More polls than a fake scan takes to end.
const POLLS: usize = 200;
/// Longer than any worker of these tests takes on a small tree, on a busy machine.
const WORKER_LIMIT: Duration = Duration::from_secs(10);

/// The gate every fake walk passes before it returns (open unless the test holds it: `hold`, `open`, `reached` are the
/// gate's); and where the walks started and the summaries were saved, for the tests of what a scan reads and leaves.
#[derive(Default)]
pub struct Walks {
    gate: Gate,
    walked: Mutex<Vec<PathBuf>>,
    saved: Mutex<Vec<PathBuf>>,
    finished: Mutex<Vec<PathBuf>>,
    /// The walks from now on find their root unreadable.
    failing: AtomicBool,
    /// The folders each walk from now on says it could not list.
    unreadable: AtomicU64,
}

impl Deref for Walks {
    type Target = Gate;

    fn deref(&self) -> &Gate {
        &self.gate
    }
}

impl Walks {
    /// The roots walked so far, in order.
    pub fn walked(&self) -> Vec<PathBuf> {
        self.walked.lock().expect("the walks' roots").clone()
    }

    /// The roots whose summary was saved so far, in order.
    pub fn saved(&self) -> Vec<PathBuf> {
        self.saved.lock().expect("the summaries' roots").clone()
    }

    /// Makes the walks from now on fail (`on`) as a root the user may not open, or read again.
    pub fn fail(&self, on: bool) {
        self.failing.store(on, Ordering::SeqCst);
    }

    /// Makes each walk from now on say it could not list `folders` folders.
    pub fn set_unreadable(&self, folders: u64) {
        self.unreadable.store(folders, Ordering::SeqCst);
    }

    /// The roots whose scan's worker has ended, past the point where it saves a summary or not, in order.
    pub fn finished(&self) -> Vec<PathBuf> {
        self.finished.lock().expect("the workers' ends").clone()
    }
}

/// A drive's root as this OS writes it: `C:\` on Windows, `C:/` elsewhere.
pub fn root_of(drive: &str) -> String {
    format!("{drive}{MAIN_SEPARATOR}")
}

/// What a walk of `root` finds: «Users», a folder holding a 2 GB file, and the 1 GB «pagefile.sys» beside it; sorted
/// by size, the table's rows are the root, «Users» (closed) and «pagefile.sys».
pub fn found(root: &str) -> Tree {
    let mut tree = empty();
    let top = add(&mut tree, root, 0, 0, true);
    let users = add(&mut tree, "Users", top, 0, true);
    add(&mut tree, "photo.jpg", users, 2 * GIB, false);
    add(&mut tree, "pagefile.sys", top, GIB, false);
    tree.finish(top);
    tree
}

/// What a walk of `root` finds on a drive holding Windows: «Windows», with a 1 GB «explorer.exe», and «Users», with a
/// 2 GB «photo.jpg». Of C:\ on Windows, «Windows» is the PC's own Windows folder (`FOLDERID_Windows`, read, never
/// touched), a system place however its items are marked.
pub fn found_with_windows(root: &str) -> Tree {
    let mut tree = empty();
    let top = add(&mut tree, root, 0, 0, true);
    let windows = add(&mut tree, "Windows", top, 0, true);
    add(&mut tree, "explorer.exe", windows, GIB, false);
    let users = add(&mut tree, "Users", top, 0, true);
    add(&mut tree, "photo.jpg", users, 2 * GIB, false);
    tree.finish(top);
    tree
}

/// The entries of [`found_with_windows`]' tree, and the rows of its table, sorted by size: the root, «Users», «Windows».
pub const WINDOWS: u32 = 1;
pub const WINDOWS_USERS: u32 = 3;
pub const WINDOWS_ROW: i32 = 2;

/// The table's rows of a walk's tree, from the top.
pub const ROOT_ROW: i32 = 0;
pub const USERS_ROW: i32 = 1;
pub const PAGEFILE_ROW: i32 = 2;

/// The window's scans: the folder walk only (the drive's index is offered only from a protected folder), over the gate.
fn engines(walks: Arc<Walks>, found: fn(&str) -> Tree) -> scan::Engines {
    let saves = walks.clone();
    scan::Engines {
        walk: Arc::new(move |root: &Path, progress: &ScanProgress| {
            walks
                .walked
                .lock()
                .expect("the walks' roots")
                .push(root.to_path_buf());
            WORKER_END.set(Some(WorkerEnd {
                walks: walks.clone(),
                root: root.to_path_buf(),
            }));
            progress.add(FILES, FOLDERS, CAPACITY - FREE);
            walks.pass(|| progress.stop_requested());
            if walks.failing.load(Ordering::SeqCst) {
                return Err(ScanError::RootDenied);
            }
            Ok::<_, ScanError>(FolderScan {
                tree: found(&root.display().to_string()),
                stopped: progress.stop_requested(),
                unreadable: walks.unreadable.load(Ordering::SeqCst),
            })
        }),
        index: Arc::new(|_: char, _: Option<Owner>, _: &ScanProgress| {
            Err::<Tree, _>(ElevatedError::Unsupported)
        }),
        index_offered: false,
        // A test writes nothing into the user's folders: it only hears where a summary would go.
        save: Arc::new(move |root: &Path, _: &Summary| {
            saves
                .saved
                .lock()
                .expect("the summaries' roots")
                .push(root.to_path_buf());
        }),
    }
}

/// Two fixed NTFS drives, C: and D:, each `CAPACITY` with `FREE` left.
fn two_drives() -> Vec<Volume> {
    let space = VolumeSpace {
        capacity: CAPACITY,
        free: FREE,
        free_to_user: FREE,
    };
    ["C:", "D:"]
        .into_iter()
        .map(|name| Volume {
            kind: VolumeKind::Fixed,
            name: name.to_owned(),
            label: String::new(),
            file_system: "NTFS".to_owned(),
            space: Some(space),
            system: name == "C:",
        })
        .collect()
}

/// The main window in English over C: and D:, C:'s tab current and nothing scanned, and the gate of its walks.
pub fn open_main() -> (Headless, MainWindow, Arc<Walks>) {
    open_main_with(found)
}

/// [`open_main`] with every walk finding the tree `found` builds for the root it reads.
pub fn open_main_with(found: fn(&str) -> Tree) -> (Headless, MainWindow, Arc<Walks>) {
    let walks = Arc::new(Walks::default());
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("the headless platform");
    let window = MainWindow::new().expect("the main window");
    slint::select_bundled_translation("en").expect("English is the source");
    main_window::install_with(&window, engines(walks.clone(), found));
    main_window::show_volumes(&window, &two_drives());
    window.show().expect("shown");
    headless.wait(PAST_BASE);
    (headless, window, walks)
}

/// The tab at `at` (0 for C:).
pub fn tab(window: &MainWindow, at: usize) -> Drive {
    window
        .global::<DrivesApi>()
        .get_tabs()
        .row_data(at)
        .expect("the drive's tab")
}

/// Lets the polls run until `done` holds: at least `POLLS` of them, and for `WORKER_LIMIT` of real time. A worker
/// thread (the File list's) runs on the real clock: 200 polls of the simulated one pass in a few milliseconds, often
/// before the system has run it at all.
pub fn wait_until(headless: &mut Headless, done: impl Fn() -> bool) {
    let started = Instant::now();
    let mut polls = 0;
    while polls < POLLS || started.elapsed() < WORKER_LIMIT {
        if done() {
            return;
        }
        headless.wait(scan::POLL);
        polls += 1;
        // The core goes to a worker ready to run, instead of the next poll.
        std::thread::yield_now();
    }
    assert!(
        done(),
        "it happened within {POLLS} polls and {WORKER_LIMIT:?}"
    );
}

/// Waits for `done` while the event loop does not run (a worker's result is left where the poll would take it).
pub fn wait_on_workers(done: impl Fn() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(
            started.elapsed() < WORKER_LIMIT,
            "it happened within {WORKER_LIMIT:?}"
        );
        std::thread::yield_now();
    }
}

/// «Scan» on the tab at `at`, and its walk read to its end.
pub fn scan_to_the_end(headless: &mut Headless, window: &MainWindow, at: usize) {
    window
        .global::<DrivesApi>()
        .invoke_scan_requested(tab(window, at));
    wait_until(headless, || {
        tab(window, at).state == DriveScanState::Scanned
    });
    headless.wait(PAST_BASE);
}

/// Selects `entries` in the Explore of `drive`, and lets the bar and the verbs' states follow.
pub fn select(headless: &mut Headless, window: &MainWindow, drive: &str, entries: &[u32]) {
    explore::select(window, drive, entries);
    headless.settle();
}

/// Shows on `drive` a scan of one file per size in `sizes` at its root, `file0.txt` and on, and returns them.
pub fn show_files(
    headless: &mut Headless,
    window: &MainWindow,
    drive: &str,
    sizes: &[u64],
) -> Vec<u32> {
    let mut tree = empty();
    let root = add(&mut tree, "C:\\", 0, 0, true);
    let files = sizes
        .iter()
        .enumerate()
        .map(|(at, &size)| add(&mut tree, &format!("file{at}.txt"), root, size, false))
        .collect();
    tree.finish(root);
    explore::show(window, drive, Arc::new(RwLock::new(tree)), None);
    headless.settle();
    files
}

thread_local! {
    // The scan's worker thread that called the walk: its end is heard when the thread ends, after its save point.
    static WORKER_END: RefCell<Option<WorkerEnd>> = const { RefCell::new(None) };
}

/// Writes a walk's root into `Walks::finished` as its worker thread ends: the scan's worker saves its summary, or
/// does not, after the walk returns and before the thread ends, so a test that waits for it knows whether one was saved.
struct WorkerEnd {
    walks: Arc<Walks>,
    root: PathBuf,
}

impl Drop for WorkerEnd {
    fn drop(&mut self) {
        if let Ok(mut finished) = self.walks.finished.lock() {
            finished.push(self.root.clone());
        }
    }
}
