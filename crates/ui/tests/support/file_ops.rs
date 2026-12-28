//! A fake of the file actions (`diskdome_ui::file_queue::FileOps`) for the delete tests (`delete_headless.rs`): it
//! writes down what it is asked and touches no file. Items named in `failing` fail with their error, the Recycle Bin
//! takes items up to `bin_limit`, and a test can hold the actions (`gate`) to see the window while a job runs.

// Each test file that includes this module uses only part of it.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use diskdome_platform::file_ops::{FileError, FileProgress, Recycled};
use diskdome_ui::file_actions;
use diskdome_ui::file_queue::FileOps;

use super::gate::Gate;

/// The program the fake says holds a failing item.
pub const HOLDER: &str = "Word";

/// What the fake was asked, in order.
#[derive(Default)]
pub struct Heard {
    pub recycled: Vec<PathBuf>,
    pub deleted: Vec<PathBuf>,
    pub restored: Vec<PathBuf>,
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
}
