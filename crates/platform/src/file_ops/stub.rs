//! The file actions on a platform that has none yet: each refuses, touching nothing.

use std::path::{Path, PathBuf};

use super::{Conflict, CopyFailed, FileError, FileProgress, Moved, Recycled};

const UNSUPPORTED: FileError = FileError::Other(0);

pub fn fits_recycle_bin(_path: &Path, _bytes: u64) -> bool {
    false
}

pub fn recycle_bin_limit(_path: &Path) -> Option<u64> {
    None
}

pub fn recycle(_path: &Path) -> Result<Recycled, FileError> {
    Err(UNSUPPORTED)
}

pub fn restore_recycled(_item: &Recycled) -> Result<(), FileError> {
    Err(UNSUPPORTED)
}

pub fn delete_permanently(_path: &Path, _progress: &FileProgress) -> Result<(), FileError> {
    Err(UNSUPPORTED)
}

pub fn rename(_path: &Path, _new_name: &str) -> Result<PathBuf, FileError> {
    Err(UNSUPPORTED)
}

pub fn move_item(
    _from: &Path,
    _into: &Path,
    _conflict: Conflict,
    _progress: &FileProgress,
) -> Result<Moved, FileError> {
    Err(UNSUPPORTED)
}

pub fn copy_item(
    _from: &Path,
    _into: &Path,
    _conflict: Conflict,
    _progress: &FileProgress,
) -> Result<Moved, FileError> {
    Err(UNSUPPORTED)
}

pub fn copy_to(_from: &Path, _target: &Path, _progress: &FileProgress) -> Result<(), CopyFailed> {
    Err(CopyFailed {
        error: UNSUPPORTED,
        made: false,
    })
}

pub fn check_replace(_from: &Path, _existing: &Path) -> Result<(), FileError> {
    Err(UNSUPPORTED)
}

pub fn check_merge(_from: &Path, _existing: &Path) -> Result<(), FileError> {
    Err(UNSUPPORTED)
}

pub fn numbered_place(_from: &Path, _into: &Path) -> Result<PathBuf, FileError> {
    Err(UNSUPPORTED)
}

pub fn real_path(_path: &Path) -> Option<PathBuf> {
    None
}

pub fn same_volume(_a: &Path, _b: &Path) -> bool {
    false
}
