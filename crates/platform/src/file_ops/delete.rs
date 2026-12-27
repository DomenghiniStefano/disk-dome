//! Permanent delete (`docs/screens.md` § 6.4 point 2, rule 3). Each item is opened as itself, never through a link,
//! and deleted through that same handle, so what is checked is what is deleted: a junction, a symlink or a mount point
//! is deleted as the link, and what it points to stays. A folder is held open without sharing delete while its content
//! goes, so nobody can swap it for a link meanwhile.

use std::path::Path;
use std::sync::atomic::Ordering;

use windows_sys::Win32::Foundation::{ERROR_INVALID_PARAMETER, ERROR_NOT_SUPPORTED};
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, FILE_ATTRIBUTE_ARCHIVE, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_NORMAL,
    FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_SYSTEM, FILE_BASIC_INFO, FILE_DISPOSITION_FLAG_DELETE,
    FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE, FILE_DISPOSITION_FLAG_POSIX_SEMANTICS,
    FILE_DISPOSITION_INFO, FILE_DISPOSITION_INFO_EX, FILE_INFO_BY_HANDLE_CLASS,
    FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    FILE_WRITE_ATTRIBUTES, FileBasicInfo, FileDispositionInfo, FileDispositionInfoEx,
    GetFileSizeEx, SYNCHRONIZE, SetFileInformationByHandle,
};

use super::win::{self, Handle};
use super::{FileError, FileProgress};
use crate::listing::Lister;

/// Enough to read the item's kind and delete it, nothing more.
const DELETE_ACCESS: u32 = DELETE | FILE_READ_ATTRIBUTES | SYNCHRONIZE;
/// Others may go on reading and writing the item, but not rename or delete it: it cannot be swapped while held.
const HELD: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE;
/// The attributes a file system without the extended delete keeps (FAT, exFAT), read-only included.
const FAT_ATTRIBUTES: u32 = FILE_ATTRIBUTE_READONLY
    | FILE_ATTRIBUTE_HIDDEN
    | FILE_ATTRIBUTE_SYSTEM
    | FILE_ATTRIBUTE_ARCHIVE;
/// The name goes at once (POSIX), even if another program holds the file with delete shared; read-only does not
/// stop it, as in File Explorer.
const DELETE_NOW: FILE_DISPOSITION_INFO_EX = FILE_DISPOSITION_INFO_EX {
    Flags: FILE_DISPOSITION_FLAG_DELETE
        | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS
        | FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE,
};

/// Deletes `path` for good, folders with their whole content, links as links. Stops at the first item that fails, or
/// when `progress.stop` is set, and says why: what was deleted until then is gone, the rest stays. Adds each file's
/// size to `progress.done`. The interface calls it only after the confirmation of § 6.4.
pub fn delete_permanently(path: &Path, progress: &FileProgress) -> Result<(), FileError> {
    let parent = win::item_parent(path)?;
    let mut lister = Lister::new(parent);
    delete_entry(path, &mut lister, progress)
}

/// shortcut: one stack frame per folder level; a tree thousands of levels deep would overflow the worker's stack,
/// move to an explicit stack if one is ever seen.
fn delete_entry(
    path: &Path,
    lister: &mut Lister,
    progress: &FileProgress,
) -> Result<(), FileError> {
    if progress.stop.load(Ordering::Relaxed) {
        return Err(FileError::Stopped);
    }
    let wide = win::long_path(path)?;
    let item = Handle::open(&wide, DELETE_ACCESS, HELD).map_err(|e| win::error(e, path))?;
    let attributes = item.attributes().map_err(|e| win::error(e, path))?;
    let mut bytes = 0;
    if attributes.is_real_folder() {
        let mut names = Vec::new();
        lister
            .list(path, |child| names.push(child.name.to_owned()))
            .map_err(|e| win::io_error(&e, path))?;
        for name in names {
            delete_entry(&path.join(name), lister, progress)?;
        }
    } else {
        bytes = size(&item);
    }
    mark_deleted(&item, &wide, attributes.bits).map_err(|e| win::error(e, path))?;
    progress.done.fetch_add(bytes, Ordering::Relaxed);
    Ok(())
}

/// Deletes the one file `path` names, once its copy on another volume is complete ([`super::move_item`]). Anything
/// else found there (a folder, a link) means the source changed after the copy: it is left alone.
pub(super) fn delete_copied_file(path: &Path) -> Result<(), FileError> {
    let wide = win::long_path(path)?;
    let item = Handle::open(&wide, DELETE_ACCESS, HELD).map_err(|e| win::error(e, path))?;
    let attributes = item.attributes().map_err(|e| win::error(e, path))?;
    if !attributes.is_plain_file() {
        return Err(FileError::Changed);
    }
    mark_deleted(&item, &wide, attributes.bits).map_err(|e| win::error(e, path))
}

/// The file's size, for the progress; 0 when Windows cannot say.
fn size(item: &Handle) -> u64 {
    let mut size = 0i64;
    // SAFETY: the handle is open; `size` receives the length.
    let ok = unsafe { GetFileSizeEx(item.raw(), &mut size) } != 0;
    if ok {
        u64::try_from(size).unwrap_or(0)
    } else {
        0
    }
}

/// Deletes the item `item` holds (`wide` is its path, `bits` its attributes).
fn mark_deleted(item: &Handle, wide: &[u16], bits: u32) -> Result<(), u32> {
    if set_info(item, FileDispositionInfoEx, &DELETE_NOW) {
        return Ok(());
    }
    let code = win::last_error();
    if code != ERROR_INVALID_PARAMETER && code != ERROR_NOT_SUPPORTED {
        return Err(code);
    }
    // A file system without the extended form (FAT, exFAT): the classic one, which a read-only flag blocks. The flag
    // is cleared just before, and put back if the delete still fails, so a failure leaves the file as it was.
    let writer = if bits & FILE_ATTRIBUTE_READONLY != 0 {
        Some(clear_read_only(wide, bits)?)
    } else {
        None
    };
    if set_info(
        item,
        FileDispositionInfo,
        &FILE_DISPOSITION_INFO { DeleteFile: true },
    ) {
        return Ok(());
    }
    let code = win::last_error();
    if let Some(writer) = writer {
        set_attributes(&writer, bits);
    }
    Err(code)
}

fn clear_read_only(wide: &[u16], bits: u32) -> Result<Handle, u32> {
    // Delete shared: the deleting handle is open. The path cannot point elsewhere: that handle does not share delete.
    let writer = Handle::open(
        wide,
        FILE_WRITE_ATTRIBUTES | SYNCHRONIZE,
        FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
    )?;
    if set_attributes(&writer, bits & !FILE_ATTRIBUTE_READONLY) {
        Ok(writer)
    } else {
        Err(win::last_error())
    }
}

/// Sets the FAT attributes of `bits` on the item; the times stay (0 leaves each as it is).
fn set_attributes(item: &Handle, bits: u32) -> bool {
    let kept = bits & FAT_ATTRIBUTES;
    let info = FILE_BASIC_INFO {
        CreationTime: 0,
        LastAccessTime: 0,
        LastWriteTime: 0,
        ChangeTime: 0,
        FileAttributes: if kept == 0 {
            FILE_ATTRIBUTE_NORMAL
        } else {
            kept
        },
    };
    set_info(item, FileBasicInfo, &info)
}

fn set_info<T>(item: &Handle, class: FILE_INFO_BY_HANDLE_CLASS, info: &T) -> bool {
    // SAFETY: the handle is open; `info` is the structure `class` asks for, with its size, alive for the call.
    unsafe {
        SetFileInformationByHandle(
            item.raw(),
            class,
            (info as *const T).cast(),
            size_of::<T>() as u32,
        ) != 0
    }
}
