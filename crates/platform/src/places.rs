//! The folders the system items and Clean-up's groups are found by (`docs/screens.md` § 6.4 point 3, § 6.8): Windows'
//! own folders, the user's Temp and Downloads, and the user's folders Clean-up must never take for either, from
//! `SHGetKnownFolderPath`. Each path is resolved to its long form (`STEFA~1` names, links) so it matches the scanned
//! tree's names.

use diskdome_core::cleanup::UserPlaces;
use diskdome_core::protected::SystemPlaces;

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
    ids.iter()
        .filter_map(crate::known_folder)
        .map(long)
        .collect()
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
