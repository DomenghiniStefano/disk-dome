//! A fake of the file actions (`diskdome_ui::file_queue::FileOps`) for the delete, rename and move tests
//! (`delete_headless.rs`, `rename_move_headless.rs`): it writes down what it is asked and touches no file. Items named
//! in `failing` fail with their error, the Recycle Bin takes items up to `bin_limit`, a destination holds the items in
//! `existing` and has `free` bytes, its volume is its path's first part, and a test can hold the actions (`gate`) to
//! see the window while a job runs. With it, the main window those tests open over C: scanned (`scanned`) and what
//! they read of it.

// Each test file that includes this module uses only part of it.
#![allow(dead_code)]

use std::path::{MAIN_SEPARATOR, Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use diskdome_core::{Tree, attr};
use diskdome_platform::file_ops::{
    Conflict, CopyFailed, Existing, FileError, FileProgress, Moved, Recycled,
};
use diskdome_ui::explore_tree::read;
use diskdome_ui::file_queue::FileOps;
use diskdome_ui::generated::{MainWindow, NavApi, Section};
use diskdome_ui::{explore, file_actions};
use dome_ui_headless::Headless;
use dome_ui_headless::waits::PAST_BASE;
use slint::ComponentHandle;

use super::gate::Gate;
use super::scan::{found, open_main_with, scan_to_the_end, tab, wait_until};

/// The main window with C: scanned to its end and shown in Explore, the fake file actions, and C:'s name.
pub fn scanned() -> (Headless, MainWindow, Arc<FakeOps>, String) {
    scanned_with(found)
}

/// [`scanned`] with the walk finding the tree `found` builds for the root it reads.
pub fn scanned_with(found: fn(&str) -> Tree) -> (Headless, MainWindow, Arc<FakeOps>, String) {
    let (mut headless, window, _walks) = open_main_with(found);
    scan_to_the_end(&mut headless, &window, 0);
    window.global::<NavApi>().invoke_go(Section::Explore);
    headless.wait(PAST_BASE);
    let ops = FakeOps::install();
    let drive = tab(&window, 0).name.to_string();
    (headless, window, ops, drive)
}

/// The size of entry `entry` in the scan Explore shows of `drive`.
pub fn size_of(drive: &str, entry: u32) -> u64 {
    explore::with_scan(drive, |tree, _| read(tree).size[entry as usize]).expect("a scan shown")
}

/// Waits until no file action runs.
pub fn done(headless: &mut Headless) {
    wait_until(headless, || !file_actions::running());
    headless.wait(PAST_BASE);
}

/// `name` at C:'s root, as the fake file actions hear it (the separator is the platform's, `scan::root_of`).
pub fn at_root(name: &str) -> PathBuf {
    PathBuf::from(format!("C:{MAIN_SEPARATOR}")).join(name)
}

/// The program the fake says holds a failing item.
pub const HOLDER: &str = "Word";

/// What the fake was asked, in order.
#[derive(Default)]
pub struct Heard {
    pub recycled: Vec<PathBuf>,
    pub deleted: Vec<PathBuf>,
    pub restored: Vec<PathBuf>,
    /// Each rename: the item and its new name.
    pub renamed: Vec<(PathBuf, String)>,
    /// Each move on one volume: the item and the folder.
    pub moved: Vec<(PathBuf, PathBuf)>,
    /// Each copy to another volume: the item and its target.
    pub copied: Vec<(PathBuf, PathBuf)>,
}

#[derive(Default)]
pub struct FakeOps {
    pub heard: Mutex<Heard>,
    /// The names that fail, and their error.
    pub failing: Mutex<Vec<(String, FileError)>>,
    /// The largest item the Recycle Bin takes, bytes; none set, any.
    pub bin_limit: Mutex<Option<u64>>,
    /// How many times the Recycle Bin's limit was read.
    pub limits_read: AtomicUsize,
    /// Held, the actions wait before they start (`hold`, `open`).
    pub gate: Gate,
    /// The items already in a destination: their path, whether each is a folder, and its attributes.
    pub existing: Mutex<Vec<(PathBuf, bool, u32)>>,
    /// The bytes a destination's volume has free; none set, any.
    pub free: Mutex<Option<u64>>,
    /// The names whose place in a destination cannot be read, and what looking there answers.
    pub unreadable: Mutex<Vec<(String, FileError)>>,
    /// How many times a destination was looked into for an item of the same name.
    pub looked: AtomicUsize,
}

impl FakeOps {
    /// A fake that every later job of this thread's window reaches.
    pub fn install() -> Arc<Self> {
        let ops = Arc::new(Self::default());
        file_actions::use_file_ops(ops.clone());
        ops
    }

    /// `name` fails as in use by [`HOLDER`].
    pub fn fail(&self, name: &str) {
        self.fail_with(
            name,
            FileError::InUse {
                by: Some(HOLDER.to_owned()),
            },
        );
    }

    /// `name` fails with `error`.
    pub fn fail_with(&self, name: &str, error: FileError) {
        self.failing
            .lock()
            .expect("the failing names")
            .push((name.to_owned(), error));
    }

    /// `name` stops failing: «Try again» does it.
    pub fn heal(&self, name: &str) {
        self.failing
            .lock()
            .expect("the failing names")
            .retain(|(failing, _)| failing != name);
    }

    /// The Recycle Bin takes items up to `bytes`.
    pub fn limit_bin(&self, bytes: u64) {
        *self.bin_limit.lock().expect("the bin's limit") = Some(bytes);
    }

    pub fn recycled(&self) -> Vec<PathBuf> {
        self.heard.lock().expect("what was heard").recycled.clone()
    }

    pub fn deleted(&self) -> Vec<PathBuf> {
        self.heard.lock().expect("what was heard").deleted.clone()
    }

    pub fn restored(&self) -> Vec<PathBuf> {
        self.heard.lock().expect("what was heard").restored.clone()
    }

    pub fn renamed(&self) -> Vec<(PathBuf, String)> {
        self.heard.lock().expect("what was heard").renamed.clone()
    }

    pub fn moved(&self) -> Vec<(PathBuf, PathBuf)> {
        self.heard.lock().expect("what was heard").moved.clone()
    }

    pub fn copied(&self) -> Vec<(PathBuf, PathBuf)> {
        self.heard.lock().expect("what was heard").copied.clone()
    }

    /// An item `path` already there, a folder when `folder`.
    pub fn put(&self, path: PathBuf, folder: bool) {
        self.existing
            .lock()
            .expect("the existing items")
            .push((path, folder, 0));
    }

    /// A system file `path` already there (hidden and system).
    pub fn put_system(&self, path: PathBuf) {
        // Windows' hidden and system bits have `attr`'s values, as `explore_selection::is_system_file` relies on.
        let attributes = u32::from(attr::HIDDEN | attr::SYSTEM);
        self.existing
            .lock()
            .expect("the existing items")
            .push((path, false, attributes));
    }

    /// Looking into a destination for `name` fails with `error`.
    pub fn unreadable(&self, name: &str, error: FileError) {
        self.unreadable
            .lock()
            .expect("the unreadable names")
            .push((name.to_owned(), error));
    }

    /// The destinations' volume has `bytes` free.
    pub fn free_up_to(&self, bytes: u64) {
        *self.free.lock().expect("the free space") = Some(bytes);
    }

    /// Fails as `path`'s name does, after the gate.
    fn check(&self, path: &Path) -> Result<(), FileError> {
        self.gate.pass(|| false);
        self.failure(path).map_or(Ok(()), Err)
    }

    /// The error `path` fails with, if its name is a failing one.
    fn failure(&self, path: &Path) -> Option<FileError> {
        let name = name_of(path);
        self.failing
            .lock()
            .expect("the failing names")
            .iter()
            .find(|(failing, _)| *failing == name)
            .map(|(_, error)| error.clone())
    }
}

/// The last part of `path`.
fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

impl FileOps for FakeOps {
    fn recycle(&self, path: &Path) -> Result<Recycled, FileError> {
        self.gate.pass(|| false);
        if let Some(error) = self.failure(path) {
            return Err(error);
        }
        self.heard
            .lock()
            .expect("what was heard")
            .recycled
            .push(path.to_path_buf());
        Ok(Recycled {
            original: path.to_path_buf(),
            deleted_at: 0,
        })
    }

    fn delete_permanently(&self, path: &Path, progress: &FileProgress) -> Result<(), FileError> {
        self.gate.pass(|| false);
        if let Some(error) = self.failure(path) {
            return Err(error);
        }
        progress.done.fetch_add(1, Ordering::Relaxed);
        self.heard
            .lock()
            .expect("what was heard")
            .deleted
            .push(path.to_path_buf());
        Ok(())
    }

    fn recycle_bin_limit(&self, _path: &Path) -> Option<u64> {
        self.limits_read.fetch_add(1, Ordering::Relaxed);
        Some(
            self.bin_limit
                .lock()
                .expect("the bin's limit")
                .unwrap_or(u64::MAX),
        )
    }

    fn restore(&self, item: &Recycled) -> Result<(), FileError> {
        self.gate.pass(|| false);
        self.heard
            .lock()
            .expect("what was heard")
            .restored
            .push(item.original.clone());
        Ok(())
    }

    fn rename(&self, path: &Path, name: &str) -> Result<PathBuf, FileError> {
        self.check(path)?;
        self.heard
            .lock()
            .expect("what was heard")
            .renamed
            .push((path.to_path_buf(), name.to_owned()));
        Ok(path.with_file_name(name))
    }

    fn same_volume(&self, a: &Path, b: &Path) -> bool {
        a.components().next() == b.components().next()
    }

    fn existing(&self, from: &Path, into: &Path) -> Result<Option<Existing>, FileError> {
        self.looked.fetch_add(1, Ordering::Relaxed);
        let name = name_of(from);
        let unreadable = self.unreadable.lock().expect("the unreadable names");
        if let Some((_, error)) = unreadable.iter().find(|(there, _)| *there == name) {
            return Err(error.clone());
        }
        drop(unreadable);
        let path = into.join(name);
        let existing = self.existing.lock().expect("the existing items");
        let found = existing.iter().find(|(there, _, _)| *there == path);
        Ok(found.map(|&(_, folder, attributes)| Existing {
            path: path.clone(),
            folder,
            size: 0,
            modified: 0,
            attributes,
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
        if existing.starts_with(from) {
            return Err(FileError::IntoItself);
        }
        Ok(())
    }

    fn is_folder(&self, _path: &Path) -> bool {
        true
    }

    fn free_space(&self, _path: &Path) -> Option<u64> {
        Some(
            self.free
                .lock()
                .expect("the free space")
                .unwrap_or(u64::MAX),
        )
    }

    fn move_within(
        &self,
        from: &Path,
        into: &Path,
        _conflict: Conflict,
        _progress: &FileProgress,
    ) -> Result<Moved, FileError> {
        self.check(from)?;
        self.heard
            .lock()
            .expect("what was heard")
            .moved
            .push((from.to_path_buf(), into.to_path_buf()));
        Ok(Moved {
            path: into.join(name_of(from)),
            replaced: None,
            kept_both: Vec::new(),
        })
    }

    fn copy_to(
        &self,
        from: &Path,
        target: &Path,
        _progress: &FileProgress,
    ) -> Result<(), CopyFailed> {
        self.check(from)
            .map_err(|error| CopyFailed { error, made: false })?;
        self.heard
            .lock()
            .expect("what was heard")
            .copied
            .push((from.to_path_buf(), target.to_path_buf()));
        Ok(())
    }

    fn copy_merged(
        &self,
        from: &Path,
        into: &Path,
        progress: &FileProgress,
    ) -> Result<Moved, FileError> {
        let target = into.join(name_of(from));
        self.copy_to(from, &target, progress)
            .map_err(|failed| failed.error)?;
        Ok(Moved {
            path: target,
            replaced: None,
            kept_both: Vec::new(),
        })
    }

    fn numbered_place(&self, from: &Path, into: &Path) -> Result<PathBuf, FileError> {
        let stem = from
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        let extension = from
            .extension()
            .map(|extension| format!(".{}", extension.to_string_lossy()))
            .unwrap_or_default();
        Ok(into.join(format!("{stem} (2){extension}")))
    }

    fn bytes_of(&self, _path: &Path) -> Result<u64, FileError> {
        // A copy always matches: the check that it does not is `file_queue`'s own test.
        Ok(0)
    }
}
