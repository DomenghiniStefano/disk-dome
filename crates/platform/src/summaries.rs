//! Where the saved scan summaries go (`docs/screens.md` § 4.8, § 6.10): `%LOCALAPPDATA%\DiskDome\scans\<volume
//! serial>\`, the serial so a drive keeps its summaries when its letter changes; their list per drive, the deletion of
//! one the user chose, and of the old ones. What is written there, and when, is the caller's
//! (`diskdome_core::Summary`). Each function has an `_in` twin taking the base folder, which the tests give.

use std::io;
use std::path::{Path, PathBuf};

use diskdome_core::{KEPT_LAST, Summary, to_prune};

/// The app's folder under the local application data (the settings' too), and the summaries' folder inside it.
pub const APP: &str = "DiskDome";
const SCANS: &str = "scans";

/// Why a saved scan is kept (§ 4.8): among the last [`KEPT_LAST`], or as the newest of its month.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    Last,
    Monthly,
}

/// One saved scan summary on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedScan {
    pub path: PathBuf,
    /// When the scan ended, Unix seconds, from the file's name.
    pub time: u64,
    /// The file's length.
    pub bytes: u64,
    pub kept: Kept,
}

/// The saved scans of the volume numbered `serial`, newest first; none when it has no folder.
pub fn list(serial: u32) -> io::Result<Vec<SavedScan>> {
    list_in(&base()?, serial)
}

/// [`list`] under `base` instead of the local application data.
pub fn list_in(base: &Path, serial: u32) -> io::Result<Vec<SavedScan>> {
    let folder = serial_folder(base, serial);
    let mut found = match summaries_in(&folder) {
        Ok(found) => found,
        Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(error),
    };
    found.sort_unstable_by_key(|a| std::cmp::Reverse(a.0));
    Ok(found
        .into_iter()
        .enumerate()
        .map(|(i, (time, bytes))| SavedScan {
            path: folder.join(Summary::name_at(time)),
            time,
            bytes,
            kept: if i < KEPT_LAST {
                Kept::Last
            } else {
                Kept::Monthly
            },
        })
        .collect())
}

/// Every volume's saved scans (§ 6.10 Saved summaries), by serial number, volumes with none left out; a folder that
/// cannot be read is left out too (the log says which).
pub fn list_all() -> Vec<(u32, Vec<SavedScan>)> {
    match base() {
        Ok(base) => list_all_in(&base),
        Err(error) => {
            eprintln!("summaries: {error}");
            Vec::new()
        }
    }
}

/// [`list_all`] under `base` instead of the local application data.
pub fn list_all_in(base: &Path) -> Vec<(u32, Vec<SavedScan>)> {
    let root = base.join(APP).join(SCANS);
    let entries = match std::fs::read_dir(&root) {
        Ok(entries) => entries,
        Err(error) => {
            if error.kind() != io::ErrorKind::NotFound {
                eprintln!("summaries: {}: {error}", root.display());
            }
            return Vec::new();
        }
    };
    let mut all: Vec<(u32, Vec<SavedScan>)> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| entry.file_name().to_str().and_then(serial_of))
        .filter_map(|serial| match list_in(base, serial) {
            Ok(scans) => (!scans.is_empty()).then_some((serial, scans)),
            Err(error) => {
                eprintln!("summaries: {serial:08X}: {error}");
                None
            }
        })
        .collect();
    all.sort_unstable_by_key(|(serial, _)| *serial);
    all
}

/// Deletes the saved scan `scan` for good, as [`prune`] does: DiskDome's own cache, not the user's files. Refused
/// (`InvalidInput`) unless its path, links resolved, is a file named as DiskDome names a summary of `scan.time`, in a
/// volume's folder of `%LOCALAPPDATA%\DiskDome\scans\`: nothing else is ever deleted.
pub fn delete(scan: &SavedScan) -> io::Result<()> {
    delete_in(&base()?, scan)
}

/// [`delete`] under `base` instead of the local application data.
pub fn delete_in(base: &Path, scan: &SavedScan) -> io::Result<()> {
    let file = std::fs::canonicalize(&scan.path)?;
    let root = std::fs::canonicalize(base.join(APP).join(SCANS))?;
    let folder = file.parent();
    let ours = name_of(Some(file.as_path())).and_then(Summary::time_of) == Some(scan.time)
        && name_of(folder).and_then(serial_of).is_some()
        && folder.and_then(Path::parent) == Some(root.as_path())
        && std::fs::symlink_metadata(&file)?.is_file();
    if !ours {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a saved scan summary of DiskDome's",
        ));
    }
    std::fs::remove_file(&file)
}

/// The last name of `path`, when it is text.
fn name_of(path: Option<&Path>) -> Option<&str> {
    path?.file_name()?.to_str()
}

/// The local application data, or why there is none.
fn base() -> io::Result<PathBuf> {
    local_app_data()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no local application data folder"))
}

/// `base\DiskDome\scans\<serial in 8 hex digits>`, as `vol` writes it without the dash.
fn serial_folder(base: &Path, serial: u32) -> PathBuf {
    base.join(APP).join(SCANS).join(format!("{serial:08X}"))
}

/// The serial a volume's folder is named by; none for any name [`serial_folder`] does not write.
fn serial_of(name: &str) -> Option<u32> {
    let serial = u32::from_str_radix(name, 16).ok()?;
    (format!("{serial:08X}") == name).then_some(serial)
}

/// The summary files in `folder` (only files named as DiskDome names a summary): each one's time and length.
fn summaries_in(folder: &Path) -> io::Result<Vec<(u64, u64)>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        // One entry that cannot be read (a file pruned meanwhile) is left out, not the whole folder.
        let read = entry.and_then(|entry| {
            let Some(time) = entry.file_name().to_str().and_then(Summary::time_of) else {
                return Ok(None);
            };
            if !entry.file_type()?.is_file() {
                return Ok(None);
            }
            Ok(Some((time, entry.metadata()?.len())))
        });
        match read {
            Ok(Some(summary)) => found.push(summary),
            Ok(None) => {}
            Err(error) => eprintln!("summaries: an entry of {}: {error}", folder.display()),
        }
    }
    Ok(found)
}

/// The folder of the summaries of the volume holding `root` («C:\»), created if missing.
pub fn scans_folder(root: &str) -> io::Result<PathBuf> {
    let base = base()?;
    let serial = volume_serial(root)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no volume serial number"))?;
    scans_folder_in(&base, serial)
}

/// `base\DiskDome\scans\<serial in 8 hex digits>`, created if missing.
pub fn scans_folder_in(base: &Path, serial: u32) -> io::Result<PathBuf> {
    let folder = serial_folder(base, serial);
    std::fs::create_dir_all(&folder)?;
    Ok(folder)
}

/// Deletes the summaries in `folder` that are no longer kept (`diskdome_core::to_prune`): only files named as DiskDome
/// names a summary, never anything else, no subfolder. For good, not to the Recycle Bin: they are DiskDome's own cache
/// files, not the user's. One that cannot be deleted does not stop the others; the last error is returned.
pub fn prune(folder: &Path) -> io::Result<()> {
    let times: Vec<u64> = summaries_in(folder)?
        .into_iter()
        .map(|(time, _)| time)
        .collect();
    let mut result = Ok(());
    for time in to_prune(&times) {
        if let Err(error) = std::fs::remove_file(folder.join(Summary::name_at(time))) {
            result = Err(error);
        }
    }
    result
}

/// `%LOCALAPPDATA%` from the known folder, not the environment variable a parent process could set.
#[cfg(windows)]
pub fn local_app_data() -> Option<PathBuf> {
    crate::known_folder(&windows_sys::Win32::UI::Shell::FOLDERID_LocalAppData)
}

/// The local application data: not implemented on this platform yet.
#[cfg(not(windows))]
pub fn local_app_data() -> Option<PathBuf> {
    None
}

/// The serial number of the volume whose root is `root` («C:\», «\\server\share\»), with the user's own rights;
/// `None` when Windows cannot answer.
#[cfg(windows)]
pub fn volume_serial(root: &str) -> Option<u32> {
    use std::ptr::null_mut;

    use windows_sys::Win32::Storage::FileSystem::GetVolumeInformationW;

    let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
    let mut serial = 0u32;
    // SAFETY: `wide` is NUL-terminated and outlives the call; `serial` is a local `u32`; the outputs not wanted are
    // null with zero lengths, which the function accepts.
    let ok = unsafe {
        GetVolumeInformationW(
            wide.as_ptr(),
            null_mut(),
            0,
            &mut serial,
            null_mut(),
            null_mut(),
            null_mut(),
            0,
        )
    };
    (ok != 0).then_some(serial)
}

/// A volume's serial number: not implemented on this platform yet.
#[cfg(not(windows))]
pub fn volume_serial(_root: &str) -> Option<u32> {
    None
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{
        Kept, SavedScan, delete_in, list_all_in, list_in, local_app_data, prune, scans_folder_in,
        volume_serial,
    };

    /// A base folder of the test's own under the system's temporary folder, never the real local application data.
    fn test_base(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("diskdome-{name}-{}", std::process::id()))
    }

    /// Writes `bytes` bytes as a file at `path`, its folder made if missing.
    fn put(path: &Path, bytes: usize) {
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("a folder");
        std::fs::write(path, vec![0u8; bytes]).expect("a file");
    }

    #[test]
    fn a_volumes_saved_scans_are_listed_newest_first_with_why_each_is_kept() {
        let base = test_base("list");
        let folder = scans_folder_in(&base, 0x1A2B_003C).expect("a folder");
        // 32 summaries, the newest the largest file; then files and a folder that are not summaries.
        for i in 0..32u64 {
            put(
                &folder.join(format!("{}.ddsum", 1_700_000_000 + i)),
                i as usize,
            );
        }
        put(&folder.join("notes.txt"), 1);
        put(&folder.join("4.ddsum"), 1);
        std::fs::create_dir_all(folder.join("0000000001.ddsum")).expect("a folder");

        let listed = list_in(&base, 0x1A2B_003C);
        let missing = list_in(&base, 0x0000_0001);
        let _ = std::fs::remove_dir_all(&base);

        let listed = listed.expect("a list");
        let rows: Vec<(u64, u64, Kept)> =
            listed.iter().map(|s| (s.time, s.bytes, s.kept)).collect();
        let expected: Vec<(u64, u64, Kept)> = (0..32u64)
            .rev()
            .map(|i| {
                let kept = if i >= 2 { Kept::Last } else { Kept::Monthly };
                (1_700_000_000 + i, i, kept)
            })
            .collect();
        assert_eq!(rows, expected);
        assert_eq!(listed[0].path, folder.join("1700000031.ddsum"));
        assert_eq!(
            missing.ok(),
            Some(Vec::new()),
            "a volume with no folder has none"
        );
    }

    #[test]
    fn every_volume_with_saved_scans_is_listed_by_serial() {
        let base = test_base("list-all");
        let scans = base.join("DiskDome").join("scans");
        put(&scans.join("C0FFEE00").join("1700000000.ddsum"), 3);
        put(&scans.join("0000BEEF").join("1700000001.ddsum"), 5);
        put(&scans.join("0000BEEF").join("1700000002.ddsum"), 5);
        // Not a volume's folder as DiskDome names one, a volume with no summary, a file.
        put(&scans.join("0000abcd").join("1700000003.ddsum"), 1);
        put(&scans.join("notes").join("1700000004.ddsum"), 1);
        std::fs::create_dir_all(scans.join("00000001")).expect("a folder");
        put(&scans.join("12345678"), 1);

        let all = list_all_in(&base);
        let _ = std::fs::remove_dir_all(&base);

        let rows: Vec<(u32, Vec<u64>)> = all
            .iter()
            .map(|(serial, scans)| (*serial, scans.iter().map(|s| s.time).collect()))
            .collect();
        assert_eq!(
            rows,
            [
                (0x0000_BEEF, vec![1_700_000_002, 1_700_000_001]),
                (0xC0FF_EE00, vec![1_700_000_000])
            ]
        );
    }

    #[test]
    fn deleting_a_saved_scan_removes_that_file_only() {
        let base = test_base("delete");
        let folder = scans_folder_in(&base, 7).expect("a folder");
        put(&folder.join("1700000000.ddsum"), 1);
        put(&folder.join("1700000001.ddsum"), 1);
        let scans = list_in(&base, 7).expect("a list");

        let result = delete_in(&base, &scans[1]);
        let left = listing(&folder);
        let _ = std::fs::remove_dir_all(&base);

        assert!(result.is_ok(), "{result:?}");
        assert_eq!(left, ["1700000001.ddsum"]);
    }

    #[test]
    fn deleting_anything_but_a_saved_scan_is_refused() {
        let base = test_base("delete-refused");
        let folder = scans_folder_in(&base, 7).expect("a folder");
        let outside = base.join("elsewhere").join("1700000000.ddsum");
        put(&outside, 1);
        put(&folder.join("1700000001.ddsum"), 1);
        put(&folder.join("notes.txt"), 1);
        std::fs::create_dir_all(folder.join("1700000002.ddsum")).expect("a folder");
        let scan = |path: PathBuf, time: u64| SavedScan {
            path,
            time,
            bytes: 1,
            kept: Kept::Last,
        };
        let refused = [
            // A summary's name outside the summaries' folder, also reached through «..».
            scan(outside.clone(), 1_700_000_000),
            scan(
                ["..", "..", "..", "elsewhere", "1700000000.ddsum"]
                    .iter()
                    .fold(folder.clone(), |path, name| path.join(name)),
                1_700_000_000,
            ),
            // Inside, but another time, not a summary's name, a folder.
            scan(folder.join("1700000001.ddsum"), 1_700_000_009),
            scan(folder.join("notes.txt"), 1_700_000_001),
            scan(folder.join("1700000002.ddsum"), 1_700_000_002),
        ];

        let results: Vec<Option<std::io::ErrorKind>> = refused
            .iter()
            .map(|s| delete_in(&base, s).err().map(|e| e.kind()))
            .collect();
        let mut left = listing(&base);
        left.retain(|name| name.ends_with(".ddsum") || name.ends_with(".txt"));
        let _ = std::fs::remove_dir_all(&base);

        assert_eq!(results, [Some(std::io::ErrorKind::InvalidInput); 5]);
        assert_eq!(left.len(), 4, "nothing was deleted: {left:?}");
    }

    /// Every file and folder below `folder`, as paths relative to it, sorted.
    fn listing(folder: &Path) -> Vec<String> {
        let mut names = Vec::new();
        for entry in std::fs::read_dir(folder).expect("a folder") {
            let entry = entry.expect("an entry");
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.path().is_dir() {
                names.extend(listing(&entry.path()).iter().map(|n| format!("{name}/{n}")));
            }
            names.push(name);
        }
        names.sort();
        names
    }

    #[test]
    fn pruning_deletes_only_old_summaries_of_its_own() {
        // A folder of the test's own, never the real local application data.
        let folder = std::env::temp_dir().join(format!("diskdome-prune-{}", std::process::id()));
        // A subfolder named as the oldest summary, and one holding a summary.
        std::fs::create_dir_all(folder.join("0000000001.ddsum")).expect("a folder");
        std::fs::create_dir_all(folder.join("inside")).expect("a folder");
        let write = |name: &str| std::fs::write(folder.join(name), b"x").expect("a file");
        write("inside/0000000002.ddsum");
        for foreign in [
            "notes.txt",
            "0000000003.txt",
            "4.ddsum",
            "0000000005.ddsum.bak",
        ] {
            write(foreign);
        }
        // 32 summaries of November 2023: the last thirty and the newer of the other two stay.
        for i in 0..32 {
            write(&format!("{}.ddsum", 1_700_000_000 + i));
        }
        let mut expected = listing(&folder);
        expected.retain(|name| name != "1700000000.ddsum");

        let result = prune(&folder);
        let left = listing(&folder);
        let _ = std::fs::remove_dir_all(&folder);

        assert!(result.is_ok(), "{result:?}");
        assert_eq!(left, expected);
    }

    #[test]
    fn the_scans_folder_is_made_under_the_base_by_serial() {
        // A folder of the test's own, never the real local application data.
        let base = std::env::temp_dir().join(format!("diskdome-summaries-{}", std::process::id()));
        let folder = scans_folder_in(&base, 0x1A2B_003C);
        let made = folder.as_ref().is_ok_and(|folder| folder.is_dir());
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(
            folder.ok(),
            Some(base.join("DiskDome").join("scans").join("1A2B003C"))
        );
        assert!(made, "the folder was not made");
    }

    #[test]
    fn windows_answers_the_volume_serial_and_the_local_data_folder() {
        let here = std::env::current_dir().expect("a working directory");
        let root = here
            .ancestors()
            .last()
            .expect("a root")
            .to_string_lossy()
            .into_owned();
        let serial = volume_serial(&root);
        let data = local_app_data();
        if cfg!(windows) {
            assert!(serial.is_some(), "the serial of {root}");
            assert!(data.is_some_and(|folder| folder.is_absolute()));
        }
        assert_eq!(volume_serial(r"Q:\no-such-volume\"), None);
    }
}
