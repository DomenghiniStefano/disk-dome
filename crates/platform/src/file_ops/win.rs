//! The Win32 pieces the file actions share: an item's path in its long and plain forms, a handle on the item itself
//! (never what a link points to), Windows' error codes as [`FileError`], and the program holding a file (Restart
//! Manager).

use std::ffi::OsString;
use std::iter::once;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::{fs, io};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_CANCELLED, ERROR_DEV_NOT_EXIST,
    ERROR_DEVICE_NOT_CONNECTED, ERROR_DIR_NOT_EMPTY, ERROR_DISK_FULL, ERROR_FILE_EXISTS,
    ERROR_FILE_NOT_FOUND, ERROR_FILENAME_EXCED_RANGE, ERROR_HANDLE_DISK_FULL,
    ERROR_INVALID_PARAMETER, ERROR_LOCK_VIOLATION, ERROR_NOT_READY, ERROR_PATH_NOT_FOUND,
    ERROR_REQUEST_ABORTED, ERROR_SHARING_VIOLATION, ERROR_SUCCESS, GetLastError, HANDLE,
    INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CreateFileW, FILE_ATTRIBUTE_DIRECTORY,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_TAG_INFO, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_128, FILE_ID_INFO, FILE_NAME_NORMALIZED,
    FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    FileAttributeTagInfo, FileIdInfo, GetFileInformationByHandle, GetFileInformationByHandleEx,
    GetFinalPathNameByHandleW, MoveFileExW, OPEN_EXISTING, SYNCHRONIZE, VOLUME_NAME_DOS,
    VOLUME_NAME_GUID,
};
use windows_sys::Win32::System::RestartManager::{
    CCH_RM_SESSION_KEY, RM_PROCESS_INFO, RmEndSession, RmGetList, RmRegisterResources,
    RmStartSession,
};

use super::FileError;

const VERBATIM: &str = r"\\?\";
const VERBATIM_UNC: &str = r"\\?\UNC\";
const UNC: &str = r"\\";
const SLASH: u16 = b'/' as u16;
const BACKSLASH: u16 = b'\\' as u16;
const DOT: u16 = b'.' as u16;
/// Enough to read an item's identity.
const LOOK_ONLY: u32 = FILE_READ_ATTRIBUTES | SYNCHRONIZE;
/// Looking never gets in anybody's way.
const SHARE_ALL: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
/// The longest path Windows has, in UTF-16 units, and its NUL.
const LONGEST_PATH: usize = 32_768;
/// A reparse tag with this bit names another place (a symlink, a junction, a mount point): never gone through
/// (`IsReparseTagNameSurrogate`, winnt.h). Other reparse points (OneDrive's placeholders) hold their own content.
const NAME_SURROGATE: u32 = 0x2000_0000;
/// No `MOVEFILE_REPLACE_EXISTING`: a move never overwrites. No `MOVEFILE_COPY_ALLOWED`: it never copies and deletes
/// behind our back, so another volume answers `ERROR_NOT_SAME_DEVICE`.
const MOVE_ONLY: u32 = 0;

/// The answer to a path the actions refuse, as Windows words it.
pub(super) fn invalid() -> FileError {
    FileError::Other(ERROR_INVALID_PARAMETER as i32)
}

/// Absolute, without a `.` or `..` name anywhere and without a NUL. The long form `\\?\` takes `.` and `..`
/// literally; a NUL would end the path early for Windows, so the action would reach a shorter path; a relative path for
/// a file action is a caller's bug, never a guess about the working folder. Read on the raw units: `components()`
/// drops a `.` in the middle of a plain path.
fn well_formed(path: &Path) -> bool {
    let units: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .map(|u| if u == SLASH { BACKSLASH } else { u })
        .collect();
    path.is_absolute()
        && !units.contains(&0)
        && !units
            .split(|&u| u == BACKSLASH)
            .any(|name| name == [DOT] || name == [DOT, DOT])
}

/// The folder an item sits in. Every action works on an item, never on a volume's root. `Err` before anything
/// touches the disk.
pub(super) fn item_parent(path: &Path) -> Result<&Path, FileError> {
    match path.parent() {
        Some(parent) if well_formed(path) && path.file_name().is_some() => Ok(parent),
        Some(_) | None => Err(invalid()),
    }
}

/// The item's metadata read through the long form, so a name Win32 would rewrite (`a.`, `NUL.txt`) is read as itself;
/// a link is read as the link.
pub(super) fn metadata(path: &Path) -> io::Result<fs::Metadata> {
    let wide = long_path(path)
        .map_err(|_| io::Error::from_raw_os_error(ERROR_INVALID_PARAMETER as i32))?;
    fs::symlink_metadata(PathBuf::from(OsString::from_wide(&wide[..wide.len() - 1])))
}

/// Whether an item is at `path` (read as itself, see [`metadata`]). Any answer but «not found» counts as there, so a
/// place that cannot be read is never taken for free.
pub(super) fn occupied(path: &Path) -> bool {
    match metadata(path) {
        Ok(_) => true,
        Err(e) => e.kind() != io::ErrorKind::NotFound,
    }
}

/// A file's identity: its volume's serial and its id there, read from an open handle. Two paths name the same item
/// when these match, whatever their spelling (an 8.3 name, a `subst` drive, a junction, a share of this PC).
#[derive(Debug, Clone, Copy)]
pub(super) struct FileId {
    pub volume: u64,
    id: [u8; 16],
}

/// The id some network file systems answer for every file: it tells nothing, so it never matches, even itself.
const UNKNOWN_ID: [u8; 16] = [0; 16];

impl FileId {
    /// Whether this id names one item; the id some network file systems answer for every file tells nothing.
    pub fn tells(self) -> bool {
        self.id != UNKNOWN_ID
    }

    /// The id a network file system that tells nothing answers, for the tests.
    #[cfg(test)]
    pub fn unknown() -> Self {
        Self {
            volume: 0,
            id: UNKNOWN_ID,
        }
    }
}

impl PartialEq for FileId {
    fn eq(&self, other: &Self) -> bool {
        self.id != UNKNOWN_ID && self.volume == other.volume && self.id == other.id
    }
}

/// The identity of the item `path` names, a link as the link.
pub(super) fn item_id(path: &Path) -> Result<FileId, FileError> {
    let wide = long_path(path)?;
    Handle::open(&wide, LOOK_ONLY, SHARE_ALL)
        .and_then(|item| item.id())
        .map_err(|e| error(e, path))
}

/// The identity of what `path` resolves to, links followed.
pub(super) fn target_id(path: &Path) -> Result<FileId, FileError> {
    let wide = long_path(path)?;
    Handle::open_target(&wide, LOOK_ONLY, SHARE_ALL)
        .and_then(|item| item.id())
        .map_err(|e| error(e, path))
}

/// The identities of the folder `path` resolves to and of every folder above it, nearest first: what an item placed in
/// `path` really sits in. A folder above that cannot be read is left out (an item there could not be acted on either).
pub(super) fn ancestry(path: &Path) -> Result<Vec<FileId>, FileError> {
    let wide = long_path(path)?;
    let folder = Handle::open_target(&wide, LOOK_ONLY, SHARE_ALL).map_err(|e| error(e, path))?;
    let own = folder.id().map_err(|e| error(e, path))?;
    let resolved = folder.final_path().map_err(|e| error(e, path))?;
    Ok(once(own)
        .chain(
            resolved
                .ancestors()
                .skip(1)
                .filter_map(|above| target_id(above).ok()),
        )
        .collect())
}

/// Where the folder `path` really is, links resolved (`\\?\C:\…`).
pub(super) fn resolved(path: &Path) -> Result<PathBuf, FileError> {
    let wide = long_path(path)?;
    Handle::open_target(&wide, LOOK_ONLY, SHARE_ALL)
        .and_then(|folder| folder.final_path())
        .map_err(|e| error(e, path))
}

fn starts_with(units: &[u16], prefix: &str) -> bool {
    units
        .iter()
        .copied()
        .take(prefix.len())
        .eq(prefix.encode_utf16())
}

/// `path` in the long form Windows takes past 260 characters (`\\?\C:\…`, `\\?\UNC\server\share\…`), NUL-terminated.
pub(super) fn long_path(path: &Path) -> Result<Vec<u16>, FileError> {
    if !well_formed(path) {
        return Err(invalid());
    }
    let units: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .map(|u| if u == SLASH { BACKSLASH } else { u })
        .collect();
    let (prefix, rest) = if starts_with(&units, VERBATIM) {
        ("", &units[..])
    } else if starts_with(&units, UNC) {
        (VERBATIM_UNC, &units[UNC.len()..])
    } else {
        (VERBATIM, &units[..])
    };
    Ok(prefix
        .encode_utf16()
        .chain(rest.iter().copied())
        .chain(once(0))
        .collect())
}

/// `path` in its plain form (`C:\…`, `\\server\share\…`), as the shell and the Recycle Bin's records write it.
pub(crate) fn plain_units(path: &Path) -> Vec<u16> {
    let units: Vec<u16> = path.as_os_str().encode_wide().collect();
    if starts_with(&units, VERBATIM_UNC) {
        UNC.encode_utf16()
            .chain(units[VERBATIM_UNC.len()..].iter().copied())
            .collect()
    } else if starts_with(&units, VERBATIM) {
        units[VERBATIM.len()..].to_vec()
    } else {
        units
    }
}

pub(super) fn plain(path: &Path) -> PathBuf {
    PathBuf::from(OsString::from_wide(&plain_units(path)))
}

/// The same place for Windows: plain forms compared with case ignored, as NTFS names are, either separator, a final
/// one or not.
pub(super) fn same_path(a: &Path, b: &Path) -> bool {
    let text = |path: &Path| {
        plain(path)
            .to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase()
    };
    text(a) == text(b)
}

pub(crate) fn nul_terminated(units: &[u16]) -> Vec<u16> {
    units.iter().copied().chain(once(0)).collect()
}

/// The last error of this thread.
pub(crate) fn last_error() -> u32 {
    // SAFETY: no arguments; reads this thread's last error.
    unsafe { GetLastError() }
}

/// An item's attributes, read from its own handle.
#[derive(Debug, Clone, Copy)]
pub(super) struct Attributes {
    /// `FILE_ATTRIBUTE_*`.
    pub bits: u32,
    pub tag: u32,
}

impl Attributes {
    /// A symlink, a junction or a mount point: the item is the link, and nothing goes through it.
    pub fn is_link(self) -> bool {
        self.bits & FILE_ATTRIBUTE_REPARSE_POINT != 0 && self.tag & NAME_SURROGATE != 0
    }

    /// A folder whose content is its own (not a link to another place).
    pub fn is_real_folder(self) -> bool {
        self.bits & FILE_ATTRIBUTE_DIRECTORY != 0 && !self.is_link()
    }

    /// A file, not a folder and not a link.
    pub fn is_plain_file(self) -> bool {
        self.bits & FILE_ATTRIBUTE_DIRECTORY == 0 && !self.is_link()
    }
}

/// A handle closed on drop.
pub(super) struct Handle(HANDLE);

impl Handle {
    /// Opens the item `wide` names itself: a link is opened as the link (`FILE_FLAG_OPEN_REPARSE_POINT`), never what
    /// it points to. `FILE_FLAG_BACKUP_SEMANTICS` only lets a folder be opened: without the backup privilege, which
    /// DiskDome never asks for, it grants no right.
    pub fn open(wide: &[u16], access: u32, share: u32) -> Result<Self, u32> {
        Self::create(
            wide,
            access,
            share,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
        )
    }

    /// Opens what `wide` resolves to, links followed: only to read what a folder really is ([`ancestry`]).
    pub fn open_target(wide: &[u16], access: u32, share: u32) -> Result<Self, u32> {
        Self::create(wide, access, share, FILE_FLAG_BACKUP_SEMANTICS)
    }

    fn create(wide: &[u16], access: u32, share: u32, flags: u32) -> Result<Self, u32> {
        // SAFETY: `wide` is NUL-terminated and outlives the call; no security attributes, no template.
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                access,
                share,
                null(),
                OPEN_EXISTING,
                flags,
                null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            Err(last_error())
        } else {
            Ok(Self(handle))
        }
    }

    pub fn raw(&self) -> HANDLE {
        self.0
    }

    /// The attributes and reparse tag of the opened item (the handle needs `FILE_READ_ATTRIBUTES`).
    pub fn attributes(&self) -> Result<Attributes, u32> {
        let mut info = FILE_ATTRIBUTE_TAG_INFO {
            FileAttributes: 0,
            ReparseTag: 0,
        };
        // SAFETY: the handle is open; `info` is the structure the class asks for, with its size.
        let ok = unsafe {
            GetFileInformationByHandleEx(
                self.0,
                FileAttributeTagInfo,
                (&raw mut info).cast(),
                size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32,
            )
        };
        if ok == 0 {
            return Err(last_error());
        }
        Ok(Attributes {
            bits: info.FileAttributes,
            tag: info.ReparseTag,
        })
    }

    /// The opened item's identity: `FileIdInfo` (128-bit ids, ReFS too), or the classic 64-bit index where the file
    /// system does not answer it.
    pub fn id(&self) -> Result<FileId, u32> {
        let mut info = FILE_ID_INFO {
            VolumeSerialNumber: 0,
            FileId: FILE_ID_128 {
                Identifier: [0; 16],
            },
        };
        // SAFETY: the handle is open; `info` is the structure the class asks for, with its size.
        let ok = unsafe {
            GetFileInformationByHandleEx(
                self.0,
                FileIdInfo,
                (&raw mut info).cast(),
                size_of::<FILE_ID_INFO>() as u32,
            )
        } != 0;
        if ok {
            return Ok(FileId {
                volume: info.VolumeSerialNumber,
                id: info.FileId.Identifier,
            });
        }
        let mut classic = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: the handle is open; `classic` receives the structure.
        if unsafe { GetFileInformationByHandle(self.0, &mut classic) } == 0 {
            return Err(last_error());
        }
        let index = (u64::from(classic.nFileIndexHigh) << 32) | u64::from(classic.nFileIndexLow);
        let mut id = [0; 16];
        id[..size_of::<u64>()].copy_from_slice(&index.to_le_bytes());
        Ok(FileId {
            volume: u64::from(classic.dwVolumeSerialNumber),
            id,
        })
    }

    /// Where the opened item really is, links resolved: `\\?\C:\…`, or `\\?\Volume{…}\…` on a volume without a letter.
    pub fn final_path(&self) -> Result<PathBuf, u32> {
        let mut buffer = vec![0u16; LONGEST_PATH];
        for flags in [VOLUME_NAME_DOS, VOLUME_NAME_GUID] {
            // SAFETY: the handle is open; `buffer` holds the length passed.
            let len = unsafe {
                GetFinalPathNameByHandleW(
                    self.0,
                    buffer.as_mut_ptr(),
                    LONGEST_PATH as u32,
                    flags | FILE_NAME_NORMALIZED,
                )
            } as usize;
            if len > 0 && len < LONGEST_PATH {
                return Ok(PathBuf::from(OsString::from_wide(&buffer[..len])));
            }
        }
        Err(last_error())
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle came from CreateFileW and is closed once.
        unsafe { CloseHandle(self.0) };
    }
}

/// Renames or moves `from` to `to` on one volume. A link moves as the link. Never overwrites, never copies.
pub(super) fn move_file(from: &Path, to: &Path) -> Result<(), u32> {
    let (Ok(from), Ok(to)) = (long_path(from), long_path(to)) else {
        return Err(ERROR_INVALID_PARAMETER);
    };
    // SAFETY: both paths are NUL-terminated and outlive the call.
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVE_ONLY) } == 0 {
        Err(last_error())
    } else {
        Ok(())
    }
}

/// Windows' error `code` for the action on `path`, as § 6.14's codes.
pub(crate) fn error(code: u32, path: &Path) -> FileError {
    match code {
        ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION => FileError::InUse { by: holder(path) },
        ERROR_ACCESS_DENIED => FileError::AccessDenied,
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => FileError::NotFound,
        ERROR_FILE_EXISTS | ERROR_ALREADY_EXISTS => FileError::NameTaken,
        ERROR_FILENAME_EXCED_RANGE => FileError::PathTooLong,
        ERROR_NOT_READY | ERROR_DEV_NOT_EXIST | ERROR_DEVICE_NOT_CONNECTED => FileError::VolumeGone,
        ERROR_DISK_FULL | ERROR_HANDLE_DISK_FULL => FileError::NoSpace {
            free: free_to_user(path),
            need: 0,
        },
        ERROR_DIR_NOT_EMPTY => FileError::Changed,
        ERROR_REQUEST_ABORTED | ERROR_CANCELLED => FileError::Stopped,
        other => FileError::Other(other as i32),
    }
}

/// An I/O error of `std` for the action on `path`.
pub(super) fn io_error(e: &io::Error, path: &Path) -> FileError {
    match e.raw_os_error().and_then(|code| u32::try_from(code).ok()) {
        Some(code) => error(code, path),
        None => FileError::Other(0),
    }
}

/// The bytes this user may still write on the volume of `path`'s folder; 0 when Windows cannot say.
pub(super) fn free_to_user(path: &Path) -> u64 {
    path.parent()
        .and_then(|folder| crate::volume_space(&plain(folder).to_string_lossy()))
        .map_or(0, |space| space.free_to_user)
}

/// The program holding the file `path`, by Restart Manager: the name Windows shows for it («Steam»), `None` when it
/// cannot tell (a folder, a service, a program of another user).
fn holder(path: &Path) -> Option<String> {
    let mut session = 0u32;
    let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
    // SAFETY: `session` and `key` (of the length the function asks for) receive the new session.
    if unsafe { RmStartSession(&mut session, 0, key.as_mut_ptr()) } != ERROR_SUCCESS {
        return None;
    }
    let name = session_holder(session, path);
    // SAFETY: the session started above, ended once.
    unsafe { RmEndSession(session) };
    name
}

fn session_holder(session: u32, path: &Path) -> Option<String> {
    let file = nul_terminated(&plain_units(path));
    let files = [file.as_ptr()];
    // SAFETY: one NUL-terminated name, alive for the call; no applications or services.
    let registered =
        unsafe { RmRegisterResources(session, 1, files.as_ptr(), 0, null(), 0, null()) };
    if registered != ERROR_SUCCESS {
        return None;
    }
    let (mut needed, mut count, mut reasons) = (0u32, 0u32, 0u32);
    // SAFETY: a size query: no array, `needed` receives the count.
    unsafe { RmGetList(session, &mut needed, &mut count, null_mut(), &mut reasons) };
    let mut apps = vec![RM_PROCESS_INFO::default(); needed as usize];
    count = needed;
    // SAFETY: `apps` holds `count` entries, as passed.
    let listed = unsafe {
        RmGetList(
            session,
            &mut needed,
            &mut count,
            apps.as_mut_ptr(),
            &mut reasons,
        )
    };
    if listed != ERROR_SUCCESS || count == 0 {
        return None;
    }
    let name = &apps.first()?.strAppName;
    let len = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    Some(String::from_utf16_lossy(&name[..len])).filter(|name| !name.is_empty())
}
