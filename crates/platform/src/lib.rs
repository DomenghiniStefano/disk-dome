//! Operating-system services outside the scanners. For now: the process's memory, which every
//! benchmark reports, a file's metadata, the volumes of this PC and their space ([`volumes`]), the known
//! folders and the local application data ([`places`]), Windows' own tools
//! ([`windows_tools`]), the window's own title bar ([`titlebar`]), the local time zone ([`clock`]),
//! the folder listing of the directory walk ([`listing`]), the elevated scan's launch and
//! hand-over ([`elevated`]), where the scan summaries go ([`summaries`]), and the file actions
//! (Recycle Bin, delete, rename, move, copy: [`file_ops`]), the shell commands (open, Explorer,
//! Properties, a terminal, a web page: [`shell`]), the clipboard ([`clipboard`]), Windows' pickers
//! ([`pickers`]), a volume's change journal ([`usn`]), a network path's answer and Windows' sign-in
//! dialog ([`network`]) and Windows' notifications ([`notify`]), so no other crate needs
//! `#[cfg(windows)]`.

pub mod accounts;
pub mod appearance;
pub mod clipboard;
pub mod clock;
#[cfg(windows)]
mod com;
pub mod elevated;
pub mod file_ops;
#[cfg(windows)]
mod filetime;
pub mod listing;
pub mod network;
pub mod notify;
pub mod pickers;
pub mod places;
pub mod shell;
pub mod summaries;
pub mod titlebar;
pub mod usn;
pub mod volumes;
#[cfg(windows)]
mod wide;
pub mod windows_tools;

/// Memory of the current process, in bytes.
#[derive(Debug, Clone, Copy, Default)]
pub struct Memory {
    /// Physical memory in use now (working set).
    pub working_set: u64,
    pub peak_working_set: u64,
    /// Private committed memory now (what Task Manager calls "commit size").
    pub private: u64,
    pub peak_private: u64,
}

/// What Windows reports for one file: the values File Explorer's Properties shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FileInfo {
    /// «Size».
    pub size: u64,
    /// «Size on disk» as the file system reports it (`AllocationSize`).
    pub alloc: u64,
    /// `GetCompressedFileSizeW`: the bytes really stored for compressed and sparse files.
    pub compressed: u64,
    /// Last modification, Unix seconds.
    pub mtime: u32,
    /// Creation, Unix seconds.
    pub ctime: u32,
    /// `FILE_ATTRIBUTE_*`.
    pub attributes: u32,
    /// Number of hard links.
    pub links: u32,
}

/// Reads a file's metadata with the user's own rights. Opens it for attributes only: nothing is read
/// from the file, nothing changes on disk.
#[cfg(windows)]
pub fn file_info(path: &str) -> Option<FileInfo> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        GetCompressedFileSizeW, OPEN_EXISTING,
    };

    // The long form `\\?\` (`\\?\UNC\` for a share), so paths over 260 characters open too.
    let wide = file_ops::win::long_path(std::path::Path::new(path)).ok()?;
    // SAFETY: `wide` is NUL-terminated and outlives the call.
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            null_mut(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return None;
    }
    // SAFETY: the handle came from CreateFileW, is open, and is closed once, on drop.
    let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
    let info = handle_info(handle.as_raw_handle());
    drop(handle);
    let mut high = 0u32;
    // SAFETY: `wide` is NUL-terminated; `high` receives the upper 32 bits.
    let low = unsafe { GetCompressedFileSizeW(wide.as_ptr(), &mut high) };
    let compressed = (u64::from(high) << 32) | u64::from(low);
    Some(FileInfo {
        compressed,
        ..info?
    })
}

/// What Windows reports for a file opened with at least `FILE_READ_ATTRIBUTES`: a [`FileInfo`] whose `compressed` is
/// 0, since it is asked by path.
#[cfg(windows)]
pub(crate) fn handle_info(handle: windows_sys::Win32::Foundation::HANDLE) -> Option<FileInfo> {
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_BASIC_INFO, FILE_STANDARD_INFO, FileBasicInfo, FileStandardInfo,
        GetFileInformationByHandleEx,
    };

    // SAFETY: plain-old-data structures, zero is a valid value.
    let mut standard: FILE_STANDARD_INFO = unsafe { std::mem::zeroed() };
    // SAFETY: as above.
    let mut basic: FILE_BASIC_INFO = unsafe { std::mem::zeroed() };
    // SAFETY: the handle is open (the caller's promise); the buffers are the structures the classes ask for, with
    // their sizes.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            handle,
            FileStandardInfo,
            (&raw mut standard).cast(),
            size_of::<FILE_STANDARD_INFO>() as u32,
        ) != 0
            && GetFileInformationByHandleEx(
                handle,
                FileBasicInfo,
                (&raw mut basic).cast(),
                size_of::<FILE_BASIC_INFO>() as u32,
            ) != 0
    };
    if !ok {
        return None;
    }
    Some(FileInfo {
        size: u64::try_from(standard.EndOfFile).unwrap_or(0),
        alloc: u64::try_from(standard.AllocationSize).unwrap_or(0),
        compressed: 0,
        mtime: filetime::to_unix_secs(basic.LastWriteTime),
        ctime: filetime::to_unix_secs(basic.CreationTime),
        attributes: basic.FileAttributes,
        links: standard.NumberOfLinks,
    })
}

/// Reads a file's metadata: not implemented on this platform yet.
#[cfg(not(windows))]
pub fn file_info(_path: &str) -> Option<FileInfo> {
    None
}

/// The current process's memory, or `None` where it is not implemented yet.
#[cfg(windows)]
pub fn memory() -> Option<Memory> {
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    // SAFETY: plain-old-data structure, zero is a valid value.
    let mut c: PROCESS_MEMORY_COUNTERS_EX = unsafe { std::mem::zeroed() };
    c.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    // SAFETY: `c` is a PROCESS_MEMORY_COUNTERS_EX of the size passed; the pseudo-handle of the
    // current process needs no closing.
    let ok = unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&raw mut c).cast::<PROCESS_MEMORY_COUNTERS>(),
            c.cb,
        )
    };
    (ok != 0).then_some(Memory {
        working_set: c.WorkingSetSize as u64,
        peak_working_set: c.PeakWorkingSetSize as u64,
        private: c.PrivateUsage as u64,
        peak_private: c.PeakPagefileUsage as u64,
    })
}

/// The current process's memory, or `None` where it is not implemented yet.
#[cfg(not(windows))]
pub fn memory() -> Option<Memory> {
    None
}

#[cfg(test)]
mod tests {
    /// The long form is built as the file actions build it: `/` becomes `\` (the verbatim form takes `/` literally),
    /// which a hand-made `\\?\` prefix did not do.
    #[test]
    fn file_info_reads_a_path_written_with_forward_slashes_on_windows() {
        let path =
            std::env::temp_dir().join(format!("diskdome-platform-slashes-{}", std::process::id()));
        std::fs::write(&path, b"four").expect("make the file");
        let slashed = path.to_string_lossy().replace('\\', "/");
        let info = super::file_info(&slashed);
        let _ = std::fs::remove_file(&path);
        if cfg!(windows) {
            assert_eq!(info.map(|info| info.size), Some(4), "{slashed}");
        }
    }

    #[test]
    fn file_info_reads_the_creation_time_on_windows() {
        use std::time::{Duration, UNIX_EPOCH};
        let path =
            std::env::temp_dir().join(format!("diskdome-platform-created-{}", std::process::id()));
        let file = std::fs::File::create(&path).expect("make the file");
        // An old modification time, so a creation time read from it instead would show.
        file.set_modified(UNIX_EPOCH + Duration::from_secs(1_000_000_000))
            .expect("set the modification time");
        drop(file);
        let created = std::fs::metadata(&path)
            .and_then(|m| m.created())
            .map(|t| t.duration_since(UNIX_EPOCH).expect("after 1970").as_secs());
        let info = super::file_info(&path.to_string_lossy());
        let _ = std::fs::remove_file(&path);
        if cfg!(windows) {
            let info = info.expect("available on Windows");
            assert_eq!(info.mtime, 1_000_000_000);
            assert_eq!(
                u64::from(info.ctime),
                created.expect("NTFS keeps creation times")
            );
        }
    }

    #[test]
    fn memory_is_reported_on_windows() {
        let m = super::memory();
        if cfg!(windows) {
            let m = m.expect("available on Windows");
            assert!(m.working_set > 0 && m.peak_working_set >= m.working_set);
        }
    }
}
