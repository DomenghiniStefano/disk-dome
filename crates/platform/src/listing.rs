//! Listing a folder for the directory walk (`diskdome-scan-fs`, `docs/architecture.md` › Crates): each item's name,
//! kind, size, time and attributes, and on NTFS the record number every name of one file shares, so the walk can
//! count a file with several names (hard links) once. On NTFS the folder is read with
//! `GetFileInformationByHandleEx(FileIdExtdDirectoryInfo)`, faster than `std::fs::read_dir` and with the file's id
//! and reparse tag in each item; elsewhere with `std::fs`, without ids. Not `FileIdBothDirectoryInfo`: it also returns
//! the 8.3 short names, which NTFS looks up for every item, and made the walk of `C:\Windows` 2.4× slower than
//! `read_dir` (3.5 s against 1.3 s warm).

use std::fs;
use std::io;
use std::path::Path;
use std::time::SystemTime;

/// What a listed item is. A symlink or a junction is a [`ItemKind::Link`], never followed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    File,
    Dir,
    Link,
}

/// One item of a folder, valid for the call that receives it.
#[derive(Debug, Clone, Copy)]
pub struct Item<'a> {
    pub name: &'a str,
    pub kind: ItemKind,
    /// The logical size, as the folder reports it.
    pub size: u64,
    /// Last modification, `None` when unknown.
    pub modified: Option<SystemTime>,
    /// Creation, `None` when unknown (some Unix file systems keep none).
    pub created: Option<SystemTime>,
    /// Windows' `FILE_ATTRIBUTE_*` bits as the API reports them; 0 on other systems.
    pub attributes: u32,
    /// The NTFS record number of the file: the same for every name of one file. `None` off NTFS.
    pub record: Option<u32>,
}

/// Lists the folders of one walk. Each walker thread takes its own clone: it keeps the buffers it reuses.
#[derive(Debug, Clone, Default)]
pub struct Lister {
    /// The walk's volume is NTFS: its file ids are record numbers.
    #[cfg(windows)]
    records: bool,
    #[cfg(windows)]
    buffer: Vec<u64>,
    #[cfg(windows)]
    name: String,
}

impl Lister {
    /// A lister for the folders under `root`, all on `root`'s volume (the walk follows no link to another one).
    #[cfg(windows)]
    pub fn new(root: &Path) -> Self {
        Self {
            records: imp::is_ntfs(root),
            ..Self::default()
        }
    }

    /// A lister for the folders under `root`.
    #[cfg(not(windows))]
    pub fn new(_root: &Path) -> Self {
        Self::default()
    }

    /// Calls `each` for every item of `dir` (`.` and `..` left out). `Err` when the folder cannot be opened or its
    /// listing stops early; the items read until then have been given.
    pub fn list(&mut self, dir: &Path, mut each: impl FnMut(&Item<'_>)) -> io::Result<()> {
        #[cfg(windows)]
        if self.records {
            return imp::list(dir, &mut self.buffer, &mut self.name, &mut each);
        }
        list_std(dir, &mut each)
    }
}

/// The portable listing: `std::fs`, whose items on Windows come from the folder itself, without opening each file.
fn list_std(dir: &Path, each: &mut dyn FnMut(&Item<'_>)) -> io::Result<()> {
    for entry in fs::read_dir(dir)?.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let kind = if kind.is_symlink() {
            ItemKind::Link
        } else if kind.is_dir() {
            ItemKind::Dir
        } else {
            ItemKind::File
        };
        let meta = entry.metadata().ok();
        // A temporary per item, not kept: the walk copies the bytes into its names page.
        let name = entry.file_name();
        let name = name.to_string_lossy();
        each(&Item {
            name: &name,
            kind,
            size: meta.as_ref().map_or(0, fs::Metadata::len),
            modified: meta.as_ref().and_then(|m| m.modified().ok()),
            created: meta.as_ref().and_then(|m| m.created().ok()),
            attributes: meta.as_ref().map_or(0, attributes),
            record: None,
        });
    }
    Ok(())
}

#[cfg(windows)]
fn attributes(meta: &fs::Metadata) -> u32 {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes()
}

#[cfg(not(windows))]
fn attributes(_meta: &fs::Metadata) -> u32 {
    0
}

#[cfg(windows)]
mod imp {
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::mem::offset_of;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use std::path::Path;
    use std::ptr::null_mut;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use windows_sys::Win32::Foundation::ERROR_NO_MORE_FILES;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_ID_128, FILE_ID_EXTD_DIR_INFO, FILE_LIST_DIRECTORY, FILE_SHARE_DELETE,
        FILE_SHARE_READ, FILE_SHARE_WRITE, FileIdExtdDirectoryInfo, GetFileInformationByHandleEx,
        GetVolumeInformationByHandleW, SYNCHRONIZE,
    };

    use super::{Item, ItemKind};
    use crate::{FILETIME_STEPS_PER_SECOND, UNIX_FROM_1601};

    /// The listing buffer, in `u64`s so the records' 8-byte fields are aligned: 64 KiB, the most one call returns
    /// over SMB, many items per call on a local drive.
    const BUFFER_WORDS: usize = 64 * 1024 / size_of::<u64>();
    /// Where a record's name starts: the fixed part before it.
    const NAME_AT: usize = offset_of!(FILE_ID_EXTD_DIR_INFO, FileName);
    /// A reparse tag with this bit names another place (a symlink, a junction, a mount point): the walk lists it and
    /// does not follow it, as `std::fs::FileType::is_symlink` (`IsReparseTagNameSurrogate`, winnt.h).
    const NAME_SURROGATE: u32 = 0x2000_0000;
    /// An NTFS file id: the record number in the low 48 bits, its sequence number above.
    const RECORD_MASK: u64 = 0x0000_FFFF_FFFF_FFFF;
    /// A file system name's buffer: `MAX_PATH + 1`, as `GetVolumeInformationByHandleW` asks.
    const NAME_LEN: usize = 261;
    const DOT: u16 = b'.' as u16;
    const NANOS_PER_STEP: u64 = 100;

    /// Opens a folder for listing only: nothing is read from its files, nothing changes on disk.
    fn open_dir(dir: &Path) -> io::Result<File> {
        OpenOptions::new()
            .access_mode(FILE_LIST_DIRECTORY | SYNCHRONIZE)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(dir)
    }

    /// Whether the volume holding `root` is NTFS, whose file ids are record numbers (a dense index). Other file
    /// systems' ids are not: FAT derives them from positions on the disk, ReFS's are 128-bit.
    pub(super) fn is_ntfs(root: &Path) -> bool {
        let Ok(dir) = open_dir(root) else {
            return false;
        };
        let mut name = [0u16; NAME_LEN];
        // SAFETY: the handle is open for the call; only the file system's name is asked for, into `name` of the
        // length passed; the outputs not wanted are null, as the function allows.
        let ok = unsafe {
            GetVolumeInformationByHandleW(
                dir.as_raw_handle(),
                null_mut(),
                0,
                null_mut(),
                null_mut(),
                null_mut(),
                name.as_mut_ptr(),
                NAME_LEN as u32,
            )
        };
        let len = name.iter().position(|&c| c == 0).unwrap_or(NAME_LEN);
        ok != 0 && String::from_utf16_lossy(&name[..len]) == "NTFS"
    }

    /// Lists `dir` with each file's record number, reusing `buffer` and `name` across folders.
    pub(super) fn list(
        dir: &Path,
        buffer: &mut Vec<u64>,
        name: &mut String,
        each: &mut dyn FnMut(&Item<'_>),
    ) -> io::Result<()> {
        let dir = open_dir(dir)?;
        if buffer.is_empty() {
            buffer.resize(BUFFER_WORDS, 0);
        }
        let bytes = buffer.len() * size_of::<u64>();
        loop {
            // SAFETY: the handle is open; the buffer is `buffer`, of the size passed. Each call continues where the
            // previous one stopped, until `ERROR_NO_MORE_FILES`.
            let ok = unsafe {
                GetFileInformationByHandleEx(
                    dir.as_raw_handle(),
                    FileIdExtdDirectoryInfo,
                    buffer.as_mut_ptr().cast(),
                    bytes as u32,
                )
            };
            if ok == 0 {
                let error = io::Error::last_os_error();
                return if error.raw_os_error() == Some(ERROR_NO_MORE_FILES as i32) {
                    Ok(())
                } else {
                    Err(error)
                };
            }
            let base = buffer.as_ptr().cast::<u8>();
            let mut at = 0usize;
            loop {
                if at + NAME_AT > bytes {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                let mut info = FILE_ID_EXTD_DIR_INFO::default();
                // SAFETY: the record's fixed part lies inside the buffer (checked above) and is copied byte by byte
                // into a structure of that layout, so no alignment is assumed.
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        base.add(at),
                        (&raw mut info).cast::<u8>(),
                        NAME_AT,
                    );
                }
                let units = info.FileNameLength as usize / size_of::<u16>();
                if at + NAME_AT + units * size_of::<u16>() > bytes {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                let start = at + NAME_AT;
                // SAFETY: the name's `units` UTF-16 units lie inside the buffer (checked above); each is read
                // without assuming alignment.
                let unit = |k: usize| unsafe {
                    base.add(start + k * size_of::<u16>())
                        .cast::<u16>()
                        .read_unaligned()
                };
                let dots = (units == 1 && unit(0) == DOT)
                    || (units == 2 && unit(0) == DOT && unit(1) == DOT);
                if !dots {
                    name.clear();
                    name.extend(
                        char::decode_utf16((0..units).map(unit))
                            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)),
                    );
                    each(&item(&info, name.as_str()));
                }
                if info.NextEntryOffset == 0 {
                    break;
                }
                at += info.NextEntryOffset as usize;
            }
        }
    }

    /// One record as an [`Item`].
    fn item<'a>(info: &FILE_ID_EXTD_DIR_INFO, name: &'a str) -> Item<'a> {
        let a = info.FileAttributes;
        let kind = if a & FILE_ATTRIBUTE_REPARSE_POINT != 0
            && info.ReparsePointTag & NAME_SURROGATE != 0
        {
            ItemKind::Link
        } else if a & FILE_ATTRIBUTE_DIRECTORY != 0 {
            ItemKind::Dir
        } else {
            ItemKind::File
        };
        Item {
            name,
            kind,
            size: u64::try_from(info.EndOfFile).unwrap_or(0),
            modified: system_time(info.LastWriteTime),
            created: system_time(info.CreationTime),
            attributes: a,
            record: u32::try_from(record_number(&info.FileId)).ok(),
        }
    }

    /// The record number in a 128-bit file id: on NTFS the id is the 64-bit file reference, little-endian, in its
    /// first 8 bytes.
    fn record_number(id: &FILE_ID_128) -> u64 {
        let mut low = [0u8; size_of::<u64>()];
        low.copy_from_slice(&id.Identifier[..size_of::<u64>()]);
        u64::from_le_bytes(low) & RECORD_MASK
    }

    /// A FILETIME (100 ns steps since 1601) as a time; `None` before 1970, which the walk stores as unknown anyway.
    fn system_time(filetime: i64) -> Option<SystemTime> {
        let steps = u64::try_from(filetime).ok()?;
        let seconds = (steps / FILETIME_STEPS_PER_SECOND).checked_sub(UNIX_FROM_1601)?;
        let nanos = (steps % FILETIME_STEPS_PER_SECOND) * NANOS_PER_STEP;
        UNIX_EPOCH.checked_add(Duration::new(seconds, nanos as u32))
    }
}
