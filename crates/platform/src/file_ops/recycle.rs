//! The Recycle Bin (`docs/screens.md` § 6.4 point 1, § 6.5 Undo): sending an item there through the shell, whether it
//! fits, and putting it back. The shell's own delete (`SHFileOperationW`, the engine of `IFileOperation`, callable
//! without COM interfaces windows-sys does not have) never deletes for good without asking: a volume whose bin would
//! do so is refused before the call, and if Windows still decides an item is too large, its own warning asks the user
//! (`FOF_WANTNUKEWARNING`), whose «No» comes back as [`FileError::TooLargeForBin`]; an item the shell took without
//! leaving it in the bin is reported as [`FileError::NotRecycled`], never as recycled. The shell reads plain paths,
//! which Win32 rewrites (`a.` becomes `a`), so a path with a name Windows would rewrite is refused before it. Putting
//! an item back reads this user's records (`$I…` beside each `$R…`) as Windows' own «Restore» does.

use std::ffi::OsString;
use std::fs;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::{SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Foundation::{ERROR_SUCCESS, MAX_PATH};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, GetDriveTypeW, GetVolumeNameForVolumeMountPointW,
    GetVolumePathNameW,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW,
};
use windows_sys::Win32::UI::Shell::{
    FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMMKDIR, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING,
    SHCNE_UPDATEDIR, SHCNF_PATHW, SHChangeNotify, SHFILEOPSTRUCTW, SHFileOperationW,
};

use super::win;
use super::{FileError, Recycled, check_name};
use crate::com::Com;
use crate::elevated::mapping::User;
use crate::{FILETIME_STEPS_PER_SECOND, UNIX_FROM_1601};

/// To the bin, with no progress or error window. No `FOF_NOCONFIRMATION`: it would also answer «Yes» to Windows'
/// warning before an item it finds too large is deleted for good, so that question, and the delete confirmation when
/// the user turned it on in the bin's settings, still reach the user.
const RECYCLE_FLAGS: u16 =
    (FOF_ALLOWUNDO | FOF_SILENT | FOF_NOERRORUI | FOF_NOCONFIRMMKDIR | FOF_WANTNUKEWARNING) as u16;
/// The group policies of File Explorer, machine and user: `NoRecycleFiles` (every delete is for good) and
/// `RecycleBinSize` (the bin's maximum, a percentage of each volume, over the user's own setting).
const POLICIES: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";
/// Machine policy first: it wins over the user's.
const POLICY_HIVES: [HKEY; 2] = [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER];
const PERCENT: u64 = 100;
/// `GetDriveTypeW`'s answer for a fixed drive (WinBase.h; windows-sys keeps it behind a feature nothing else needs).
/// Only fixed drives have a Recycle Bin: a USB stick or a network folder deletes for good.
const DRIVE_FIXED: u32 = 3;
/// `\\?\Volume{GUID}\` and its NUL.
const VOLUME_NAME_LEN: usize = 50;
/// Where Windows keeps each volume's bin settings for this user.
const BIT_BUCKET: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume";
const MIB: u64 = 1024 * 1024;
/// shortcut: a volume whose bin was never opened has no `MaxCapacity` yet; Windows' default is about 5 % of it, read
/// as exactly 5 % here. A wrong guess is safe either way: too small offers the permanent delete with its confirmation,
/// too large meets Windows' own warning.
const DEFAULT_SHARE: u64 = 20;
const BIN: &str = "$Recycle.Bin";
const RECORD_PREFIX: &str = "$I";
const CONTENT_PREFIX: &str = "$R";
/// A record is a few hundred bytes; anything larger named `$I…` is not one.
const MAX_RECORD: u64 = 64 * 1024;
/// The shell stamps the record with its own reading of the clock, a moment after ours.
const CLOCK_SLACK: u64 = 2 * FILETIME_STEPS_PER_SECOND;
/// A FILETIME step is 100 ns.
const NANOS_PER_STEP: u64 = 100;

// The shell's own error codes, older than Win32's, which it still answers for some failures (`SHFileOperationW`).
const DE_ACCESSDENIEDSRC: i32 = 0x78;
const DE_INVALIDFILES: i32 = 0x7C;
const DE_ERROR_MAX: i32 = 0xB7;
const DE_UNKNOWN_PATH: i32 = 0x402;

// A record (`$I…`): version, size, deletion time, then the original path: 260 UTF-16 units up to Windows 8 (version
// 1), its length and then the path from Windows 10 (version 2).
const VERSION_VISTA: u64 = 1;
const VERSION_10: u64 = 2;
const TIME_AT: usize = 16;
const PATH_AT_VISTA: usize = 24;
const LENGTH_AT: usize = 24;
const PATH_AT_10: usize = 28;

/// Sends `path` to the Recycle Bin of its volume, never deleting it for good: a volume without a bin, or whose bin
/// deletes at once, answers [`FileError::TooLargeForBin`] and nothing is touched; so does an item Windows finds too
/// large once the user says «No» to its warning. Paths of 260 characters or more answer [`FileError::PathTooLong`]:
/// the shell cannot take them; so does a path holding a name Windows would rewrite ([`FileError::NameInvalid`]). If the
/// shell takes the item but the bin holds no record of it, Windows deleted it for good: [`FileError::NotRecycled`].
pub fn recycle(path: &Path) -> Result<Recycled, FileError> {
    let from = shell_path(path)?;
    win::metadata(path).map_err(|e| win::io_error(&e, path))?;
    if !fits_recycle_bin(path, 0) {
        return Err(FileError::TooLargeForBin);
    }
    let since = filetime_now();
    let mut operation = SHFILEOPSTRUCTW {
        hwnd: null_mut(),
        wFunc: FO_DELETE,
        pFrom: from.as_ptr(),
        pTo: null(),
        fFlags: RECYCLE_FLAGS,
        fAnyOperationsAborted: 0,
        hNameMappings: null_mut(),
        lpszProgressTitle: null(),
    };
    let result = {
        let _com = Com::join();
        // SAFETY: `operation` is a complete SHFILEOPSTRUCTW; `from` is double-NUL terminated (one item) and outlives
        // the call; no destination, no name mappings asked for.
        unsafe { SHFileOperationW(&mut operation) }
    };
    if operation.fAnyOperationsAborted != 0 {
        return Err(FileError::TooLargeForBin);
    }
    if result != 0 {
        return Err(shell_error(result, path));
    }
    if win::occupied(path) {
        return Err(FileError::Changed);
    }
    let original = win::plain(path);
    let deleted_at = user_bin(path)
        .and_then(|bin| newest_record(&bin, &original, since))
        .ok_or(FileError::NotRecycled)?;
    Ok(Recycled {
        original,
        deleted_at,
    })
}

/// Whether the Recycle Bin of `path`'s volume takes an item of `bytes` (§ 6.4 point 1: «too large for the Recycle
/// Bin»): a fixed drive, no policy turning the bin off, its bin not set to delete at once, and the item within the
/// bin's maximum size (the policy's, else the user's). A prediction: Windows decides at the delete itself, which
/// [`recycle`] guards.
pub fn fits_recycle_bin(path: &Path, bytes: u64) -> bool {
    shell_path(path).is_ok() && recycle_bin_limit(path).is_some_and(|max| bytes <= max)
}

/// The largest item the Recycle Bin of `path`'s volume takes, in bytes; `None` when that bin takes nothing (not a fixed
/// drive, a policy turning the bin off, its bin set to delete at once). Read once per volume by a caller that sorts
/// many items ([`fits_recycle_bin`] reads it for one): the registry and the volume's size, no walk.
pub fn recycle_bin_limit(path: &Path) -> Option<u64> {
    if policies("NoRecycleFiles").any(|on| on != 0) {
        return None;
    }
    let root = win::nul_terminated(&volume_root(path)?);
    // SAFETY: `root` is NUL-terminated and outlives the call.
    if unsafe { GetDriveTypeW(root.as_ptr()) } != DRIVE_FIXED {
        return None;
    }
    let key = bin_key(&root)?;
    if dword(HKEY_CURRENT_USER, &key, "NukeOnDelete").unwrap_or(0) != 0 {
        return None;
    }
    let capacity = || {
        crate::volume_space(&String::from_utf16_lossy(&root[..root.len() - 1]))
            .map_or(0, |space| space.capacity)
    };
    Some(
        match (
            policies("RecycleBinSize").next(),
            dword(HKEY_CURRENT_USER, &key, "MaxCapacity"),
        ) {
            (Some(percent), _) => capacity() / PERCENT * u64::from(percent),
            (None, Some(mib)) => u64::from(mib) * MIB,
            (None, None) => capacity() / DEFAULT_SHARE,
        },
    )
}

/// Puts a recycled item back where it was (§ 6.5 Undo), from this user's bin only. [`FileError::NotFound`] when the
/// bin no longer holds it (emptied, or the item restored already); [`FileError::Changed`] when something else now has
/// its place.
pub fn restore_recycled(item: &Recycled) -> Result<(), FileError> {
    if item.deleted_at == 0 {
        return Err(FileError::NotFound);
    }
    let bin = user_bin(&item.original).ok_or(FileError::NotFound)?;
    restore_from(&bin, item)
}

/// Puts `item` back from the bin folder `bin` (this user's folder in a `$Recycle.Bin`) as Windows' own «Restore»
/// does: its content moved back to where it was, never over anything, its folders made again if gone, then its record
/// removed. A record dated in the future is no record of a delete and is never followed.
pub(super) fn restore_from(bin: &Path, item: &Recycled) -> Result<(), FileError> {
    win::item_parent(&item.original)?;
    windows_names(&item.original)?;
    let record = records(bin)
        .into_iter()
        .find(|r| {
            r.deleted_at == item.deleted_at
                && dated_since(r.deleted_at, 0)
                && win::same_path(&r.original, &item.original)
        })
        .ok_or(FileError::NotFound)?;
    if let Some(folder) = item.original.parent() {
        fs::create_dir_all(folder).map_err(|e| win::io_error(&e, folder))?;
    }
    win::move_file(&record.content, &item.original).map_err(|code| {
        let error = win::error(code, &item.original);
        if error == FileError::NameTaken {
            FileError::Changed
        } else {
            error
        }
    })?;
    // The record of an item the bin no longer holds, which Windows' own restore removes too: left behind, it would
    // only show a ghost in the bin, so a failure here is not the user's to see.
    let _ = fs::remove_file(&record.info);
    for folder in [record.info.parent(), item.original.parent()]
        .into_iter()
        .flatten()
    {
        notify_changed(folder);
    }
    Ok(())
}

/// The shell's form of `path`: plain, under its 260-character limit, double-NUL terminated (a list of one item), and
/// only when Win32 reads that plain form as `path` itself ([`windows_names`]).
pub(super) fn shell_path(path: &Path) -> Result<Vec<u16>, FileError> {
    win::item_parent(path)?;
    windows_names(path)?;
    // The wildcards the shell would expand (`*`, `?`) are refused there with the other characters no name holds.
    let units = win::plain_units(path);
    if units.len() >= MAX_PATH as usize {
        return Err(FileError::PathTooLong);
    }
    Ok(units.into_iter().chain([0, 0]).collect())
}

/// Every name in `path` (its drive or share left aside) is one Win32 keeps as written. A plain path is rewritten
/// before it reaches the disk: a final dot or space is dropped (`a.` names `a`), a device name (`NUL.txt`) names the
/// device. Such a name exists only through the long form, and the shell, which reads plain paths, would act on another
/// item.
fn windows_names(path: &Path) -> Result<(), FileError> {
    path.components()
        .filter_map(|part| match part {
            Component::Normal(name) => Some(name),
            Component::Prefix(_)
            | Component::RootDir
            | Component::CurDir
            | Component::ParentDir => None,
        })
        .try_for_each(|name| check_name(&name.to_string_lossy()))
        .map_err(FileError::NameInvalid)
}

/// The shell's answer as an error: its own old codes first, then Win32's.
fn shell_error(code: i32, path: &Path) -> FileError {
    match code {
        DE_ACCESSDENIEDSRC => FileError::AccessDenied,
        DE_INVALIDFILES | DE_UNKNOWN_PATH => FileError::NotFound,
        DE_ERROR_MAX => FileError::PathTooLong,
        other => {
            u32::try_from(other).map_or(FileError::Other(other), |code| win::error(code, path))
        }
    }
}

/// Now, as a FILETIME.
fn filetime_now() -> u64 {
    let since_1970 = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    (since_1970.as_secs() + UNIX_FROM_1601) * FILETIME_STEPS_PER_SECOND
        + u64::from(since_1970.subsec_nanos()) / NANOS_PER_STEP
}

/// The root of the volume the item `path` sits on (`C:\`, or the folder a volume is mounted in), with its final
/// backslash. Read from the item's folder, links resolved: an item that is itself a junction would answer for the
/// link, and a folder reached through a junction to another drive (a USB stick) is on that drive. A volume Windows
/// names only by its GUID gives no root here: no bin, so nothing is recycled. A folder gone (an item to restore whose
/// folder was deleted since) is read by its text.
fn volume_root(path: &Path) -> Option<Vec<u16>> {
    let parent = path.parent()?;
    let folder = win::resolved(parent).unwrap_or_else(|_| parent.to_path_buf());
    let plain = win::nul_terminated(&win::plain_units(&folder));
    // The root is never longer than the path, plus a backslash.
    let mut root = vec![0u16; plain.len() + 1];
    // SAFETY: `plain` is NUL-terminated; `root` holds the length passed.
    let ok =
        unsafe { GetVolumePathNameW(plain.as_ptr(), root.as_mut_ptr(), root.len() as u32) } != 0;
    let len = root.iter().position(|&c| c == 0)?;
    (ok && len > 0).then(|| root[..len].to_vec())
}

/// The registry key of the bin settings of the volume at `root` (NUL-terminated), NUL-terminated.
fn bin_key(root: &[u16]) -> Option<Vec<u16>> {
    let mut name = [0u16; VOLUME_NAME_LEN];
    // SAFETY: `root` is NUL-terminated with its final backslash; `name` holds the length passed.
    let ok = unsafe {
        GetVolumeNameForVolumeMountPointW(root.as_ptr(), name.as_mut_ptr(), VOLUME_NAME_LEN as u32)
    } != 0;
    if !ok {
        return None;
    }
    let len = name.iter().position(|&c| c == 0).unwrap_or(VOLUME_NAME_LEN);
    let name = String::from_utf16_lossy(&name[..len]);
    let guid = name.get(name.find('{')?..=name.find('}')?)?;
    Some(
        format!(r"{BIT_BUCKET}\{guid}")
            .encode_utf16()
            .chain([0])
            .collect(),
    )
}

/// A DWORD value of the key `key` (NUL-terminated) under `hive`, `None` when it is not there.
fn dword(hive: HKEY, key: &[u16], value: &str) -> Option<u32> {
    let value: Vec<u16> = value.encode_utf16().chain([0]).collect();
    let mut data = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: both names are NUL-terminated; `data` holds the `size` bytes a DWORD needs; the type is not asked for.
    let read = unsafe {
        RegGetValueW(
            hive,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut data).cast(),
            &mut size,
        )
    };
    (read == ERROR_SUCCESS).then_some(data)
}

/// The File Explorer policy `value` as set, the machine's first, then the user's.
fn policies(value: &str) -> impl Iterator<Item = u32> {
    let key: Vec<u16> = POLICIES.encode_utf16().chain([0]).collect();
    POLICY_HIVES
        .into_iter()
        .filter_map(move |hive| dword(hive, &key, value))
}

/// The bin folder of `path`'s volume.
fn bin_folder(path: &Path) -> Option<PathBuf> {
    let root = volume_root(path)?;
    Some(PathBuf::from(OsString::from_wide(&root)).join(BIN))
}

/// This user's own folder in the bin of `path`'s volume (`$Recycle.Bin\<SID>`): the only one read, so a record another
/// user could write is never followed.
pub(super) fn user_bin(path: &Path) -> Option<PathBuf> {
    let sid = User::current().ok()?.sid_string().ok()?;
    Some(bin_folder(path)?.join(sid))
}

/// One item in a bin: its record and its content.
#[derive(Debug)]
struct BinRecord {
    /// `$I…`: where the item was and when it was deleted.
    info: PathBuf,
    /// `$R…`: the item itself, under the same name after the prefix.
    content: PathBuf,
    original: PathBuf,
    deleted_at: u64,
}

/// A link or another reparse point: never a bin folder or a record Windows wrote.
fn is_reparse(meta: &fs::Metadata) -> bool {
    meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

/// Every record in the bin folder `bin` (one user's), none when that folder is a link.
fn records(bin: &Path) -> Vec<BinRecord> {
    let real_folder =
        fs::symlink_metadata(bin).is_ok_and(|meta| meta.is_dir() && !is_reparse(&meta));
    let Some(files) = real_folder.then(|| fs::read_dir(bin).ok()).flatten() else {
        return Vec::new();
    };
    files
        .flatten()
        .filter_map(|file| record(&file.path()))
        .collect()
}

fn record(info: &Path) -> Option<BinRecord> {
    let rest = info.file_name()?.to_str()?.strip_prefix(RECORD_PREFIX)?;
    let meta = fs::symlink_metadata(info).ok()?;
    if !meta.is_file() || is_reparse(&meta) || meta.len() > MAX_RECORD {
        return None;
    }
    let (original, deleted_at) = parse_record(&fs::read(info).ok()?)?;
    Some(BinRecord {
        content: info.with_file_name(format!("{CONTENT_PREFIX}{rest}")),
        info: info.to_path_buf(),
        original,
        deleted_at,
    })
}

/// A deletion time from `since` (a moment of slack for the shell's clock) up to now: a record dated later than now is
/// not one Windows wrote for a delete.
fn dated_since(deleted_at: u64, since: u64) -> bool {
    (since.saturating_sub(CLOCK_SLACK)..=filetime_now() + CLOCK_SLACK).contains(&deleted_at)
}

/// The newest deletion time among the records of `original` in the bin folder `bin`, made from `since` up to now.
pub(super) fn newest_record(bin: &Path, original: &Path, since: u64) -> Option<u64> {
    records(bin)
        .into_iter()
        .filter(|r| win::same_path(&r.original, original) && dated_since(r.deleted_at, since))
        .map(|r| r.deleted_at)
        .max()
}

/// A record's original path and deletion time; `None` for anything that is not a record of a known version.
pub(super) fn parse_record(bytes: &[u8]) -> Option<(PathBuf, u64)> {
    let deleted_at = le_u64(bytes, TIME_AT)?;
    let path = match le_u64(bytes, 0)? {
        VERSION_VISTA => bytes.get(PATH_AT_VISTA..)?,
        VERSION_10 => {
            let units = usize::try_from(le_u32(bytes, LENGTH_AT)?).ok()?;
            bytes.get(PATH_AT_10..PATH_AT_10.checked_add(units.checked_mul(size_of::<u16>())?)?)?
        }
        _ => return None,
    };
    let wide: Vec<u16> = path
        .as_chunks::<{ size_of::<u16>() }>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take_while(|&unit| unit != 0)
        .collect();
    (!wide.is_empty()).then(|| (PathBuf::from(OsString::from_wide(&wide)), deleted_at))
}

fn le_u64(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(
        bytes.get(at..at + size_of::<u64>())?.try_into().ok()?,
    ))
}

fn le_u32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(at..at + size_of::<u32>())?.try_into().ok()?,
    ))
}

/// Tells File Explorer a folder changed, so an open window or the bin shows the restored item.
fn notify_changed(folder: &Path) {
    let wide = win::nul_terminated(&win::plain_units(folder));
    // SAFETY: a NUL-terminated path, alive for the call, as SHCNF_PATHW asks; no second item.
    unsafe {
        SHChangeNotify(
            SHCNE_UPDATEDIR as i32,
            SHCNF_PATHW,
            wide.as_ptr().cast(),
            null(),
        )
    };
}
