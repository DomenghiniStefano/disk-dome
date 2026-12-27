//! Where the saved scan summaries go (`docs/screens.md` § 4.8): `%LOCALAPPDATA%\DiskDome\scans\<volume serial>\`, the
//! serial so a drive keeps its summaries when its letter changes, and the deletion of the old ones. What is written
//! there, and when, is the caller's (`diskdome_core::Summary`).

use std::io;
use std::path::{Path, PathBuf};

use diskdome_core::{Summary, to_prune};

/// The app's folder under the local application data (the settings' too), and the summaries' folder inside it.
pub const APP: &str = "DiskDome";
const SCANS: &str = "scans";

/// The folder of the summaries of the volume holding `root` («C:\»), created if missing.
pub fn scans_folder(root: &str) -> io::Result<PathBuf> {
    let missing = |what: &str| io::Error::new(io::ErrorKind::NotFound, what);
    let base = local_app_data().ok_or_else(|| missing("no local application data folder"))?;
    let serial = volume_serial(root).ok_or_else(|| missing("no volume serial number"))?;
    scans_folder_in(&base, serial)
}

/// `base\DiskDome\scans\<serial in 8 hex digits>`, as `vol` writes it without the dash, created if missing.
pub fn scans_folder_in(base: &Path, serial: u32) -> io::Result<PathBuf> {
    let folder = base.join(APP).join(SCANS).join(format!("{serial:08X}"));
    std::fs::create_dir_all(&folder)?;
    Ok(folder)
}

/// Deletes the summaries in `folder` that are no longer kept (`diskdome_core::to_prune`): only files named as DiskDome
/// names a summary, never anything else, no subfolder. For good, not to the Recycle Bin: they are DiskDome's own cache
/// files, not the user's. One that cannot be deleted does not stop the others; the last error is returned.
pub fn prune(folder: &Path) -> io::Result<()> {
    let mut times = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_type()?.is_file()
            && let Some(time) = entry.file_name().to_str().and_then(Summary::time_of)
        {
            times.push(time);
        }
    }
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
    use std::path::Path;

    use super::{local_app_data, prune, scans_folder_in, volume_serial};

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
