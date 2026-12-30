//! An NTFS volume's USN change journal, read with the user's own rights (`docs/architecture.md` › Keeping the model
//! current, `docs/screens.md` § 6.17): what changes on the drive while DiskDome is open, without a rescan.
//!
//! The journal is read with `FSCTL_READ_UNPRIVILEGED_USN_JOURNAL`, which Windows allows a standard user, from a handle
//! on the drive's root folder opened for attributes only: on a volume handle (`\\.\C:`) a standard user's
//! `FSCTL_QUERY_USN_JOURNAL` fails with `ERROR_INVALID_FUNCTION`, and the volume cannot be opened for more. That read
//! withholds every name, so a changed file's name and sizes come from `OpenFileById` with the same rights. Nothing here
//! writes, deletes or moves anything, and nothing asks for elevation (rule 4). A read blocks in Windows until the
//! journal grows (`BytesToWaitFor`), so an idle drive costs no CPU.

use std::collections::HashMap;

use diskdome_core::attr;
use diskdome_core::changes::{FileChange, Stat};

/// Why the journal cannot be read. The interface words it (§ 6.14, § 6.17).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsnError {
    /// Windows does not let this user read the journal: live updates need the elevated reader.
    AccessDenied,
    /// The volume keeps no journal (or not one this Windows can read): no live updates.
    NotActive,
    /// Changes were lost before they were read (the journal overflowed or was made anew): «Scan again».
    Wrapped,
    /// The volume is no longer there (unplugged, dismounted).
    VolumeGone,
}

/// The call that failed and Windows' own code: for the log and the probe, never for a sentence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsnFailure {
    pub error: UsnError,
    pub call: UsnCall,
    /// The Win32 error code (`GetLastError`); 0 outside Windows.
    pub code: u32,
}

/// The step of [`Journal`] that failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsnCall {
    /// `CreateFileW` on the drive's root folder.
    Open,
    /// `FSCTL_QUERY_USN_JOURNAL`.
    Query,
    /// `FSCTL_READ_UNPRIVILEGED_USN_JOURNAL`.
    Read,
}

/// One record of the journal, as Windows wrote it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsnRecord {
    /// The file's reference: its MFT record number and, above it, the record's sequence number ([`record_number`]).
    pub file: u64,
    /// The reference of the folder that holds this name.
    pub parent: u64,
    pub usn: i64,
    /// `USN_REASON_*`, every change since the file was opened.
    pub reason: u32,
    /// `FILE_ATTRIBUTE_*`.
    pub attributes: u32,
    /// The file's name (the new one after a rename); empty when Windows gives none.
    pub name: String,
}

/// The MFT record number in a file reference: its low 48 bits, the sequence number above them.
pub fn record_number(reference: u64) -> u64 {
    reference & RECORD_MASK
}

const RECORD_MASK: u64 = (1 << 48) - 1;

// `USN_REASON_*` and `FILE_ATTRIBUTE_DIRECTORY`, written here so the records are read the same on every platform.
const REASON_DATA_OVERWRITE: u32 = 0x0000_0001;
const REASON_DATA_EXTEND: u32 = 0x0000_0002;
const REASON_DATA_TRUNCATION: u32 = 0x0000_0004;
const REASON_NAMED_DATA_OVERWRITE: u32 = 0x0000_0010;
const REASON_NAMED_DATA_EXTEND: u32 = 0x0000_0020;
const REASON_NAMED_DATA_TRUNCATION: u32 = 0x0000_0040;
const REASON_FILE_CREATE: u32 = 0x0000_0100;
const REASON_FILE_DELETE: u32 = 0x0000_0200;
const REASON_BASIC_INFO_CHANGE: u32 = 0x0000_8000;
const REASON_HARD_LINK_CHANGE: u32 = 0x0001_0000;
const REASON_COMPRESSION_CHANGE: u32 = 0x0002_0000;
const REASON_ENCRYPTION_CHANGE: u32 = 0x0004_0000;
const REASON_REPARSE_POINT_CHANGE: u32 = 0x0010_0000;
const REASON_STREAM_CHANGE: u32 = 0x0020_0000;
const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;

/// The changes after which a file's sizes or dates are asked again; a rename or a new owner keeps them.
const STAT_REASONS: u32 = REASON_DATA_OVERWRITE
    | REASON_DATA_EXTEND
    | REASON_DATA_TRUNCATION
    | REASON_NAMED_DATA_OVERWRITE
    | REASON_NAMED_DATA_EXTEND
    | REASON_NAMED_DATA_TRUNCATION
    | REASON_FILE_CREATE
    | REASON_BASIC_INFO_CHANGE
    | REASON_COMPRESSION_CHANGE
    | REASON_ENCRYPTION_CHANGE
    | REASON_REPARSE_POINT_CHANGE
    | REASON_STREAM_CHANGE;

// The parser serves only the Windows read and the tests, which run everywhere.
#[cfg_attr(not(windows), allow(dead_code))]
/// The records' format asked for: version 2, 64-bit file references (NTFS's).
const RECORD_VERSION: u16 = 2;
/// A version 2 record up to its name.
#[cfg_attr(not(windows), allow(dead_code))]
const RECORD_HEADER: usize = 60;

/// What a file opened by its reference says of itself now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Its name; empty for the drive's root.
    pub name: String,
    pub stat: Stat,
}

/// Folds a batch of records into one change per file, in the order each file first appears (a folder created before
/// the files put in it comes first), carrying the file's state from its last record. `find` opens a file by reference,
/// asked only when its record has no name (the unprivileged read gives none) or after a change that can alter its
/// sizes and dates.
pub fn fold(records: &[UsnRecord], mut find: impl FnMut(u64) -> Option<Found>) -> Vec<FileChange> {
    let mut last: Vec<&UsnRecord> = Vec::new();
    let mut at: HashMap<u64, usize> = HashMap::new();
    for record in records {
        match at.get(&record.file) {
            Some(&k) => last[k] = record,
            None => {
                at.insert(record.file, last.len());
                last.push(record);
            }
        }
    }
    last.into_iter()
        .filter_map(|record| change_of(record, &mut find))
        .collect()
}

/// What a file's last record says it is now.
fn change_of(r: &UsnRecord, find: &mut impl FnMut(u64) -> Option<Found>) -> Option<FileChange> {
    let record = record_number(r.file);
    if r.reason & REASON_FILE_DELETE != 0 {
        return Some(FileChange::Gone { record });
    }
    // shortcut: a name added to or taken from a hard-linked file is not followed (the tree keeps a record's other
    // names in their own slots); the next scan shows it. Upgrade when the journal's hard links matter.
    if r.reason & REASON_HARD_LINK_CHANGE != 0 {
        return None;
    }
    let dir = r.attributes & FILE_ATTRIBUTE_DIRECTORY != 0;
    let asks = !dir && r.reason & STAT_REASONS != 0;
    let nameless = r.name.is_empty();
    let found = if asks || nameless { find(r.file) } else { None };
    let stat = found.as_ref().filter(|_| asks).map(|f| f.stat);
    let name = match found {
        Some(f) if nameless => f.name,
        Some(_) | None => r.name.clone(),
    };
    Some(FileChange::Now {
        record,
        parent: record_number(r.parent),
        name,
        dir,
        attrs: attr::from_windows(r.attributes),
        stat,
    })
}

/// Reads the output of `FSCTL_READ_*USN_JOURNAL`: the next USN to read from, then version 2 records. A record of
/// another version is skipped; a record that does not fit ends the batch.
#[cfg_attr(not(windows), allow(dead_code))]
fn parse(buf: &[u8]) -> (Option<i64>, Vec<UsnRecord>) {
    let next = u64_at(buf, 0).map(|n| n as i64);
    let mut records = Vec::new();
    let mut off = size_of::<i64>();
    while let Some(len) = u32_at(buf, off).map(|n| n as usize) {
        if len < RECORD_HEADER || off + len > buf.len() {
            break;
        }
        let record = &buf[off..off + len];
        off += len;
        if u16_at(record, 4) != Some(RECORD_VERSION) {
            continue;
        }
        let (Some(file), Some(parent), Some(usn), Some(reason), Some(attributes)) = (
            u64_at(record, 8),
            u64_at(record, 16),
            u64_at(record, 24),
            u32_at(record, 40),
            u32_at(record, 52),
        ) else {
            break;
        };
        let name_len = u16_at(record, 56).map_or(0, usize::from);
        let name_off = u16_at(record, 58).map_or(0, usize::from);
        let units: Vec<u16> = record
            .get(name_off..name_off + name_len)
            .unwrap_or_default()
            .as_chunks::<{ size_of::<u16>() }>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        records.push(UsnRecord {
            file,
            parent,
            usn: usn as i64,
            reason,
            attributes,
            name: String::from_utf16_lossy(&units),
        });
    }
    (next, records)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn u16_at(buf: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_le_bytes(buf.get(off..off + 2)?.try_into().ok()?))
}

#[cfg_attr(not(windows), allow(dead_code))]
fn u32_at(buf: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes(buf.get(off..off + 4)?.try_into().ok()?))
}

#[cfg_attr(not(windows), allow(dead_code))]
fn u64_at(buf: &[u8], off: usize) -> Option<u64> {
    Some(u64::from_le_bytes(buf.get(off..off + 8)?.try_into().ok()?))
}

/// The last component of a path Windows gives for a handle (`\Users\me\a.txt`): the file's name, empty for the root.
#[cfg_attr(not(windows), allow(dead_code))]
fn file_name(path: &[u16]) -> String {
    let start = path
        .iter()
        .rposition(|&unit| unit == u16::from(b'\\'))
        .map_or(0, |k| k + 1);
    String::from_utf16_lossy(&path[start..])
}

impl Journal {
    /// The changes `records` describe, one per file, names and sizes asked through this journal's volume.
    pub fn changes(&mut self, records: &[UsnRecord]) -> Vec<FileChange> {
        fold(records, |file| self.find(file))
    }
}

#[cfg(windows)]
pub use win::Journal;

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::mem::offset_of;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicBool, Ordering};

    use diskdome_core::changes::Stat;
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ACCESS_DENIED, ERROR_INVALID_FUNCTION, ERROR_INVALID_PARAMETER,
        ERROR_IO_INCOMPLETE, ERROR_IO_PENDING, ERROR_JOURNAL_DELETE_IN_PROGRESS,
        ERROR_JOURNAL_ENTRY_DELETED, ERROR_JOURNAL_NOT_ACTIVE, ERROR_NOT_SUPPORTED,
        ERROR_OPERATION_ABORTED, GetLastError, HANDLE, INVALID_HANDLE_VALUE, WAIT_TIMEOUT,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_FLAG_OVERLAPPED, FILE_ID_DESCRIPTOR, FILE_ID_DESCRIPTOR_0, FILE_NAME_INFO,
        FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FileIdType,
        FileNameInfo, GetFileInformationByHandleEx, OPEN_EXISTING, OpenFileById,
    };
    use windows_sys::Win32::System::IO::{
        CancelIoEx, DeviceIoControl, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED,
    };
    use windows_sys::Win32::System::Ioctl::{
        FSCTL_QUERY_USN_JOURNAL, FSCTL_READ_UNPRIVILEGED_USN_JOURNAL, READ_USN_JOURNAL_DATA_V1,
        USN_JOURNAL_DATA_V0,
    };
    use windows_sys::Win32::System::Threading::INFINITE;

    use super::{
        Found, RECORD_VERSION, UsnCall, UsnError, UsnFailure, UsnRecord, file_name, parse, u32_at,
    };
    use crate::wide::wide;

    /// One read's records at most: about 2,500 changes.
    const BUFFER_BYTES: usize = 256 * 1024;
    /// How often a waiting read looks at its stop flag.
    const STOP_POLL_MS: u32 = 250;
    /// A read returns as soon as the journal holds anything new.
    const WAIT_FOR_ANY: u64 = 1;
    const SHARE_ALL: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;

    /// A volume's journal, read from where it was when opened.
    pub struct Journal {
        /// The drive's root folder: the journal calls and `OpenFileById` take any handle on the volume.
        volume: HANDLE,
        id: u64,
        next: i64,
        /// `u64`s keep the records 8-byte aligned, as Windows writes them. Once a read is parsed it holds the paths
        /// asked by [`Journal::find`], which fit: the longest is 64 KiB.
        buffer: Vec<u64>,
    }

    // SAFETY: a volume handle can be used from any thread; the journal is read by one reader at a time (`&mut self`).
    unsafe impl Send for Journal {}

    impl Drop for Journal {
        fn drop(&mut self) {
            // SAFETY: the handle came from CreateFileW and is closed once; no read is pending (each waits for its own).
            unsafe { CloseHandle(self.volume) };
        }
    }

    impl Journal {
        /// Opens drive `letter`'s journal with the user's own rights, at its end: the changes from now on.
        pub fn open(letter: char) -> Result<Self, UsnFailure> {
            // The root folder, not the volume: a standard user's journal calls are refused on `\\.\C:`.
            let path = wide(format!(r"{letter}:\"));
            // SAFETY: `path` is NUL-terminated and outlives the call.
            let volume = unsafe {
                CreateFileW(
                    path.as_ptr(),
                    FILE_READ_ATTRIBUTES,
                    SHARE_ALL,
                    null(),
                    OPEN_EXISTING,
                    // A folder opens only with backup semantics, which ask for no privilege when none is held.
                    FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
                    null_mut(),
                )
            };
            if volume == INVALID_HANDLE_VALUE {
                return Err(failure(UsnCall::Open, last_error()));
            }
            let mut journal = Self {
                volume,
                id: 0,
                next: 0,
                buffer: vec![0; BUFFER_BYTES / size_of::<u64>()],
            };
            let mut data = USN_JOURNAL_DATA_V0::default();
            // SAFETY: no input; the output is `data`, of the size given, alive until the call has completed.
            let queried = unsafe {
                control(
                    volume,
                    FSCTL_QUERY_USN_JOURNAL,
                    null(),
                    0,
                    (&raw mut data).cast(),
                    size_of::<USN_JOURNAL_DATA_V0>() as u32,
                    None,
                )
            };
            queried.map_err(|code| failure(UsnCall::Query, code))?;
            journal.id = data.UsnJournalID;
            journal.next = data.NextUsn;
            Ok(journal)
        }

        /// The records written since the last read. Waits in Windows until there is one, or until `stop` is set (then
        /// the batch is empty and the next read starts where this one would have).
        pub fn read(&mut self, stop: &AtomicBool) -> Result<Vec<UsnRecord>, UsnFailure> {
            let input = READ_USN_JOURNAL_DATA_V1 {
                StartUsn: self.next,
                ReasonMask: u32::MAX,
                ReturnOnlyOnClose: 0,
                Timeout: 0,
                BytesToWaitFor: WAIT_FOR_ANY,
                UsnJournalID: self.id,
                MinMajorVersion: RECORD_VERSION,
                MaxMajorVersion: RECORD_VERSION,
            };
            let capacity = self.buffer.len() * size_of::<u64>();
            let out = self.buffer.as_mut_ptr();
            // SAFETY: `input` and the buffer are valid for the sizes given and outlive the call, which returns only
            // once the read has completed or been cancelled.
            let done = match unsafe {
                control(
                    self.volume,
                    FSCTL_READ_UNPRIVILEGED_USN_JOURNAL,
                    (&raw const input).cast(),
                    size_of::<READ_USN_JOURNAL_DATA_V1>() as u32,
                    out.cast(),
                    capacity as u32,
                    Some(stop),
                )
            } {
                Ok(done) => (done as usize).min(capacity),
                Err(ERROR_OPERATION_ABORTED) => return Ok(Vec::new()),
                Err(code) => return Err(failure(UsnCall::Read, code)),
            };
            // SAFETY: the buffer's `u64`s seen as bytes, `done` of them written by the read.
            let bytes =
                unsafe { std::slice::from_raw_parts(self.buffer.as_ptr().cast::<u8>(), done) };
            let (next, records) = parse(bytes);
            if let Some(next) = next {
                self.next = next;
            }
            Ok(records)
        }

        /// A file's name, sizes and dates by reference, opened for attributes only with the user's rights; `None` when
        /// it is gone or the user may not open it. The name is the last one of the path Windows gives the handle
        /// (any of a hard-linked file's names), empty when Windows gives none.
        pub fn find(&mut self, file: u64) -> Option<Found> {
            let id = FILE_ID_DESCRIPTOR {
                dwSize: size_of::<FILE_ID_DESCRIPTOR>() as u32,
                Type: FileIdType,
                Anonymous: FILE_ID_DESCRIPTOR_0 {
                    FileId: i64::from_ne_bytes(file.to_ne_bytes()),
                },
            };
            // SAFETY: `id` describes a 64-bit file id and outlives the call; the volume handle is open.
            let handle = unsafe {
                OpenFileById(
                    self.volume,
                    &id,
                    FILE_READ_ATTRIBUTES,
                    SHARE_ALL,
                    null(),
                    FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                )
            };
            if handle == INVALID_HANDLE_VALUE {
                return None;
            }
            // SAFETY: the handle came from OpenFileById, is open, and is closed once, on drop.
            let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
            let info = crate::handle_info(handle.as_raw_handle());
            let name = self.name_of(handle.as_raw_handle()).unwrap_or_default();
            drop(handle);
            info.map(|i| Found {
                name,
                stat: Stat {
                    size: i.size,
                    alloc: i.alloc,
                    mtime: i.mtime,
                    ctime: i.ctime,
                },
            })
        }

        /// An open file's name: the last component of its path from the volume's root (`FileNameInfo`), read into the
        /// records' buffer.
        fn name_of(&mut self, handle: HANDLE) -> Option<String> {
            let capacity = self.buffer.len() * size_of::<u64>();
            // SAFETY: the handle is open; the buffer is writable for `capacity` bytes and aligned for FILE_NAME_INFO.
            let ok = unsafe {
                GetFileInformationByHandleEx(
                    handle,
                    FileNameInfo,
                    self.buffer.as_mut_ptr().cast(),
                    capacity as u32,
                )
            } != 0;
            if !ok {
                return None;
            }
            // SAFETY: the buffer's `u64`s seen as bytes, all of them initialised.
            let bytes =
                unsafe { std::slice::from_raw_parts(self.buffer.as_ptr().cast::<u8>(), capacity) };
            // FILE_NAME_INFO: the path's length in bytes, then the path.
            let len = u32_at(bytes, 0)? as usize;
            let at = offset_of!(FILE_NAME_INFO, FileName);
            let units: Vec<u16> = bytes
                .get(at..at + len)?
                .as_chunks::<{ size_of::<u16>() }>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes(*pair))
                .collect();
            Some(file_name(&units))
        }
    }

    /// Runs `code` on the overlapped volume handle and waits for it: forever without `stop`, else until `stop` is set,
    /// when the call is cancelled (`ERROR_OPERATION_ABORTED`, or its result if it completed meanwhile). Returns the
    /// bytes written to `output`, or Windows' error.
    ///
    /// # Safety
    /// `input` and `output` are valid for `input_len` and `output_len` bytes until this function returns.
    unsafe fn control(
        volume: HANDLE,
        code: u32,
        input: *const c_void,
        input_len: u32,
        output: *mut c_void,
        output_len: u32,
        stop: Option<&AtomicBool>,
    ) -> Result<u32, u32> {
        // SAFETY: plain-old-data structure, zero is a valid value.
        let mut ov: OVERLAPPED = unsafe { std::mem::zeroed() };
        // SAFETY: the buffers are the caller's; `ov` stays on this frame, which returns only once the call is over.
        let started = unsafe {
            DeviceIoControl(
                volume,
                code,
                input,
                input_len,
                output,
                output_len,
                null_mut(),
                &mut ov,
            )
        };
        if started == 0 {
            let code = last_error();
            if code != ERROR_IO_PENDING {
                return Err(code);
            }
        }
        let wait = if stop.is_some() {
            STOP_POLL_MS
        } else {
            INFINITE
        };
        let mut done = 0u32;
        loop {
            // SAFETY: `ov` is the one the call was started with.
            if unsafe { GetOverlappedResultEx(volume, &ov, &mut done, wait, 0) } != 0 {
                return Ok(done);
            }
            let code = last_error();
            if code != WAIT_TIMEOUT && code != ERROR_IO_INCOMPLETE {
                return Err(code);
            }
            if stop.is_some_and(|s| s.load(Ordering::Relaxed)) {
                // SAFETY: cancels this call only; waiting for it below keeps `ov` and the buffers alive until it ends.
                unsafe { CancelIoEx(volume, &ov) };
                // SAFETY: as above; a read that completed before the cancel keeps its records.
                let completed = unsafe { GetOverlappedResult(volume, &ov, &mut done, 1) } != 0;
                return if completed {
                    Ok(done)
                } else {
                    Err(ERROR_OPERATION_ABORTED)
                };
            }
        }
    }

    fn last_error() -> u32 {
        // SAFETY: no preconditions.
        unsafe { GetLastError() }
    }

    fn failure(call: UsnCall, code: u32) -> UsnFailure {
        UsnFailure {
            error: error(code),
            call,
            code,
        }
    }

    fn error(code: u32) -> UsnError {
        match code {
            ERROR_ACCESS_DENIED => UsnError::AccessDenied,
            // No journal, or a Windows without the unprivileged read, or not NTFS.
            ERROR_JOURNAL_NOT_ACTIVE
            | ERROR_JOURNAL_DELETE_IN_PROGRESS
            | ERROR_INVALID_FUNCTION
            | ERROR_NOT_SUPPORTED => UsnError::NotActive,
            // The records asked for are gone, or the journal was made anew (its id no longer matches).
            ERROR_JOURNAL_ENTRY_DELETED | ERROR_INVALID_PARAMETER => UsnError::Wrapped,
            _ => UsnError::VolumeGone,
        }
    }
}

/// No journal outside Windows.
#[cfg(not(windows))]
pub struct Journal;

#[cfg(not(windows))]
impl Journal {
    pub fn open(_letter: char) -> Result<Self, UsnFailure> {
        Err(UsnFailure {
            error: UsnError::NotActive,
            call: UsnCall::Open,
            code: 0,
        })
    }

    pub fn read(
        &mut self,
        _stop: &std::sync::atomic::AtomicBool,
    ) -> Result<Vec<UsnRecord>, UsnFailure> {
        Ok(Vec::new())
    }

    pub fn find(&mut self, _file: u64) -> Option<Found> {
        None
    }
}

#[cfg(test)]
mod tests {
    use diskdome_core::attr;
    use diskdome_core::changes::{FileChange, Stat};

    use super::{
        Found, REASON_BASIC_INFO_CHANGE, REASON_DATA_EXTEND, REASON_FILE_CREATE,
        REASON_FILE_DELETE, REASON_HARD_LINK_CHANGE, UsnRecord, file_name, fold, parse,
        record_number,
    };

    /// A version 2 record as Windows lays it out, 8-byte aligned.
    fn raw(file: u64, parent: u64, usn: i64, reason: u32, attributes: u32, name: &str) -> Vec<u8> {
        let units: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let len = (60 + units.len()).next_multiple_of(8);
        let mut r = vec![0u8; len];
        r[0..4].copy_from_slice(&(len as u32).to_le_bytes());
        r[4..6].copy_from_slice(&2u16.to_le_bytes());
        r[8..16].copy_from_slice(&file.to_le_bytes());
        r[16..24].copy_from_slice(&parent.to_le_bytes());
        r[24..32].copy_from_slice(&usn.to_le_bytes());
        r[40..44].copy_from_slice(&reason.to_le_bytes());
        r[52..56].copy_from_slice(&attributes.to_le_bytes());
        r[56..58].copy_from_slice(&(units.len() as u16).to_le_bytes());
        r[58..60].copy_from_slice(&60u16.to_le_bytes());
        r[60..60 + units.len()].copy_from_slice(&units);
        r
    }

    fn record(file: u64, parent: u64, reason: u32, attributes: u32, name: &str) -> UsnRecord {
        UsnRecord {
            file,
            parent,
            usn: 0,
            reason,
            attributes,
            name: name.to_string(),
        }
    }

    /// `USN_REASON_CLOSE`: the last handle on the file was closed.
    const CLOSE: u32 = 0x8000_0000;
    /// Sequence number 3 above record 42.
    const FILE: u64 = (3 << 48) | 42;
    const FOLDER: u64 = (1 << 48) | 5;

    #[test]
    fn a_reference_keeps_its_record_number_without_the_sequence() {
        assert_eq!(record_number(FILE), 42);
    }

    #[test]
    fn a_buffer_reads_as_its_next_usn_and_records() {
        let mut buf = 4096i64.to_le_bytes().to_vec();
        buf.extend(raw(
            FILE,
            FOLDER,
            100,
            REASON_FILE_CREATE,
            0x20,
            "città.txt",
        ));
        let mut other = raw(7, FOLDER, 101, REASON_FILE_CREATE, 0, "v4");
        other[4] = 4; // another version: skipped
        buf.extend(other);
        buf.extend(raw(8, FOLDER, 102, REASON_DATA_EXTEND, 0x10, "dir"));
        let (next, records) = parse(&buf);
        assert_eq!(next, Some(4096));
        assert_eq!(
            records,
            vec![
                UsnRecord {
                    usn: 100,
                    ..record(FILE, FOLDER, REASON_FILE_CREATE, 0x20, "città.txt")
                },
                UsnRecord {
                    usn: 102,
                    ..record(8, FOLDER, REASON_DATA_EXTEND, 0x10, "dir")
                },
            ]
        );
    }

    #[test]
    fn a_cut_record_ends_the_batch() {
        let mut buf = 0i64.to_le_bytes().to_vec();
        let whole = raw(FILE, FOLDER, 1, REASON_FILE_CREATE, 0, "a.txt");
        buf.extend(&whole);
        buf.extend(&whole[..whole.len() - 8]);
        assert_eq!(parse(&buf).1.len(), 1);
        assert_eq!(parse(&[1, 2, 3]), (None, Vec::new()));
    }

    #[test]
    fn a_file_folds_into_its_last_state_in_its_first_place() {
        let stat = |file: u64| {
            (file == FILE).then(|| Found {
                name: "a name the record's own wins over".to_string(),
                stat: Stat {
                    size: 9,
                    ..Stat::default()
                },
            })
        };
        let records = [
            record(FILE, FOLDER, REASON_FILE_CREATE, 0x20, "a.tmp"),
            record(77, FOLDER, REASON_FILE_CREATE, 0x10, "new"),
            record(
                FILE,
                77,
                REASON_FILE_CREATE | REASON_DATA_EXTEND,
                0x22,
                "a.txt",
            ),
        ];
        assert_eq!(
            fold(&records, stat),
            vec![
                FileChange::Now {
                    record: 42,
                    parent: 77,
                    name: "a.txt".to_string(),
                    dir: false,
                    attrs: attr::ARCHIVE | attr::HIDDEN,
                    stat: Some(Stat {
                        size: 9,
                        ..Stat::default()
                    }),
                },
                FileChange::Now {
                    record: 77,
                    parent: 5,
                    name: "new".to_string(),
                    dir: true,
                    attrs: 0,
                    stat: None,
                },
            ]
        );
    }

    #[test]
    fn a_deleted_file_is_gone_and_a_hard_link_change_is_left_out() {
        let records = [
            record(FILE, FOLDER, REASON_DATA_EXTEND, 0, "a.txt"),
            record(FILE, FOLDER, REASON_FILE_DELETE | CLOSE, 0, "a.txt"),
            record(9, FOLDER, REASON_HARD_LINK_CHANGE, 0, "link.txt"),
        ];
        assert_eq!(
            fold(&records, |_| None),
            vec![FileChange::Gone { record: 42 }]
        );
    }

    #[test]
    fn sizes_are_asked_only_after_a_change_that_alters_them() {
        let asked = std::cell::Cell::new(0);
        let stat = |_| {
            asked.set(asked.get() + 1);
            None
        };
        // A rename (0x2000) and a new owner (0x800) keep the sizes; a date change asks again.
        fold(&[record(FILE, FOLDER, 0x2000 | 0x800, 0, "b.txt")], stat);
        assert_eq!(asked.get(), 0);
        fold(
            &[record(FILE, FOLDER, REASON_BASIC_INFO_CHANGE, 0, "b.txt")],
            stat,
        );
        assert_eq!(asked.get(), 1);
    }

    /// `USN_REASON_RENAME_NEW_NAME`: keeps the sizes.
    const RENAMED: u32 = 0x2000;

    #[test]
    fn a_nameless_record_takes_the_name_found_by_reference() {
        let found = |file: u64| {
            (file == FILE).then(|| Found {
                name: "b.txt".to_string(),
                stat: Stat {
                    size: 9,
                    ..Stat::default()
                },
            })
        };
        let changes = fold(
            &[
                record(FILE, FOLDER, RENAMED, 0, ""),
                record(9, FOLDER, RENAMED, 0, ""),
            ],
            found,
        );
        let now = |record, name: &str| FileChange::Now {
            record,
            parent: 5,
            name: name.to_string(),
            dir: false,
            attrs: 0,
            stat: None,
        };
        // A rename asks no sizes; a file that cannot be opened keeps no name, and the tree keeps its own.
        assert_eq!(changes, vec![now(42, "b.txt"), now(9, "")]);
    }

    #[test]
    fn a_path_names_its_last_component() {
        let units = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
        assert_eq!(file_name(&units(r"\Users\me\città.txt")), "città.txt");
        assert_eq!(file_name(&units(r"\")), "");
        assert_eq!(file_name(&units("a.txt")), "a.txt");
    }
}
