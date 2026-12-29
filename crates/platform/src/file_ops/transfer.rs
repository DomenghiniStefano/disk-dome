//! Rename, move and copy (`docs/screens.md` § 6.5). Nothing is ever overwritten: a name already taken is a conflict,
//! settled by the caller's [`Conflict`], and «Replace» sends the existing item to the Recycle Bin first. On one volume a
//! move is a rename (`MoveFileExW`, never allowed to copy); to another volume each file is copied and its original
//! deleted only once that copy is complete, so a stop or a failure leaves what is not yet copied where it was.

use std::cell::Cell;
use std::ffi::{OsStr, c_void};
use std::io;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::Ordering;

use windows_sys::Win32::Foundation::{
    ERROR_DISK_FULL, ERROR_HANDLE_DISK_FULL, ERROR_NOT_SAME_DEVICE, ERROR_NOT_SUPPORTED, HANDLE,
};
use windows_sys::Win32::Storage::FileSystem::{
    COPY_FILE_FAIL_IF_EXISTS, COPYPROGRESSROUTINE_PROGRESS, CopyFileExW, CreateDirectoryW,
    PROGRESS_CANCEL, PROGRESS_CONTINUE, RemoveDirectoryW,
};

use super::delete::delete_copied_file;
use super::recycle::{recycle, restore_recycled};
use super::win;
use super::{
    Conflict, CopyFailed, FileError, FileProgress, MAX_NAME_UNITS, Moved, NameProblem, check_name,
};
use crate::listing::Lister;

/// What happens to the original.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Way {
    Move,
    Copy,
}

/// How a move reaches its destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Route {
    /// A rename, or the copy when Windows answers that the destination is on another volume.
    AsWindowsSays,
    /// The copy, whatever the volumes: what another volume gets, forced by the tests on one volume.
    ThroughCopy,
}

/// How a free name is made when the destination holds one already (§ 6.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Naming {
    /// «Keep both»: «Photos (2)».
    Numbered,
    /// A copy in its own folder, as File Explorer names it: «Photos - Copy», «Photos - Copy (2)».
    Copy,
}

/// The suffix of a copy in its own folder, as File Explorer writes it.
const COPY_SUFFIX: &str = " - Copy";
/// The first number «Keep both» adds.
const FIRST_NUMBER: u32 = 2;
/// How many numbered names a free name tries before it gives up: a folder holding that many is not one to keep
/// searching (each try reads the disk).
const MAX_TRIES: u32 = 10_000;

/// Renames `path` to `new_name` in its folder (F2). The name is checked first ([`check_name`]); a name already used
/// there, case ignored, answers [`FileError::NameTaken`]; changing only the case works. A link is renamed as the link.
pub fn rename(path: &Path, new_name: &str) -> Result<PathBuf, FileError> {
    check_name(new_name).map_err(FileError::NameInvalid)?;
    let target = win::item_parent(path)?.join(new_name);
    win::move_file(path, &target).map_err(|code| win::error(code, path))?;
    Ok(target)
}

/// Moves `from` into the folder `into` and answers where the item is now (`from` itself after «Skip», or when it is
/// already there) and, after «Replace», the existing item recycled. On one volume it is a rename and adds nothing to
/// `progress`; to another volume, see the module.
pub fn move_item(
    from: &Path,
    into: &Path,
    conflict: Conflict,
    progress: &FileProgress,
) -> Result<Moved, FileError> {
    transfer(
        from,
        into,
        conflict,
        progress,
        Way::Move,
        Route::AsWindowsSays,
    )
}

/// Copies `from` into the folder `into` and answers where the copy is and, after «Replace», the existing item
/// recycled. Into its own folder the copy takes File Explorer's name («Photos - Copy»). Adds the bytes copied to
/// `progress`; a stop removes the file being copied.
pub fn copy_item(
    from: &Path,
    into: &Path,
    conflict: Conflict,
    progress: &FileProgress,
) -> Result<Moved, FileError> {
    transfer(
        from,
        into,
        conflict,
        progress,
        Way::Copy,
        Route::ThroughCopy,
    )
}

/// Copies `from` to `target`, a place not taken, file by file: never over an existing item, the original untouched.
/// A failure or a stop says whether this copy made the item at `target` ([`CopyFailed::made`]): a folder it created, or
/// a file it began, holds only what it copied, which the caller removes; a place found taken, or that could not be
/// read, is someone else's. A move to another volume is this copy, checked whole, then the original's delete
/// (`docs/screens.md` § 6.5, rule 3).
pub fn copy_to(from: &Path, target: &Path, progress: &FileProgress) -> Result<(), CopyFailed> {
    if win::occupied(target) {
        return Err(CopyFailed {
            error: FileError::NameTaken,
            made: false,
        });
    }
    copy_made(from, target, progress, Way::Copy)
}

/// Whether «Replace» may send `existing` to the Recycle Bin to put `from` in its place: never when it is the moved item
/// or holds it, by identity (an 8.3 name, a `subst` drive, a junction, a share of this PC) and by spelling, since
/// sending it to the bin would take the moved item along. The one rule [`move_item`]'s «Replace» and the interface's
/// queue both ask.
///
/// On a file system whose ids tell nothing, an alias cannot be told from another item, and «Replace» is refused.
pub fn check_replace(from: &Path, existing: &Path) -> Result<(), FileError> {
    let existing_id = known(win::item_id(existing)?)?;
    if win::item_id(from)? == existing_id
        || win::ancestry(win::item_parent(from)?)?.contains(&existing_id)
        || inside(from, existing)
    {
        return Err(FileError::IntoItself);
    }
    Ok(())
}

/// Whether the folder `from` may be merged into the folder `existing`: never when `existing` is `from` or inside it,
/// read by identity, by the paths both resolve to, and by spelling. On a file system whose ids tell nothing, a share
/// spelled two ways (`\\nas` and `\\192.168.1.5`) resolves to two paths and nothing can tell: the merge is refused (a
/// cross-volume merge ends with the original's permanent delete, rule 3).
pub fn check_merge(from: &Path, existing: &Path) -> Result<(), FileError> {
    let item = known(win::item_id(from)?)?;
    let by_id = win::ancestry(existing)?.contains(&item);
    let by_resolved = win::resolved(from)
        .ok()
        .zip(win::resolved(existing).ok())
        .is_some_and(|(from, existing)| inside(&existing, &from));
    if by_id || by_resolved || inside(existing, from) {
        return Err(FileError::IntoItself);
    }
    Ok(())
}

/// `id`, when it names one item: one that tells nothing (some network file systems answer it for every file) cannot
/// tell an alias from another item, so [`check_replace`] and [`check_merge`] refuse on it.
pub(super) fn known(id: win::FileId) -> Result<win::FileId, FileError> {
    if id.tells() {
        Ok(id)
    } else {
        Err(FileError::CannotTell)
    }
}

/// The place «Keep both» gives `from` in the folder `into` (§ 6.5): the first numbered name not taken, «Photos (2)».
pub fn numbered_place(from: &Path, into: &Path) -> Result<PathBuf, FileError> {
    let name = from.file_name().ok_or_else(win::invalid)?;
    let folder = is_real_folder(from);
    free_name(into, name, folder, Naming::Numbered)
}

/// Where the item at `path` really is, in the plain form the interface names places in: links and short (8.3) names
/// resolved, a `subst` drive as its folder (`C:\Program Files\…`, `\\server\share\…`). `None` when Windows cannot
/// say. What a system place is recognised by (§ 6.13), not spelled.
pub fn real_path(path: &Path) -> Option<PathBuf> {
    let resolved = win::resolved(path).ok()?;
    let text = resolved.to_string_lossy();
    let plain = match (text.strip_prefix(r"\\?\UNC\"), text.strip_prefix(r"\\?\")) {
        (Some(share), _) => format!(r"\\{share}"),
        (None, Some(local)) => local.to_owned(),
        (None, None) => text.into_owned(),
    };
    Some(PathBuf::from(plain))
}

/// Whether the two paths, links followed, are on one volume: the Move to… dialog's line (§ 6.5). `false` when either
/// cannot be read. Only a hint: [`move_item`] asks Windows itself.
pub fn same_volume(a: &Path, b: &Path) -> bool {
    win::target_id(a)
        .ok()
        .zip(win::target_id(b).ok())
        .is_some_and(|(a, b)| a.volume == b.volume)
}

pub(super) fn transfer(
    from: &Path,
    into: &Path,
    conflict: Conflict,
    progress: &FileProgress,
    way: Way,
    route: Route,
) -> Result<Moved, FileError> {
    let parent = win::item_parent(from)?;
    let name = from.file_name().ok_or_else(win::invalid)?;
    let item = win::item_id(from)?;
    // What `into` really is and every folder above it, read by identity: no spelling of a path (8.3 names, a `subst`
    // drive, a junction, this PC's own share) hides the item or its folder. The spelling is still compared too, for a
    // file system whose ids tell nothing ([`win::FileId`]).
    let into_ancestry = win::ancestry(into)?;
    // Never into the item itself or below it.
    if into_ancestry.contains(&item) || inside(into, from) {
        return Err(win::invalid());
    }
    let source = win::metadata(from).map_err(|e| win::io_error(&e, from))?;
    // A link is never a folder here: it moves as the link.
    let folder = source.is_dir();
    let unchanged = |path: PathBuf| Moved {
        path,
        replaced: None,
        kept_both: Vec::new(),
    };
    if into_ancestry.first() == Some(&win::target_id(parent)?) || win::same_path(parent, into) {
        return match way {
            Way::Move => Ok(unchanged(from.to_path_buf())),
            Way::Copy => {
                let target = free_name(into, name, folder, Naming::Copy)?;
                send(from, &target, progress, way, route)?;
                Ok(unchanged(target))
            }
        };
    }
    let existing = into.join(name);
    if !win::occupied(&existing) {
        send(from, &existing, progress, way, route)?;
        return Ok(unchanged(existing));
    }
    let target = match conflict {
        Conflict::KeepBoth => free_name(into, name, folder, Naming::Numbered)?,
        Conflict::Skip => return Ok(unchanged(from.to_path_buf())),
        Conflict::Replace => return replace(from, &existing, progress, way, route),
        Conflict::Merge if folder && is_real_folder(&existing) => {
            if win::item_id(&existing)? == item {
                return Err(win::invalid());
            }
            return merge(from, &existing, progress, way, route);
        }
        Conflict::Merge => free_name(into, name, folder, Naming::Numbered)?,
    };
    send(from, &target, progress, way, route)?;
    Ok(unchanged(target))
}

/// «Replace»: the existing item goes to the Recycle Bin, then `from` takes its place. If that fails, the existing item
/// is put back; when it cannot be, the error says it is in the bin ([`FileError::AfterReplace`]).
fn replace(
    from: &Path,
    existing: &Path,
    progress: &FileProgress,
    way: Way,
    route: Route,
) -> Result<Moved, FileError> {
    check_replace(from, existing)?;
    let replaced = recycle(existing)?;
    match send(from, existing, progress, way, route) {
        Ok(()) => Ok(Moved {
            path: existing.to_path_buf(),
            replaced: Some(replaced),
            kept_both: Vec::new(),
        }),
        Err(cause) => match restore_recycled(&replaced) {
            Ok(()) => Err(cause),
            Err(_) => Err(FileError::AfterReplace {
                cause: Box::new(cause),
                replaced,
            }),
        },
    }
}

/// `a` is `b` or inside it, by spelling (case and separators ignored).
fn inside(a: &Path, b: &Path) -> bool {
    a.ancestors().any(|ancestor| win::same_path(ancestor, b))
}

fn is_real_folder(path: &Path) -> bool {
    win::metadata(path).is_ok_and(|meta| meta.is_dir())
}

/// Two folders of one name: the content of `from` goes into `existing`, item by item with `Merge` again; a moved
/// folder emptied that way goes. Every item kept both on the way is said with its new path ([`Moved::kept_both`]).
fn merge(
    from: &Path,
    existing: &Path,
    progress: &FileProgress,
    way: Way,
    route: Route,
) -> Result<Moved, FileError> {
    let mut kept_both = Vec::new();
    for name in names(from)? {
        let child = from.join(&name);
        let moved = transfer(&child, existing, Conflict::Merge, progress, way, route)?;
        if !win::same_path(&moved.path, &existing.join(&name)) {
            kept_both.push((child, moved.path));
        }
        kept_both.extend(moved.kept_both);
    }
    if way == Way::Move {
        remove_empty_folder(from)?;
    }
    Ok(Moved {
        path: existing.to_path_buf(),
        replaced: None,
        kept_both,
    })
}

/// Puts `from` at the free place `target`.
fn send(
    from: &Path,
    target: &Path,
    progress: &FileProgress,
    way: Way,
    route: Route,
) -> Result<(), FileError> {
    match (way, route) {
        (Way::Move, Route::AsWindowsSays) => match win::move_file(from, target) {
            Ok(()) => Ok(()),
            Err(ERROR_NOT_SAME_DEVICE) => copy_tree(from, target, progress, way),
            Err(code) => Err(win::error(code, from)),
        },
        (Way::Move, Route::ThroughCopy)
        | (Way::Copy, Route::AsWindowsSays | Route::ThroughCopy) => {
            copy_tree(from, target, progress, way)
        }
    }
}

/// Copies `from` to the free place `target`, file by file. For a move, each original file is deleted as soon as its
/// copy is complete, and each folder once emptied. A link is not copied (a symlink needs a privilege to make again):
/// it stays where it is, and the action ends there.
///
/// shortcut: one stack frame per folder level, as the permanent delete.
pub(super) fn copy_tree(
    from: &Path,
    target: &Path,
    progress: &FileProgress,
    way: Way,
) -> Result<(), FileError> {
    copy_made(from, target, progress, way).map_err(|failed| failed.error)
}

/// [`copy_tree`], a failure saying whether the copy made the item at `target` ([`copy_to`] removes only that).
fn copy_made(
    from: &Path,
    target: &Path,
    progress: &FileProgress,
    way: Way,
) -> Result<(), CopyFailed> {
    let before = |error| CopyFailed { error, made: false };
    let after = |error| CopyFailed { error, made: true };
    if progress.stop.load(Ordering::Relaxed) {
        return Err(before(FileError::Stopped));
    }
    let source = win::metadata(from).map_err(|e| before(win::io_error(&e, from)))?;
    if source.file_type().is_symlink() {
        return Err(before(FileError::Other(ERROR_NOT_SUPPORTED as i32)));
    }
    if !source.is_dir() {
        if let Err(error) = copy_file(from, target, progress) {
            // Windows refuses a taken place before writing; past that, what stands at `target` is this copy's half
            // file (Windows removes it itself, but not always over a network).
            let made = error != FileError::NameTaken && win::occupied(target);
            return Err(CopyFailed { error, made });
        }
        return match way {
            Way::Move => delete_copied_file(from).map_err(after),
            Way::Copy => Ok(()),
        };
    }
    // Listed before the copy's folder is made: were `target` inside `from` (a path the checks above missed), the list
    // would otherwise hold the new folder and the copy would never end.
    let children = names(from).map_err(before)?;
    make_folder(target).map_err(before)?;
    for name in children {
        copy_tree(&from.join(&name), &target.join(&name), progress, way).map_err(after)?;
    }
    match way {
        Way::Move => remove_empty_folder(from).map_err(after),
        Way::Copy => Ok(()),
    }
}

/// The names in the folder `folder`.
fn names(folder: &Path) -> Result<Vec<String>, FileError> {
    let mut names = Vec::new();
    Lister::new(folder)
        .list(folder, |child| names.push(child.name.to_owned()))
        .map_err(|e| win::io_error(&e, folder))?;
    Ok(names)
}

/// Makes the folder `folder`, never over an existing item, through the long form (a name Win32 would rewrite is made as
/// written).
fn make_folder(folder: &Path) -> Result<(), FileError> {
    let wide = win::long_path(folder)?;
    // SAFETY: `wide` is NUL-terminated and outlives the call; no security attributes (the folder inherits its parent's).
    if unsafe { CreateDirectoryW(wide.as_ptr(), null()) } == 0 {
        return Err(win::error(win::last_error(), folder));
    }
    Ok(())
}

/// Removes a folder a move emptied. Windows removes only an empty folder: one that is not means something new came in,
/// and it stays ([`FileError::Changed`]).
fn remove_empty_folder(folder: &Path) -> Result<(), FileError> {
    let wide = win::long_path(folder)?;
    // SAFETY: `wide` is NUL-terminated and outlives the call.
    if unsafe { RemoveDirectoryW(wide.as_ptr()) } == 0 {
        return Err(win::error(win::last_error(), folder));
    }
    Ok(())
}

/// A file copy's progress, read by [`on_progress`] on the copying thread.
struct Copying<'a> {
    progress: &'a FileProgress,
    /// What this file has added to `progress.done` so far.
    copied: Cell<u64>,
}

/// Copies one file to the free place `target`, never over an existing file. On a failure or a stop, Windows removes
/// the partial copy and its bytes leave `progress.done`.
fn copy_file(from: &Path, target: &Path, progress: &FileProgress) -> Result<(), FileError> {
    let source = win::long_path(from)?;
    let destination = win::long_path(target)?;
    let copying = Copying {
        progress,
        copied: Cell::new(0),
    };
    // SAFETY: both paths are NUL-terminated and outlive the call; `copying` outlives it too and is what `on_progress`
    // reads its data as; no cancel flag (the routine cancels).
    let copied = unsafe {
        CopyFileExW(
            source.as_ptr(),
            destination.as_ptr(),
            Some(on_progress),
            (&raw const copying).cast(),
            null_mut(),
            COPY_FILE_FAIL_IF_EXISTS,
        )
    } != 0;
    if copied {
        return Ok(());
    }
    let code = win::last_error();
    progress
        .done
        .fetch_sub(copying.copied.get(), Ordering::Relaxed);
    Err(match code {
        ERROR_DISK_FULL | ERROR_HANDLE_DISK_FULL => FileError::NoSpace {
            free: win::free_to_user(target),
            need: win::metadata(from).map_or(0, |meta| meta.len()),
        },
        // Windows does not say which side failed; the item the user acted on is the source.
        other => win::error(other, from),
    })
}

/// `CopyFileExW`'s progress routine: adds the new bytes, and cancels when the caller asked to stop.
#[allow(clippy::too_many_arguments)] // Windows' signature.
unsafe extern "system" fn on_progress(
    _total: i64,
    transferred: i64,
    _stream_size: i64,
    _stream_transferred: i64,
    _stream: u32,
    _reason: u32,
    _source: HANDLE,
    _destination: HANDLE,
    data: *const c_void,
) -> COPYPROGRESSROUTINE_PROGRESS {
    // SAFETY: `data` is the `Copying` `copy_file` passed, alive for the whole CopyFileExW call, which calls this
    // routine on its own thread.
    let copying = unsafe { &*data.cast::<Copying<'_>>() };
    let now = u64::try_from(transferred).unwrap_or(0);
    copying
        .progress
        .done
        .fetch_add(now.saturating_sub(copying.copied.get()), Ordering::Relaxed);
    copying.copied.set(now);
    if copying.progress.stop.load(Ordering::Relaxed) {
        PROGRESS_CANCEL
    } else {
        PROGRESS_CONTINUE
    }
}

/// The first name in `into` not taken, for `name` (a folder's name when `folder`, so no extension is split off). Taken
/// is checked here and again by the action itself, which never overwrites. Only «not found» counts as free: a place
/// that cannot be read, a name over NTFS's limit, or [`MAX_TRIES`] names all taken end the search with an error.
pub(super) fn free_name(
    into: &Path,
    name: &OsStr,
    folder: bool,
    naming: Naming,
) -> Result<PathBuf, FileError> {
    let name = name.to_string_lossy();
    let (stem, extension) = match name.rfind('.') {
        Some(dot) if dot > 0 && !folder => name.split_at(dot),
        Some(_) | None => (&*name, ""),
    };
    let base = match naming {
        Naming::Numbered => stem.to_owned(),
        Naming::Copy => format!("{stem}{COPY_SUFFIX}"),
    };
    let unnumbered = (naming == Naming::Copy).then(|| format!("{base}{extension}"));
    let numbered =
        (FIRST_NUMBER..FIRST_NUMBER + MAX_TRIES).map(|n| format!("{base} ({n}){extension}"));
    for candidate in unnumbered.into_iter().chain(numbered) {
        if candidate.encode_utf16().count() > MAX_NAME_UNITS {
            return Err(FileError::NameInvalid(NameProblem::TooLong));
        }
        let path = into.join(candidate);
        match win::metadata(&path) {
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(path),
            Err(e) => return Err(win::io_error(&e, &path)),
        }
    }
    Err(FileError::NameTaken)
}
