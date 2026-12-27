//! Where the saved scan summaries go (`docs/screens.md` § 4.8): `%LOCALAPPDATA%\DiskDome\scans\<volume serial>\`, the
//! serial so a drive keeps its summaries when its letter changes. Paths only: what is written there, and when, is the
//! caller's (`diskdome_core::Summary`).

use std::io;
use std::path::{Path, PathBuf};

/// The app's folder under the local application data, and the summaries' folder inside it.
const APP: &str = "DiskDome";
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
    use super::{local_app_data, scans_folder_in, volume_serial};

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
