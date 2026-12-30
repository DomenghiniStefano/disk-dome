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
pub use transfer::{
    check_merge, check_replace, copy_item, copy_to, move_item, numbered_place, real_path, rename,
    same_volume,
};

#[cfg(not(windows))]
pub use stub::{
    check_merge, check_replace, copy_item, copy_to, delete_permanently, fits_recycle_bin,
    move_item, numbered_place, real_path, recycle, recycle_bin_limit, rename, restore_recycled,
    same_volume,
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
    /// A copy to another volume could not be checked against its original: one of their sizes could not be read. The
    /// copy is removed and the original stays (rule 3).
    Unchecked,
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
    /// «Replace» could not send the existing item to the Recycle Bin (`cause`): the moved item was not touched. With
    /// [`FileError::NotRecycled`] as its cause, Windows deleted the existing item for good after its own warning.
    NotReplaced {
        cause: Box<FileError>,
    },
    /// The destination is the item itself, inside it, or the folder holding it (a «Replace» or a «Merge» that would
    /// take the item along, rule 3).
    IntoItself,
    /// The file system cannot tell whether two places are one item (its file ids tell nothing), so a «Replace» or a
    /// «Merge» that could take the item along is refused (rule 3).
    CannotTell,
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
    /// After «Merge», the items inside that met an item of their name and were kept both, each from its old path to
    /// the numbered one it has now («a.txt» → «a (2).txt»): what the model needs to name them as the disk does.
    pub kept_both: Vec<(PathBuf, PathBuf)>,
}

/// A copy to a free place that failed ([`copy_to`]): why, and whether this copy made the item at its target (a
/// folder it created), the only case where removing the target removes nothing of the user's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyFailed {
    pub error: FileError,
    pub made: bool,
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

/// The item a move would meet in its destination (§ 6.5 Conflicts), as the conflict dialog shows it beside the moved
/// one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Existing {
    pub path: PathBuf,
    /// A real folder: a link is an item, never a folder here.
    pub folder: bool,
    /// A file's size in bytes; 0 for a folder.
    pub size: u64,
    /// Last modification, Unix seconds; 0 when unknown.
    pub modified: i64,
    /// Windows' file attributes (`FILE_ATTRIBUTE_*`), 0 elsewhere: what tells a system file (§ 6.4 point 3).
    pub attributes: u32,
}

/// The item of the same name as `from` already in the folder `into` and what it is; `Ok(None)` only when Windows says
/// nothing is there. A place that cannot be read is an error, never taken for free (rule 3: a move never guesses).
pub fn existing_at(from: &Path, into: &Path) -> Result<Option<Existing>, FileError> {
    let Some(name) = from.file_name() else {
        return Err(FileError::NotFound);
    };
    let path = into.join(name);
    let meta = match std::fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(io_failure(&error)),
    };
    let folder = meta.is_dir();
    let modified = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|since| i64::try_from(since.as_secs()).ok())
        .unwrap_or(0);
    Ok(Some(Existing {
        path,
        folder,
        size: if folder { 0 } else { meta.len() },
        modified,
        attributes: attributes_of(&meta),
    }))
}

#[cfg(windows)]
fn attributes_of(meta: &std::fs::Metadata) -> u32 {
    std::os::windows::fs::MetadataExt::file_attributes(meta)
}

#[cfg(not(windows))]
fn attributes_of(_meta: &std::fs::Metadata) -> u32 {
    0
}

/// The bytes of the files at `path`: a file's size, a folder's files summed; a link counts nothing and is not followed.
/// What a copy to another volume is checked with before its original is deleted (§ 6.5, rule 3).
pub fn bytes_of(path: &Path) -> Result<u64, FileError> {
    let mut total = 0u64;
    let mut waiting = vec![path.to_path_buf()];
    while let Some(next) = waiting.pop() {
        let meta = std::fs::symlink_metadata(&next).map_err(|e| io_failure(&e))?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            for child in std::fs::read_dir(&next).map_err(|e| io_failure(&e))? {
                waiting.push(child.map_err(|e| io_failure(&e))?.path());
            }
        } else {
            total = total.saturating_add(meta.len());
        }
    }
    Ok(total)
}

/// A standard library error as the codes of § 6.14.
fn io_failure(error: &std::io::Error) -> FileError {
    if error.kind() == std::io::ErrorKind::NotFound {
        FileError::NotFound
    } else if error.kind() == std::io::ErrorKind::PermissionDenied {
        FileError::AccessDenied
    } else {
        FileError::Other(error.raw_os_error().unwrap_or(0))
    }
}
