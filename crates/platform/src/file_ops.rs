//! The file actions (`docs/screens.md` § 6.4, § 6.5, the codes of § 6.14): Recycle Bin and its restore, permanent
//! delete, rename, move and copy, one item per call, blocking, with the user's own rights and never elevated (rule 4).
//! Rule 3: nothing is deleted except by [`delete_permanently`] and [`recycle`] called explicitly; a permanent delete
//! never goes through a junction or a symlink; «Replace» sends the existing item to the Recycle Bin; a move to another
//! volume deletes each original file only once its copy is complete. Every path goes to Windows in its long form
//! (`\\?\`), so paths over 260 characters work (§ 12 test 17), except the Recycle Bin, which is the shell's and keeps
//! its limit ([`FileError::PathTooLong`]).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64};

#[cfg(windows)]
mod delete;
#[cfg(windows)]
mod recycle;
#[cfg(windows)]
mod transfer;
#[cfg(windows)]
pub(crate) mod win;

#[cfg(not(windows))]
mod stub;

#[cfg(test)]
mod tests;

#[cfg(windows)]
pub use delete::delete_permanently;
#[cfg(windows)]
pub use recycle::{fits_recycle_bin, recycle, recycle_bin_limit, restore_recycled};
#[cfg(windows)]
pub use transfer::{copy_item, move_item, rename, same_volume};

#[cfg(not(windows))]
pub use stub::{
    copy_item, delete_permanently, fits_recycle_bin, move_item, recycle, recycle_bin_limit, rename,
    restore_recycled, same_volume,
};

/// Why an action failed, as § 6.14 words it in the interface. Structured data only: the path and the OS message go to
/// the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileError {
    /// Another program holds the item; `by` is its name when Windows can tell (Restart Manager).
    InUse {
        by: Option<String>,
    },
    /// The user's rights do not allow it. DiskDome never asks for more (rule 4).
    AccessDenied,
    /// The destination volume is full: `free` bytes left for this user, `need` for the item (0 when unknown).
    NoSpace {
        free: u64,
        need: u64,
    },
    /// The Recycle Bin cannot take the item (too large, or a volume without a bin): nothing was touched.
    TooLargeForBin,
    /// The name is already used in that folder (case ignored).
    NameTaken,
    NameInvalid(NameProblem),
    /// Over the shell's 260-character limit: only the Recycle Bin has it.
    PathTooLong,
    /// The volume went away during the action.
    VolumeGone,
    NotFound,
    /// The files changed in the meantime: something new in a folder being deleted, or the place an item is restored
    /// to is taken.
    Changed,
    /// The caller asked to stop ([`FileProgress::stop`]).
    Stopped,
    /// The shell took the item but the Recycle Bin holds no record of it: Windows deleted it for good (after its own
    /// warning). It is gone and Undo cannot bring it back; never reported as recycled.
    NotRecycled,
    /// «Replace» sent the existing item to the Recycle Bin, then the move or copy failed with `cause` and the existing
    /// item could not be put back: it is in the bin, and `replaced` restores it ([`restore_recycled`]).
    AfterReplace {
        cause: Box<FileError>,
        replaced: Recycled,
    },
    /// Any other Windows error code, for the log; 0 on a platform without file actions.
    Other(i32),
}

/// What is wrong with a new name (§ 6.5, Rename).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameProblem {
    Empty,
    /// A character Windows refuses in names: `\ / : * ? " < > |` and the control characters.
    Character(char),
    /// CON, PRN, AUX, NUL, COM1–9, LPT1–9, with or without an extension.
    Reserved,
    TrailingDotOrSpace,
    /// Over 255 UTF-16 units, NTFS's limit for one name.
    TooLong,
}

/// What to do when the destination already holds an item of the same name (§ 6.5, Conflicts).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conflict {
    /// The item arrives under a free name: « (2)», « (3)»…
    KeepBoth,
    /// The existing item goes to the Recycle Bin first; if the bin cannot take it, nothing happens.
    Replace,
    /// Nothing happens; the item stays where it is.
    Skip,
    /// Two folders: the content of the moved one goes into the existing one, each item with `Merge` again. Two files,
    /// or a file and a folder: as [`Conflict::KeepBoth`], so nothing is lost; the interface asks per file and calls
    /// again with the answer.
    Merge,
}

/// An item sent to the Recycle Bin: enough to find it there again for Undo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recycled {
    /// Where the item was, in its plain form (`C:\…`).
    pub original: PathBuf,
    /// When the bin recorded it, a FILETIME (100 ns steps since 1601).
    pub deleted_at: u64,
}

/// Where a moved or copied item is now, and the item «Replace» sent to the Recycle Bin, for Undo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moved {
    /// The item's place now: `from` itself after «Skip», or when it was already in that folder.
    pub path: PathBuf,
    /// The existing item «Replace» recycled; `None` for every other choice.
    pub replaced: Option<Recycled>,
}

/// A running action's progress, shared with the interface. The action adds the bytes it has done to `done`; `total`
/// is the caller's (it knows the sizes from the model); `stop` asks the action to end at the next file.
#[derive(Debug, Default)]
pub struct FileProgress {
    pub done: AtomicU64,
    pub total: AtomicU64,
    pub stop: AtomicBool,
}

/// Characters Windows refuses in a name, besides the control characters.
const FORBIDDEN: [char; 9] = ['\\', '/', ':', '*', '?', '"', '<', '>', '|'];
/// Below this, a character is a control character, refused in names.
const FIRST_PRINTABLE: u32 = 0x20;
/// NTFS's limit for one name, in UTF-16 units.
const MAX_NAME_UNITS: usize = 255;
/// Device names Windows keeps, whatever the extension.
const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Whether `name` is a valid file or folder name on Windows, checked before anything touches the disk (the bubble
/// under the rename field). A name already taken is the action's answer ([`FileError::NameTaken`]).
pub fn check_name(name: &str) -> Result<(), NameProblem> {
    if name.is_empty() {
        return Err(NameProblem::Empty);
    }
    if name.encode_utf16().count() > MAX_NAME_UNITS {
        return Err(NameProblem::TooLong);
    }
    if let Some(c) = name
        .chars()
        .find(|&c| FORBIDDEN.contains(&c) || u32::from(c) < FIRST_PRINTABLE)
    {
        return Err(NameProblem::Character(c));
    }
    if name.ends_with(['.', ' ']) {
        return Err(NameProblem::TrailingDotOrSpace);
    }
    // Windows reads «CON.txt» and «CON .txt» as the device too.
    let stem = name.split('.').next().unwrap_or(name).trim_end_matches(' ');
    if RESERVED.iter().any(|r| r.eq_ignore_ascii_case(stem)) {
        return Err(NameProblem::Reserved);
    }
    Ok(())
}

/// The item of the same name as `from` already in the folder `into`, if any (case ignored, as the file system does).
/// A link there counts as an item, not followed.
pub fn conflict_at(from: &Path, into: &Path) -> Option<PathBuf> {
    let target = into.join(from.file_name()?);
    std::fs::symlink_metadata(&target).is_ok().then_some(target)
}
