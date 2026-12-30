//! The folders the system items and Clean-up's groups are found by (`docs/screens.md` § 6.4 point 3, § 6.8): Windows'
//! own folders, the user's Temp and Downloads, and the user's folders Clean-up must never take for either, from
//! `SHGetKnownFolderPath`. Each path is resolved to its long form (`STEFA~1` names, links) so it matches the scanned
//! tree's names. Also the local application data, where the settings and the scan summaries go.

use std::path::PathBuf;

use diskdome_core::cleanup::UserPlaces;
use diskdome_core::protected::SystemPlaces;

/// `%LOCALAPPDATA%` from the known folder, not the environment variable a parent process could set.
#[cfg(windows)]
pub fn local_app_data() -> Option<PathBuf> {
    known_folder(&windows_sys::Win32::UI::Shell::FOLDERID_LocalAppData)
}

/// The local application data: not implemented on this platform yet.
#[cfg(not(windows))]
pub fn local_app_data() -> Option<PathBuf> {
    None
}

/// A Windows known folder's path (`SHGetKnownFolderPath`), `None` when Windows cannot say.
#[cfg(windows)]
pub(crate) fn known_folder(id: &windows_sys::core::GUID) -> Option<PathBuf> {
    use std::ptr::null_mut;

    use windows_sys::Win32::UI::Shell::{KF_FLAG_DEFAULT, SHGetKnownFolderPath};

    let mut path = null_mut();
    // SAFETY: a known folder id; `path` receives a NUL-terminated string, taken and freed below even on failure.
    let result = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT as u32, null_mut(), &mut path) };
    // SAFETY: null or the string SHGetKnownFolderPath allocated for the caller, taken once.
    let folder = unsafe { take_co_task_path(path) };
    folder.filter(|_| result >= 0)
}

/// The path in a NUL-terminated string a Windows call allocated for the caller (`CoTaskMemAlloc`), which is freed here;
/// `None` for a null pointer.
///
/// # Safety
/// `text` is null or a NUL-terminated string from `CoTaskMemAlloc` that nothing else frees or uses afterwards.
#[cfg(windows)]
pub(crate) unsafe fn take_co_task_path(text: windows_sys::core::PWSTR) -> Option<PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    use windows_sys::Win32::System::Com::CoTaskMemFree;

    let path = (!text.is_null()).then(|| {
        // SAFETY: `text` is NUL-terminated (the caller's promise).
        let len = (0..).take_while(|&i| unsafe { *text.add(i) } != 0).count();
        // SAFETY: `len` characters before the NUL.
        PathBuf::from(OsString::from_wide(unsafe {
            std::slice::from_raw_parts(text, len)
        }))
    });
    // SAFETY: allocated with CoTaskMemAlloc for the caller, freed once; null is allowed.
    unsafe { CoTaskMemFree(text.cast()) };
    path
}

/// Windows' own folders as seen from a scan of `scanned` (a drive root `C:\` or a folder).
#[cfg(windows)]
pub fn system_places(scanned: &str) -> SystemPlaces {
    use windows_sys::Win32::UI::Shell::{
        FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, FOLDERID_Windows,
    };

    SystemPlaces::new(
        scanned,
        &known(&[
            FOLDERID_Windows,
            FOLDERID_ProgramFiles,
            FOLDERID_ProgramFilesX86,
        ]),
    )
}

/// The user's Temp and Downloads as seen from a scan of `scanned`, each refused by [`UserPlaces::new`] when it could
/// hold the user's own files or the scan lies inside it. Their long forms may come verbatim (`\\?\C:\…`,
/// `\\?\UNC\server\share\…`), which the engine reads as the scan names them.
#[cfg(windows)]
pub fn user_places(scanned: &str) -> UserPlaces {
    use windows_sys::Win32::UI::Shell::{
        FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_LocalAppData,
        FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Profile, FOLDERID_RoamingAppData,
        FOLDERID_Videos,
    };

    // `GetTempPath2W`: `%TMP%`, `%TEMP%`, else the profile or Windows' folder, which `UserPlaces::new` refuses.
    let temp = long(std::env::temp_dir());
    let downloads = known(&[FOLDERID_Downloads]).pop();
    let personal = known(&[
        FOLDERID_Profile,
        FOLDERID_Desktop,
        FOLDERID_Documents,
        FOLDERID_Pictures,
        FOLDERID_Videos,
        FOLDERID_Music,
        FOLDERID_LocalAppData,
        FOLDERID_RoamingAppData,
    ]);
    UserPlaces::new(
        scanned,
        Some(temp.as_str()),
        downloads.as_deref(),
        &personal,
    )
}

/// The known folders Windows can name, each in its long form.
#[cfg(windows)]
fn known(ids: &[windows_sys::core::GUID]) -> Vec<String> {
    ids.iter().filter_map(known_folder).map(long).collect()
}

/// `path` with its long names and links resolved, as the scan sees it; as given when Windows cannot resolve it.
#[cfg(windows)]
fn long(path: std::path::PathBuf) -> String {
    std::fs::canonicalize(&path)
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

/// No system folders known on this platform yet.
#[cfg(not(windows))]
pub fn system_places(scanned: &str) -> SystemPlaces {
    SystemPlaces::new(scanned, &[])
}

/// No user places known on this platform yet: Clean-up finds only rebuildable folders.
#[cfg(not(windows))]
pub fn user_places(scanned: &str) -> UserPlaces {
    UserPlaces::new(scanned, None, None, &[])
}

#[cfg(test)]
mod tests {
    use diskdome_core::cleanup::UserPlaces;
    use diskdome_core::protected::SystemPlaces;

    /// Reads only where Windows' and the user's folders are; nothing is opened for writing.
    #[test]
    fn this_pcs_places_are_found_on_windows() {
        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()) + "\\";
        let system = super::system_places(&drive);
        let user = super::user_places(&drive);
        if cfg!(windows) {
            assert_ne!(
                system,
                SystemPlaces::new(&drive, &[]),
                "Windows' folders are on the system drive"
            );
            assert_ne!(
                user,
                UserPlaces::default(),
                "Temp or Downloads are on the system drive"
            );
        }
    }
}
