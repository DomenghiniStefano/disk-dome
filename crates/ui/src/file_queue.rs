//! The file actions' work queue (`docs/screens.md` § 6.4 point 6, § 6.5 Undo, § 6.13): one job per confirmed action,
//! its items done one by one on a worker thread through a [`FileOps`], each item's outcome sent back for the
//! interface's thread to edit the tree as it arrives (`crate::file_actions`). A job asked to stop ends at its next item;
//! the items it did not reach are reported as stopped and stay where they are. Every action runs with the user's own
//! rights (rule 4): [`SystemFileOps`] is `diskdome_platform::file_ops`, never elevated.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, channel};
use std::thread::JoinHandle;

use diskdome_platform::file_ops::{self, FileError, FileProgress, Recycled};

/// How the actions reach the file system: the system's in the app's own run (`main_window::run`), a fake in the
/// tests, and [`NoFileOps`] everywhere else, so nothing a test or the Kit does ever touches a file.
pub trait FileOps: Send + Sync {
    /// Sends `path` to the Recycle Bin, never deleting it for good (`file_ops::recycle`).
    fn recycle(&self, path: &Path) -> Result<Recycled, FileError>;
    /// Deletes `path` for good, adding the bytes it deleted to `progress.done` (`file_ops::delete_permanently`).
    fn delete_permanently(&self, path: &Path, progress: &FileProgress) -> Result<(), FileError>;
    /// The largest item the Recycle Bin of `path`'s volume takes, in bytes, `None` when it takes nothing (§ 6.4 point
    /// 1): read once per confirmation, then each item's size is compared.
    fn recycle_bin_limit(&self, path: &Path) -> Option<u64>;
    /// Puts a recycled item back where it was (§ 6.5 Undo).
    fn restore(&self, item: &Recycled) -> Result<(), FileError>;
}

/// Windows' file actions, with the user's own rights.
pub struct SystemFileOps;

impl FileOps for SystemFileOps {
    fn recycle(&self, path: &Path) -> Result<Recycled, FileError> {
        file_ops::recycle(path)
    }

    fn delete_permanently(&self, path: &Path, progress: &FileProgress) -> Result<(), FileError> {
        file_ops::delete_permanently(path, progress)
    }

    fn recycle_bin_limit(&self, path: &Path) -> Option<u64> {
        file_ops::recycle_bin_limit(path)
    }

    fn restore(&self, item: &Recycled) -> Result<(), FileError> {
        file_ops::restore_recycled(item)
    }
}

/// File actions that touch nothing: each refuses as a platform without file actions does.
pub struct NoFileOps;

/// What [`NoFileOps`] answers.
const REFUSED: FileError = FileError::Other(0);

impl FileOps for NoFileOps {
    fn recycle(&self, _path: &Path) -> Result<Recycled, FileError> {
        Err(REFUSED)
    }

    fn delete_permanently(&self, _path: &Path, _progress: &FileProgress) -> Result<(), FileError> {
        Err(REFUSED)
    }

    fn recycle_bin_limit(&self, _path: &Path) -> Option<u64> {
        Some(u64::MAX)
    }

    fn restore(&self, _item: &Recycled) -> Result<(), FileError> {
        Err(REFUSED)
    }
}

/// What a job does to each of its items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Recycle,
    Delete,
    /// Puts back from the Recycle Bin what an earlier job sent there (§ 6.5 Undo).
    Restore,
}

/// One item of a job: where it is, its size, and for a restore what the bin recorded of it.
#[derive(Debug, Clone)]
pub struct Task {
    pub path: PathBuf,
    pub bytes: u64,
    pub recycled: Option<Recycled>,
}

/// What became of one item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Recycled(Recycled),
    Deleted,
    Restored,
    Failed(FileError),
}

/// A job on its worker: its progress, shared with the status bar and «Stop», and the outcomes not read yet.
pub struct Running {
    pub progress: Arc<FileProgress>,
    outcomes: Receiver<(usize, Outcome)>,
    worker: JoinHandle<()>,
}

impl Running {
    /// The outcomes sent since the last call, each with its task's place in the job.
    pub fn outcomes(&self) -> Vec<(usize, Outcome)> {
        self.outcomes.try_iter().collect()
    }

    /// The worker has done every task; read before [`Running::outcomes`], so none sent before the end is missed.
    pub fn finished(&self) -> bool {
        self.worker.is_finished()
    }

    /// Asks the job to end at its next item.
    pub fn stop(&self) {
        self.progress.stop.store(true, Ordering::Relaxed);
    }

    /// Waits for the worker to end: after [`Running::stop`], once the item it is doing is done, never in its middle.
    pub fn join(self) {
        if self.worker.join().is_err() {
            eprintln!("file actions: a worker panicked");
        }
    }
}

/// Starts `act` on `tasks`, in their order, on a worker thread through `ops`.
pub fn start(ops: Arc<dyn FileOps>, act: Act, tasks: Vec<Task>) -> Running {
    let progress = Arc::new(FileProgress::default());
    progress
        .total
        .store(tasks.iter().map(|task| task.bytes).sum(), Ordering::Relaxed);
    let (sender, outcomes) = channel();
    let shared = Arc::clone(&progress);
    let worker = std::thread::spawn(move || {
        for (at, task) in tasks.into_iter().enumerate() {
            let outcome = if shared.stop.load(Ordering::Relaxed) {
                Outcome::Failed(FileError::Stopped)
            } else {
                run(&*ops, act, &task, &shared)
            };
            if sender.send((at, outcome)).is_err() {
                eprintln!("file actions: the window went away while a job ran");
                return;
            }
        }
    });
    Running {
        progress,
        outcomes,
        worker,
    }
}

/// `act` on one item; the bytes of an item sent to or brought back from the bin are counted as done once it is there
/// (an item that failed adds nothing), a permanent delete counts its own.
fn run(ops: &dyn FileOps, act: Act, task: &Task, progress: &FileProgress) -> Outcome {
    let outcome = match act {
        Act::Recycle => ops.recycle(&task.path).map(Outcome::Recycled),
        Act::Delete => ops
            .delete_permanently(&task.path, progress)
            .map(|()| Outcome::Deleted),
        Act::Restore => match &task.recycled {
            Some(recycled) => ops.restore(recycled).map(|()| Outcome::Restored),
            None => Err(FileError::NotFound),
        },
    };
    if act != Act::Delete && outcome.is_ok() {
        progress.done.fetch_add(task.bytes, Ordering::Relaxed);
    }
    outcome.unwrap_or_else(Outcome::Failed)
}
