//! The file actions' work queue (`docs/screens.md` § 6.4 point 6, § 6.5, § 6.13): one job per confirmed action, its
//! items done one by one on a worker thread through a [`FileOps`], each item's outcome sent back for the interface's
//! thread to edit the tree as it arrives (`crate::file_actions`). A job asked to stop ends at its next item; the items it
//! did not reach are reported as stopped and stay where they are. Every action runs with the user's own rights (rule
//! 4): [`SystemFileOps`] is `diskdome_platform::file_ops`, never elevated.
//!
//! Rule 3 for a move ([`move_one`]): on one volume it is a rename; to another volume each item is copied whole to a free
//! place, the copy checked against the original by its bytes, and only then is the original deleted; a copy that fails
//! or does not match is removed (only what this copy made) and the original stays untouched. «Replace» sends the
//! existing item to the Recycle Bin through [`FileOps::recycle`], as Delete does, never the moved item's own folder and
//! never an item the bin cannot take whole, and puts it back when the move fails. A merge never goes into the item
//! itself. Nothing is written over.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, channel};
use std::thread::JoinHandle;

use diskdome_platform::file_ops::{
    self, Conflict, CopyFailed, Existing, FileError, FileProgress, Moved, Recycled,
};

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
    /// Renames `path` in its folder, never over another item: its new path (`file_ops::rename`).
    fn rename(&self, path: &Path, name: &str) -> Result<PathBuf, FileError>;
    /// Whether `a` and `b` are on one volume, where a move is a rename (`file_ops::same_volume`).
    fn same_volume(&self, a: &Path, b: &Path) -> bool;
    /// The item of `from`'s name already in the folder `into`, if any; a place that cannot be read is an error
    /// (`file_ops::existing_at`).
    fn existing(&self, from: &Path, into: &Path) -> Result<Option<Existing>, FileError>;
    /// Whether «Replace» may recycle `existing` for `from`: never the moved item or a folder holding it
    /// (`file_ops::check_replace`).
    fn check_replace(&self, from: &Path, existing: &Path) -> Result<(), FileError>;
    /// Whether the folder `from` may be merged into `existing`: never into itself or inside it
    /// (`file_ops::check_merge`).
    fn check_merge(&self, from: &Path, existing: &Path) -> Result<(), FileError>;
    /// Where the item at `path` really is, links and short names resolved (`file_ops::real_path`): what a system place
    /// is recognised by (§ 6.13). `None` when it cannot be read, and in the fakes, whose paths are their only names.
    fn real_path(&self, _path: &Path) -> Option<PathBuf> {
        None
    }
    /// Whether `path` is a folder items can be moved into.
    fn is_folder(&self, path: &Path) -> bool;
    /// The bytes this user may still write on `path`'s volume; `None` when Windows cannot say.
    fn free_space(&self, path: &Path) -> Option<u64>;
    /// Moves `from` into `into` on one volume: a rename, nothing copied or deleted (`file_ops::move_item`).
    fn move_within(
        &self,
        from: &Path,
        into: &Path,
        conflict: Conflict,
        progress: &FileProgress,
    ) -> Result<Moved, FileError>;
    /// Copies `from` to the free place `target`, the original untouched; a failure says whether it made the target
    /// (`file_ops::copy_to`).
    fn copy_to(
        &self,
        from: &Path,
        target: &Path,
        progress: &FileProgress,
    ) -> Result<(), CopyFailed>;
    /// Copies the folder `from` into the folder of its name in `into`, item by item, nothing written over
    /// (`file_ops::copy_item` with `Merge`).
    fn copy_merged(
        &self,
        from: &Path,
        into: &Path,
        progress: &FileProgress,
    ) -> Result<Moved, FileError>;
    /// The place «Keep both» gives `from` in `into` (`file_ops::numbered_place`).
    fn numbered_place(&self, from: &Path, into: &Path) -> Result<PathBuf, FileError>;
    /// The bytes of the files at `path` (`file_ops::bytes_of`).
    fn bytes_of(&self, path: &Path) -> Result<u64, FileError>;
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

    fn rename(&self, path: &Path, name: &str) -> Result<PathBuf, FileError> {
        file_ops::rename(path, name)
    }

    fn same_volume(&self, a: &Path, b: &Path) -> bool {
        file_ops::same_volume(a, b)
    }

    fn existing(&self, from: &Path, into: &Path) -> Result<Option<Existing>, FileError> {
        file_ops::existing_at(from, into)
    }

    fn check_replace(&self, from: &Path, existing: &Path) -> Result<(), FileError> {
        file_ops::check_replace(from, existing)
    }

    fn check_merge(&self, from: &Path, existing: &Path) -> Result<(), FileError> {
        file_ops::check_merge(from, existing)
    }

    fn real_path(&self, path: &Path) -> Option<PathBuf> {
        file_ops::real_path(path)
    }

    fn is_folder(&self, path: &Path) -> bool {
        path.is_dir()
    }

    fn free_space(&self, path: &Path) -> Option<u64> {
        diskdome_platform::volumes::volume_space(&path.display().to_string())
            .map(|space| space.free_to_user)
    }

    fn move_within(
        &self,
        from: &Path,
        into: &Path,
        conflict: Conflict,
        progress: &FileProgress,
    ) -> Result<Moved, FileError> {
        file_ops::move_item(from, into, conflict, progress)
    }

    fn copy_to(
        &self,
        from: &Path,
        target: &Path,
        progress: &FileProgress,
    ) -> Result<(), CopyFailed> {
        file_ops::copy_to(from, target, progress)
    }

    fn copy_merged(
        &self,
        from: &Path,
        into: &Path,
        progress: &FileProgress,
    ) -> Result<Moved, FileError> {
        file_ops::copy_item(from, into, Conflict::Merge, progress)
    }

    fn numbered_place(&self, from: &Path, into: &Path) -> Result<PathBuf, FileError> {
        file_ops::numbered_place(from, into)
    }

    fn bytes_of(&self, path: &Path) -> Result<u64, FileError> {
        file_ops::bytes_of(path)
    }
}

/// File actions that touch nothing: each refuses as a platform without file actions does.
pub struct NoFileOps;

/// What [`NoFileOps`] answers, and what a task without its destination fails with.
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

    fn rename(&self, _path: &Path, _name: &str) -> Result<PathBuf, FileError> {
        Err(REFUSED)
    }

    fn same_volume(&self, _a: &Path, _b: &Path) -> bool {
        false
    }

    fn existing(&self, _from: &Path, _into: &Path) -> Result<Option<Existing>, FileError> {
        Err(REFUSED)
    }

    fn check_replace(&self, _from: &Path, _existing: &Path) -> Result<(), FileError> {
        Err(REFUSED)
    }

    fn check_merge(&self, _from: &Path, _existing: &Path) -> Result<(), FileError> {
        Err(REFUSED)
    }

    fn is_folder(&self, _path: &Path) -> bool {
        false
    }

    fn free_space(&self, _path: &Path) -> Option<u64> {
        None
    }

    fn move_within(
        &self,
        _from: &Path,
        _into: &Path,
        _conflict: Conflict,
        _progress: &FileProgress,
    ) -> Result<Moved, FileError> {
        Err(REFUSED)
    }

    fn copy_to(
        &self,
        _from: &Path,
        _target: &Path,
        _progress: &FileProgress,
    ) -> Result<(), CopyFailed> {
        Err(CopyFailed {
            error: REFUSED,
            made: false,
        })
    }

    fn copy_merged(
        &self,
        _from: &Path,
        _into: &Path,
        _progress: &FileProgress,
    ) -> Result<Moved, FileError> {
        Err(REFUSED)
    }

    fn numbered_place(&self, _from: &Path, _into: &Path) -> Result<PathBuf, FileError> {
        Err(REFUSED)
    }

    fn bytes_of(&self, _path: &Path) -> Result<u64, FileError> {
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
    /// F2 (§ 6.5 Rename): one item, a new name.
    Rename,
    /// Undo of a rename: the old name back.
    RenameBack,
    /// Move to… (§ 6.5).
    Move,
    /// Undo of a move: each item back into the folder it left.
    MoveBack,
}

/// Where an item goes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum To {
    /// It stays where it is: the Recycle Bin, a permanent delete, a restore.
    #[default]
    Here,
    /// A new name in its folder.
    Name(String),
    /// Into `folder`, a conflict there settled by `choice`: `Skip` leaves the item where it is when the place is taken
    /// (what an Undo needs: § 6.5 «When the files changed in the meantime, Undo does nothing and says why»).
    Folder { folder: PathBuf, choice: Conflict },
}

/// One item of a job: where it is, its size, where it goes, and for a restore what the bin recorded of it (for an Undo
/// of a move, the item «Replace» sent to the bin, put back once this one has left its place).
#[derive(Debug, Clone)]
pub struct Task {
    pub path: PathBuf,
    pub bytes: u64,
    pub recycled: Option<Recycled>,
    pub to: To,
}

/// What became of one item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Recycled(Recycled),
    Deleted,
    Restored,
    /// Renamed: its new path.
    Renamed(PathBuf),
    /// Moved: its new path, the existing item «Replace» sent to the bin, whether a folder's content went into the
    /// folder of its name there (Merge) and the items inside it kept both on the way (old path, new path), and for a move
    /// back the item «Replace» had recycled that could not come out of the bin, with why.
    Moved {
        path: PathBuf,
        replaced: Option<Recycled>,
        merged: bool,
        kept_both: Vec<(PathBuf, PathBuf)>,
        not_restored: Option<(Recycled, FileError)>,
    },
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

/// `act` on one item; the bytes of an item sent to or brought back from the bin, or renamed, are counted as done once
/// it is there (an item that failed adds nothing), a permanent delete and a move count their own.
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
        Act::Rename | Act::RenameBack => match &task.to {
            To::Name(name) => ops.rename(&task.path, name).map(Outcome::Renamed),
            To::Here | To::Folder { .. } => Err(REFUSED),
        },
        Act::Move | Act::MoveBack => match &task.to {
            To::Folder { folder, choice } => move_one(ops, task, folder, *choice, progress),
            To::Here | To::Name(_) => Err(REFUSED),
        },
    };
    let counts_its_own = matches!(act, Act::Delete | Act::Move | Act::MoveBack);
    if !counts_its_own && outcome.is_ok() {
        progress.done.fetch_add(task.bytes, Ordering::Relaxed);
    }
    outcome.unwrap_or_else(Outcome::Failed)
}

/// `task`'s item moved into the folder `into` (the module's rule 3). `Skip` fails on a taken place, touching nothing;
/// «Replace» recycles the existing item first ([`recycle_existing`]) and puts it back when the move fails (when it
/// cannot, [`FileError::AfterReplace`] says it is in the bin); `Merge` of two folders puts the content into the existing
/// one, never into the item itself. A task's `recycled` (an Undo of a move with «Replace») comes back from the bin once
/// the item has left its place; when it cannot, the outcome says so.
fn move_one(
    ops: &dyn FileOps,
    task: &Task,
    into: &Path,
    choice: Conflict,
    progress: &FileProgress,
) -> Result<Outcome, FileError> {
    let from = task.path.as_path();
    let existing = ops.existing(from, into)?;
    if existing.is_some() && choice == Conflict::Skip {
        return Err(FileError::Changed);
    }
    let mut replaced = None;
    if let (Some(found), Conflict::Replace) = (&existing, choice) {
        replaced = Some(recycle_existing(ops, from, found)?);
    }
    let merge_into = existing
        .as_ref()
        .filter(|found| choice == Conflict::Merge && found.folder)
        .map(|found| found.path.clone());
    if let Some(existing) = &merge_into {
        ops.check_merge(from, existing)?;
    }
    let moved = if ops.same_volume(from, into) {
        // The place is free, or Merge is asked: «Keep both» never writes over what may have taken it meanwhile.
        let conflict = if merge_into.is_some() {
            Conflict::Merge
        } else {
            Conflict::KeepBoth
        };
        ops.move_within(from, into, conflict, progress)
            .map(|moved| {
                progress.done.fetch_add(task.bytes, Ordering::Relaxed);
                (moved.path, moved.kept_both)
            })
    } else if let Some(existing) = &merge_into {
        across_merged(ops, from, into, existing, progress)
    } else {
        // A place still taken (not recycled by «Replace») is kept both: the next free numbered name.
        let target = if existing.is_some() && replaced.is_none() {
            ops.numbered_place(from, into)
        } else {
            from.file_name()
                .map(|name| into.join(name))
                .ok_or(FileError::NotFound)
        };
        target
            .and_then(|target| across(ops, from, &target, progress))
            .map(|path| (path, Vec::new()))
    };
    match moved {
        Ok((path, kept_both)) => {
            let not_restored = task
                .recycled
                .as_ref()
                .and_then(|back| ops.restore(back).err().map(|error| (back.clone(), error)));
            Ok(Outcome::Moved {
                path,
                replaced,
                merged: merge_into.is_some(),
                kept_both,
                not_restored,
            })
        }
        Err(cause) => Err(match replaced {
            None => cause,
            Some(replaced) => match ops.restore(&replaced) {
                Ok(()) => cause,
                Err(_) => FileError::AfterReplace {
                    cause: Box::new(cause),
                    replaced,
                },
            },
        }),
    }
}

/// «Replace»'s first step: the existing item to the Recycle Bin, as Delete sends it. Never the moved item or a folder
/// holding it, never an item the bin cannot take whole (Delete's own check, § 6.4 point 1, so Windows never offers to
/// delete it for good). Its failure is its own ([`FileError::NotReplaced`]): the moved item stays untouched.
fn recycle_existing(
    ops: &dyn FileOps,
    from: &Path,
    found: &Existing,
) -> Result<Recycled, FileError> {
    let not_replaced = |cause| FileError::NotReplaced {
        cause: Box::new(cause),
    };
    ops.check_replace(from, &found.path).map_err(not_replaced)?;
    let bytes = ops.bytes_of(&found.path).map_err(not_replaced)?;
    if !ops
        .recycle_bin_limit(&found.path)
        .is_some_and(|limit| bytes <= limit)
    {
        return Err(not_replaced(FileError::TooLargeForBin));
    }
    ops.recycle(&found.path).map_err(not_replaced)
}

/// `from` to the free place `target` on another volume: copied whole, the copy checked against the original by its
/// bytes, and only then the original deleted. A copy that fails or does not match is removed when this copy made it;
/// the original stays.
fn across(
    ops: &dyn FileOps,
    from: &Path,
    target: &Path,
    progress: &FileProgress,
) -> Result<PathBuf, FileError> {
    // The removals are not this job's progress: the bar counts the copy.
    let aside = FileProgress::default();
    if let Err(failed) = ops.copy_to(from, target, progress) {
        // Only what this copy made is removed: a place it found taken, or could not read, is someone else's.
        if failed.made {
            remove_copy(ops, target, &aside);
        }
        return Err(failed.error);
    }
    // The copy read first, the original last: the closest to its delete. A size that cannot be read leaves the copy
    // unchecked, a different one says the files changed; either way the copy goes and the original stays.
    let (copied, wanted) = (ops.bytes_of(target), ops.bytes_of(from));
    let checked = match (copied, wanted) {
        (Ok(copied), Ok(wanted)) if copied == wanted => Ok(()),
        (Ok(_), Ok(_)) => Err(FileError::Changed),
        (Err(_), _) | (_, Err(_)) => Err(FileError::Unchecked),
    };
    if let Err(error) = checked {
        remove_copy(ops, target, &aside);
        return Err(error);
    }
    // Accepted: a file written into the original between this check and its delete goes with it, as in File Explorer.
    ops.delete_permanently(from, &aside)?;
    Ok(target.to_path_buf())
}

/// The folder `from` merged into `existing`, its folder of the same name in `into` on another volume: copied item by
/// item (a name taken there is kept both), checked by the bytes `existing` gained, then the original deleted. A copy
/// that fails or does not match leaves the original; what it copied stays inside `existing`, mixed with what was
/// there, so it is never removed (nothing of the user's is deleted to clean up). The items kept both come back with
/// their new paths.
fn across_merged(
    ops: &dyn FileOps,
    from: &Path,
    into: &Path,
    existing: &Path,
    progress: &FileProgress,
) -> Result<(PathBuf, Vec<(PathBuf, PathBuf)>), FileError> {
    let before = ops.bytes_of(existing)?;
    let merged = ops.copy_merged(from, into, progress)?;
    let after = ops.bytes_of(&merged.path)?;
    let wanted = ops.bytes_of(from)?;
    if after.checked_sub(before) != Some(wanted) {
        return Err(FileError::Changed);
    }
    ops.delete_permanently(from, &FileProgress::default())?;
    Ok((merged.path, merged.kept_both))
}

/// Removes the copy this move made at `target`; one that stays is said in the log.
fn remove_copy(ops: &dyn FileOps, target: &Path, aside: &FileProgress) {
    if let Err(error) = ops.delete_permanently(target, aside) {
        eprintln!(
            "file actions: the copy left at {} could not be removed: {error:?}",
            target.display()
        );
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    use diskdome_platform::file_ops::{
        Conflict, CopyFailed, Existing, FileError, FileProgress, Moved, Recycled,
    };

    use super::{Act, FileOps, Outcome, Task, To, run};

    /// What a fake copy does.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    enum Copying {
        #[default]
        Whole,
        /// Fails half way, leaving half the bytes at the target.
        FailsHalfWay,
        /// Ends with fewer bytes than the original (a file that changed meanwhile).
        Short,
        /// Reports success with one byte more than the original brought (a file written into the destination
        /// meanwhile): no error, and more there than before, only not what the original holds.
        Grown,
        /// Meets an item someone made at the target meanwhile, after the look for conflicts: refused there, nothing
        /// made.
        TakenMeanwhile,
        /// Copies whole, but no size can be read back (a destination that refuses reading what is written there).
        Unreadable,
    }

    /// The bytes of the item someone makes at the target meanwhile.
    const THEIRS: u64 = 7;

    /// A file system in memory: each item's path and bytes (a folder holds nothing of its own here), its volume the
    /// path's first part, and every call written down.
    #[derive(Default)]
    struct FakeDisk {
        items: Mutex<BTreeMap<PathBuf, (u64, bool)>>,
        bin: Mutex<Vec<(PathBuf, (u64, bool))>>,
        heard: Mutex<Vec<String>>,
        copying: Copying,
        /// The largest item the bin takes; `None`: the default, any size.
        bin_limit: Option<u64>,
        /// What the bin answers instead of taking an item.
        bin_refuses: Option<FileError>,
        /// The file system's ids tell nothing: no merge can be told apart from a merge into the item itself.
        cannot_tell: bool,
    }

    impl FakeDisk {
        fn with(items: &[(&str, u64)], copying: Copying) -> Self {
            let disk = Self {
                copying,
                ..Self::default()
            };
            for &(path, bytes) in items {
                disk.put(Path::new(path), bytes, false);
            }
            disk
        }

        fn put(&self, path: &Path, bytes: u64, folder: bool) {
            self.items
                .lock()
                .expect("the items")
                .insert(path.to_path_buf(), (bytes, folder));
        }

        fn bytes(&self, path: &str) -> Option<u64> {
            self.items
                .lock()
                .expect("the items")
                .get(Path::new(path))
                .map(|&(bytes, _)| bytes)
        }

        fn hear(&self, call: String) {
            self.heard.lock().expect("the calls").push(call);
        }

        fn heard(&self) -> Vec<String> {
            self.heard.lock().expect("the calls").clone()
        }

        fn volume(path: &Path) -> Option<std::path::Component<'_>> {
            path.components().next()
        }
    }

    impl FileOps for FakeDisk {
        fn recycle(&self, path: &Path) -> Result<Recycled, FileError> {
            self.hear(format!("recycle {}", path.display()));
            if let Some(error) = &self.bin_refuses {
                // Windows deleted it for good instead (its own warning answered «Yes»).
                self.items.lock().expect("the items").remove(path);
                return Err(error.clone());
            }
            let item = self
                .items
                .lock()
                .expect("the items")
                .remove(path)
                .ok_or(FileError::NotFound)?;
            self.bin
                .lock()
                .expect("the bin")
                .push((path.to_path_buf(), item));
            Ok(Recycled {
                original: path.to_path_buf(),
                deleted_at: 0,
            })
        }

        fn delete_permanently(&self, path: &Path, _: &FileProgress) -> Result<(), FileError> {
            self.hear(format!("delete {}", path.display()));
            self.items
                .lock()
                .expect("the items")
                .remove(path)
                .map(|_| ())
                .ok_or(FileError::NotFound)
        }

        fn recycle_bin_limit(&self, _: &Path) -> Option<u64> {
            Some(self.bin_limit.unwrap_or(u64::MAX))
        }

        fn restore(&self, item: &Recycled) -> Result<(), FileError> {
            self.hear(format!("restore {}", item.original.display()));
            let mut bin = self.bin.lock().expect("the bin");
            let at = bin
                .iter()
                .position(|(path, _)| *path == item.original)
                .ok_or(FileError::NotFound)?;
            let (path, (bytes, folder)) = bin.remove(at);
            self.put(&path, bytes, folder);
            Ok(())
        }

        fn rename(&self, path: &Path, name: &str) -> Result<PathBuf, FileError> {
            let target = path.with_file_name(name);
            let item = self
                .items
                .lock()
                .expect("the items")
                .remove(path)
                .ok_or(FileError::NotFound)?;
            self.put(&target, item.0, item.1);
            Ok(target)
        }

        fn same_volume(&self, a: &Path, b: &Path) -> bool {
            Self::volume(a) == Self::volume(b)
        }

        fn existing(&self, from: &Path, into: &Path) -> Result<Option<Existing>, FileError> {
            let path = into.join(from.file_name().ok_or(FileError::NotFound)?);
            let found = self.items.lock().expect("the items").get(&path).copied();
            Ok(found.map(|(size, folder)| Existing {
                path,
                folder,
                size,
                modified: 0,
                attributes: 0,
            }))
        }

        /// By spelling: the fake has no other names.
        fn check_replace(&self, from: &Path, existing: &Path) -> Result<(), FileError> {
            if from.starts_with(existing) {
                return Err(FileError::IntoItself);
            }
            Ok(())
        }

        fn check_merge(&self, from: &Path, existing: &Path) -> Result<(), FileError> {
            if self.cannot_tell {
                return Err(FileError::CannotTell);
            }
            if existing.starts_with(from) {
                return Err(FileError::IntoItself);
            }
            Ok(())
        }

        fn is_folder(&self, _: &Path) -> bool {
            true
        }

        fn free_space(&self, _: &Path) -> Option<u64> {
            Some(u64::MAX)
        }

        fn move_within(
            &self,
            from: &Path,
            into: &Path,
            _: Conflict,
            _: &FileProgress,
        ) -> Result<Moved, FileError> {
            self.hear(format!("move {} into {}", from.display(), into.display()));
            let name = from.file_name().ok_or(FileError::NotFound)?;
            let target = self.rename(from, &name.to_string_lossy())?;
            let path = into.join(target.file_name().ok_or(FileError::NotFound)?);
            let item = self
                .items
                .lock()
                .expect("the items")
                .remove(&target)
                .ok_or(FileError::NotFound)?;
            self.put(&path, item.0, item.1);
            Ok(Moved {
                path,
                replaced: None,
                kept_both: Vec::new(),
            })
        }

        fn copy_to(&self, from: &Path, target: &Path, _: &FileProgress) -> Result<(), CopyFailed> {
            self.hear(format!("copy {} to {}", from.display(), target.display()));
            let failed = |error, made| CopyFailed { error, made };
            let found = self.items.lock().expect("the items").get(from).copied();
            let (bytes, folder) = found.ok_or_else(|| failed(FileError::NotFound, false))?;
            if self.items.lock().expect("the items").contains_key(target) {
                return Err(failed(FileError::NameTaken, false));
            }
            match self.copying {
                Copying::Whole | Copying::Unreadable => self.put(target, bytes, folder),
                Copying::Short => self.put(target, bytes / 2, folder),
                Copying::Grown => self.put(target, bytes + 1, folder),
                Copying::FailsHalfWay => {
                    self.put(target, bytes / 2, true);
                    let error = FileError::NoSpace {
                        free: 0,
                        need: bytes,
                    };
                    return Err(failed(error, true));
                }
                Copying::TakenMeanwhile => {
                    self.put(target, THEIRS, true);
                    return Err(failed(FileError::AccessDenied, false));
                }
            }
            Ok(())
        }

        /// The folder `from` copied into the folder of its name in `into`: that folder gains its bytes (half of them
        /// when the copy comes out `Short`).
        fn copy_merged(
            &self,
            from: &Path,
            into: &Path,
            _: &FileProgress,
        ) -> Result<Moved, FileError> {
            self.hear(format!("merge {} into {}", from.display(), into.display()));
            let existing = into.join(from.file_name().ok_or(FileError::NotFound)?);
            let mut items = self.items.lock().expect("the items");
            let bytes = items
                .get(from)
                .map(|&(bytes, _)| bytes)
                .ok_or(FileError::NotFound)?;
            let gained = match self.copying {
                Copying::Short => bytes / 2,
                Copying::Grown => bytes + 1,
                Copying::Whole
                | Copying::FailsHalfWay
                | Copying::TakenMeanwhile
                | Copying::Unreadable => bytes,
            };
            let there = items.get_mut(&existing).ok_or(FileError::NotFound)?;
            there.0 += gained;
            Ok(Moved {
                path: existing,
                replaced: None,
                kept_both: Vec::new(),
            })
        }

        fn numbered_place(&self, from: &Path, into: &Path) -> Result<PathBuf, FileError> {
            let stem = from
                .file_stem()
                .ok_or(FileError::NotFound)?
                .to_string_lossy();
            let extension = from
                .extension()
                .map(|extension| format!(".{}", extension.to_string_lossy()))
                .unwrap_or_default();
            Ok(into.join(format!("{stem} (2){extension}")))
        }

        fn bytes_of(&self, path: &Path) -> Result<u64, FileError> {
            if matches!(self.copying, Copying::Unreadable) {
                return Err(FileError::AccessDenied);
            }
            self.items
                .lock()
                .expect("the items")
                .get(path)
                .map(|&(bytes, _)| bytes)
                .ok_or(FileError::NotFound)
        }
    }

    /// `path` moved into `folder` with `choice`.
    fn move_task(path: &str, folder: &str, choice: Conflict) -> Task {
        Task {
            path: PathBuf::from(path),
            bytes: 0,
            recycled: None,
            to: To::Folder {
                folder: PathBuf::from(folder),
                choice,
            },
        }
    }

    const FROM: &str = "C:/work/a.txt";
    const INTO: &str = "D:/archive";
    const MOVED: &str = "D:/archive/a.txt";

    /// § 6.5, rule 3: to another drive the original goes only once the whole copy is there and matches it.
    #[test]
    fn a_move_to_another_drive_deletes_the_original_only_after_a_whole_copy() {
        let disk = FakeDisk::with(&[(FROM, 10)], Copying::Whole);
        let outcome = run(
            &disk,
            Act::Move,
            &move_task(FROM, INTO, Conflict::KeepBoth),
            &FileProgress::default(),
        );
        assert_eq!(
            outcome,
            Outcome::Moved {
                path: PathBuf::from(MOVED),
                replaced: None,
                merged: false,
                kept_both: Vec::new(),
                not_restored: None
            }
        );
        assert_eq!(disk.bytes(MOVED), Some(10));
        assert_eq!(disk.bytes(FROM), None);
        // The target as the move joins it (a separator of this OS between the folder and the name).
        let target = Path::new(INTO).join("a.txt");
        assert_eq!(
            disk.heard(),
            [
                format!("copy {FROM} to {}", target.display()),
                format!("delete {FROM}")
            ]
        );
    }

    /// A copy that fails half way is removed, and the original is never touched.
    #[test]
    fn a_failed_copy_leaves_the_original_and_removes_what_it_copied() {
        let disk = FakeDisk::with(&[(FROM, 10)], Copying::FailsHalfWay);
        let outcome = run(
            &disk,
            Act::Move,
            &move_task(FROM, INTO, Conflict::KeepBoth),
            &FileProgress::default(),
        );
        assert!(
            matches!(outcome, Outcome::Failed(FileError::NoSpace { .. })),
            "{outcome:?}"
        );
        assert_eq!(disk.bytes(FROM), Some(10), "the original stays");
        assert_eq!(disk.bytes(MOVED), None, "the partial copy is gone");
    }

    /// A copy whose bytes do not match the original (it changed meanwhile) is removed, and the original kept.
    #[test]
    fn a_copy_that_does_not_match_is_removed_and_the_original_kept() {
        let disk = FakeDisk::with(&[(FROM, 10)], Copying::Short);
        let outcome = run(
            &disk,
            Act::Move,
            &move_task(FROM, INTO, Conflict::KeepBoth),
            &FileProgress::default(),
        );
        assert_eq!(outcome, Outcome::Failed(FileError::Changed));
        assert_eq!(disk.bytes(FROM), Some(10));
        assert_eq!(disk.bytes(MOVED), None);
        assert!(!disk.heard().contains(&format!("delete {FROM}")));
    }

    /// A copy whose size cannot be read back cannot be checked: it is removed and the original kept, the failure said
    /// as unchecked, not as files that changed.
    #[test]
    fn a_copy_that_cannot_be_checked_is_removed_and_the_original_kept() {
        let disk = FakeDisk::with(&[(FROM, 10)], Copying::Unreadable);
        let outcome = run(
            &disk,
            Act::Move,
            &move_task(FROM, INTO, Conflict::KeepBoth),
            &FileProgress::default(),
        );
        assert_eq!(outcome, Outcome::Failed(FileError::Unchecked));
        assert_eq!(disk.bytes(FROM), Some(10));
        assert_eq!(disk.bytes(MOVED), None);
        assert!(!disk.heard().contains(&format!("delete {FROM}")));
    }

    /// «Replace»: the existing item goes to the Recycle Bin, as Delete sends it, and comes back when the move fails.
    #[test]
    fn replace_recycles_the_existing_item_and_puts_it_back_when_the_move_fails() {
        let disk = FakeDisk::with(&[(FROM, 10), (MOVED, 5)], Copying::FailsHalfWay);
        let outcome = run(
            &disk,
            Act::Move,
            &move_task(FROM, INTO, Conflict::Replace),
            &FileProgress::default(),
        );
        assert!(matches!(outcome, Outcome::Failed(_)), "{outcome:?}");
        assert_eq!(disk.bytes(FROM), Some(10));
        assert_eq!(disk.bytes(MOVED), Some(5), "the existing item is back");
        let existing = Path::new(INTO).join("a.txt");
        assert_eq!(disk.heard()[0], format!("recycle {}", existing.display()));
    }

    /// «Replace» that works: the existing item is in the bin, said for Undo, and the moved one in its place.
    #[test]
    fn replace_puts_the_item_where_the_recycled_one_was() {
        let disk = FakeDisk::with(&[(FROM, 10), (MOVED, 5)], Copying::Whole);
        let outcome = run(
            &disk,
            Act::Move,
            &move_task(FROM, INTO, Conflict::Replace),
            &FileProgress::default(),
        );
        assert_eq!(
            outcome,
            Outcome::Moved {
                path: PathBuf::from(MOVED),
                replaced: Some(Recycled {
                    original: PathBuf::from(MOVED),
                    deleted_at: 0
                }),
                merged: false,
                kept_both: Vec::new(),
                not_restored: None
            }
        );
        assert_eq!(disk.bytes(MOVED), Some(10));
    }

    /// «Keep both» copies to the numbered place, never over the existing item.
    #[test]
    fn keep_both_moves_to_a_numbered_place() {
        let disk = FakeDisk::with(&[(FROM, 10), (MOVED, 5)], Copying::Whole);
        let outcome = run(
            &disk,
            Act::Move,
            &move_task(FROM, INTO, Conflict::KeepBoth),
            &FileProgress::default(),
        );
        assert!(
            matches!(&outcome, Outcome::Moved { path, .. } if path == Path::new("D:/archive/a (2).txt")),
            "{outcome:?}"
        );
        assert_eq!(disk.bytes(MOVED), Some(5));
    }

    /// An Undo's move back (`Skip`) touches nothing when the place is taken.
    #[test]
    fn a_taken_place_leaves_a_move_back_where_it_is() {
        let disk = FakeDisk::with(&[(FROM, 10), (MOVED, 5)], Copying::Whole);
        let outcome = run(
            &disk,
            Act::MoveBack,
            &move_task(FROM, INTO, Conflict::Skip),
            &FileProgress::default(),
        );
        assert_eq!(outcome, Outcome::Failed(FileError::Changed));
        assert!(
            disk.heard().is_empty(),
            "nothing touched: {:?}",
            disk.heard()
        );
    }

    /// On one drive the move is a rename: nothing copied, nothing deleted.
    #[test]
    fn a_move_on_one_drive_copies_nothing() {
        let disk = FakeDisk::with(&[(FROM, 10)], Copying::Whole);
        let outcome = run(
            &disk,
            Act::Move,
            &move_task(FROM, "C:/archive", Conflict::KeepBoth),
            &FileProgress::default(),
        );
        assert!(matches!(outcome, Outcome::Moved { .. }), "{outcome:?}");
        assert_eq!(disk.heard(), [format!("move {FROM} into C:/archive")]);
    }

    /// A rename asks for the new name, and a task without one fails.
    #[test]
    fn a_rename_gives_the_new_path() {
        let disk = FakeDisk::with(&[(FROM, 10)], Copying::Whole);
        let task = Task {
            to: To::Name("b.txt".to_owned()),
            ..move_task(FROM, INTO, Conflict::KeepBoth)
        };
        assert_eq!(
            run(&disk, Act::Rename, &task, &FileProgress::default()),
            Outcome::Renamed(PathBuf::from("C:/work/b.txt"))
        );
    }

    /// The task of `path` moved into `folder` with `choice` on `disk`.
    fn moved(disk: &FakeDisk, path: &str, folder: &str, choice: Conflict) -> Outcome {
        run(
            disk,
            Act::Move,
            &move_task(path, folder, choice),
            &FileProgress::default(),
        )
    }

    /// The folder `C:/a/photos` (10 bytes) and the folder of its name on another drive, `D:/b/photos` (5 bytes).
    fn two_photos(copying: Copying) -> FakeDisk {
        let disk = FakeDisk::with(&[], copying);
        disk.put(Path::new("C:/a/photos"), 10, true);
        disk.put(Path::new("D:/b/photos"), 5, true);
        disk
    }

    /// § 6.5, rule 3: a merge into another drive deletes the original once the folder there gained all its bytes.
    #[test]
    fn a_merge_to_another_drive_deletes_the_original_once_its_bytes_are_there() {
        let disk = two_photos(Copying::Whole);
        let outcome = moved(&disk, "C:/a/photos", "D:/b", Conflict::Merge);
        assert!(
            matches!(&outcome, Outcome::Moved { merged: true, .. }),
            "{outcome:?}"
        );
        assert_eq!(disk.bytes("D:/b/photos"), Some(15));
        assert_eq!(disk.bytes("C:/a/photos"), None);
    }

    /// § 6.5, rule 3: a merge into another drive whose copy reports success but brings other bytes than the original
    /// holds keeps the original, and what it copied stays mixed in the folder there (never removed).
    #[test]
    fn a_merge_whose_bytes_do_not_match_keeps_the_original() {
        let disk = two_photos(Copying::Grown);
        let outcome = moved(&disk, "C:/a/photos", "D:/b", Conflict::Merge);
        assert_eq!(outcome, Outcome::Failed(FileError::Changed));
        assert_eq!(disk.bytes("C:/a/photos"), Some(10), "the original stays");
        assert!(disk.heard().iter().all(|call| !call.starts_with("delete")));
    }

    /// § 6.5 Undo, rule 3: an item moved to another drive comes back as it went: copied whole, then the copy on the
    /// other drive deleted.
    #[test]
    fn an_undo_from_another_drive_copies_back_then_deletes() {
        let disk = FakeDisk::with(&[(MOVED, 10)], Copying::Whole);
        let outcome = run(
            &disk,
            Act::MoveBack,
            &move_task(MOVED, "C:/work", Conflict::Skip),
            &FileProgress::default(),
        );
        assert!(
            matches!(&outcome, Outcome::Moved { path, .. } if *path == Path::new(FROM)),
            "{outcome:?}"
        );
        assert_eq!(disk.bytes(FROM), Some(10));
        assert_eq!(disk.bytes(MOVED), None);
        let heard = disk.heard();
        let copied = heard.iter().position(|call| call.starts_with("copy"));
        let deleted = heard.iter().position(|call| call.starts_with("delete"));
        assert!(copied < deleted && copied.is_some(), "{heard:?}");
    }

    /// Rule 3: «Replace» never sends to the bin the folder that holds the item moved (it would take it along).
    #[test]
    fn replace_never_recycles_the_folder_holding_the_item() {
        let disk = FakeDisk::with(&[("D:/x/photos/photos", 10)], Copying::Whole);
        disk.put(Path::new("D:/x/photos"), 0, true);
        let outcome = moved(&disk, "D:/x/photos/photos", "D:/x", Conflict::Replace);
        assert!(
            matches!(outcome, Outcome::Failed(FileError::NotReplaced { .. })),
            "{outcome:?}"
        );
        assert_eq!(disk.bytes("D:/x/photos/photos"), Some(10));
        assert!(
            disk.heard().is_empty(),
            "nothing touched: {:?}",
            disk.heard()
        );
    }

    /// Rule 3: a copy refused at a target someone made meanwhile removes nothing there: it is not the copy's.
    #[test]
    fn a_copy_refused_at_a_place_taken_meanwhile_removes_nothing() {
        let disk = FakeDisk::with(&[(FROM, 10)], Copying::TakenMeanwhile);
        let outcome = moved(&disk, FROM, INTO, Conflict::KeepBoth);
        assert_eq!(outcome, Outcome::Failed(FileError::AccessDenied));
        assert_eq!(disk.bytes(MOVED), Some(THEIRS), "their item stays");
        assert_eq!(disk.bytes(FROM), Some(10), "the original stays");
        assert!(disk.heard().iter().all(|call| !call.starts_with("delete")));
    }

    /// Rule 3: a merge into the item itself, or into a folder inside it, is refused before anything moves.
    #[test]
    fn a_merge_into_the_item_itself_is_refused() {
        let disk = FakeDisk::with(&[], Copying::Whole);
        disk.put(Path::new("D:/a/photos"), 0, true);
        disk.put(Path::new("D:/a/photos/photos"), 0, true);
        let outcome = moved(&disk, "D:/a/photos", "D:/a/photos", Conflict::Merge);
        assert!(matches!(outcome, Outcome::Failed(_)), "{outcome:?}");
        assert!(
            disk.heard().is_empty(),
            "nothing touched: {:?}",
            disk.heard()
        );
    }

    /// Rule 3: a merge into a folder of the item's name somewhere else on a file system whose ids tell nothing is
    /// refused, the destination outside the item by spelling: only the merge check can tell, and it cannot.
    #[test]
    fn a_merge_nothing_can_tell_apart_is_refused() {
        let disk = FakeDisk {
            cannot_tell: true,
            ..two_photos(Copying::Whole)
        };
        let outcome = moved(&disk, "C:/a/photos", "D:/b", Conflict::Merge);
        assert_eq!(outcome, Outcome::Failed(FileError::CannotTell));
        assert_eq!(disk.bytes("C:/a/photos"), Some(10), "the original stays");
        assert_eq!(disk.bytes("D:/b/photos"), Some(5), "nothing merged");
        assert!(
            disk.heard().is_empty(),
            "nothing touched: {:?}",
            disk.heard()
        );
    }

    /// § 6.4 point 1 for «Replace»: an existing item the bin cannot take whole is never sent there (Windows would offer
    /// to delete it for good); the moved item stays.
    #[test]
    fn replace_of_an_item_too_large_for_the_bin_is_refused() {
        let disk = FakeDisk {
            bin_limit: Some(1),
            ..FakeDisk::with(&[(FROM, 10), (MOVED, 5)], Copying::Whole)
        };
        let outcome = moved(&disk, FROM, INTO, Conflict::Replace);
        assert_eq!(
            outcome,
            Outcome::Failed(FileError::NotReplaced {
                cause: Box::new(FileError::TooLargeForBin)
            })
        );
        assert_eq!(disk.bytes(MOVED), Some(5));
        assert_eq!(disk.bytes(FROM), Some(10));
    }

    /// The existing item Windows deletes for good instead of recycling is the existing item's failure, never the moved
    /// item's: the moved one stays where it is.
    #[test]
    fn a_replace_windows_deletes_for_good_is_its_own_failure() {
        let disk = FakeDisk {
            bin_refuses: Some(FileError::NotRecycled),
            ..FakeDisk::with(&[(FROM, 10), (MOVED, 5)], Copying::Whole)
        };
        let outcome = moved(&disk, FROM, INTO, Conflict::Replace);
        assert_eq!(
            outcome,
            Outcome::Failed(FileError::NotReplaced {
                cause: Box::new(FileError::NotRecycled)
            })
        );
        assert_eq!(disk.bytes(FROM), Some(10), "the moved item is untouched");
    }

    /// § 6.5 Undo: the item «Replace» had recycled that cannot come out of the bin is said, not only logged.
    #[test]
    fn a_move_back_says_when_the_replaced_item_stays_in_the_bin() {
        let disk = FakeDisk::with(&[(MOVED, 10)], Copying::Whole);
        let gone = Recycled {
            original: PathBuf::from(MOVED),
            deleted_at: 0,
        };
        let task = Task {
            recycled: Some(gone.clone()),
            ..move_task(MOVED, "C:/work", Conflict::Skip)
        };
        let outcome = run(&disk, Act::MoveBack, &task, &FileProgress::default());
        assert!(
            matches!(&outcome, Outcome::Moved { not_restored: Some((back, FileError::NotFound)), .. } if *back == gone),
            "{outcome:?}"
        );
    }
}
