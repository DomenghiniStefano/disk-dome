//! The folders the system items and Clean-up's groups are found by (`docs/screens.md` § 6.4 point 3, § 6.8): Windows'
//! own folders, the user's Temp and Downloads, and the user's folders Clean-up must never take for either, from
//! `SHGetKnownFolderPath`. Each path is resolved to its long form (`STEFA~1` names, links) so it matches the scanned
//! tree's names. Also the local application data, where the settings and the scan summaries go.

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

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

/// Each scanned root of the session (its tabs and the drives a move reaches, a handful) with Windows' folders as seen
/// from it: the selection bar and rename ask on every refresh and keystroke, and the answer costs system calls.
type Kept = Vec<(String, SystemPlaces)>;

static KEPT: Mutex<Kept> = Mutex::new(Vec::new());

/// Windows' own folders as seen from a scan of `scanned` (a drive root `C:\` or a folder), every spelling of the root
/// included (`SystemPlaces::spelled`), looked up again and added to what was known (a failed lookup, a `subst`
/// retargeted since, never lowers it). Touches the scanned root (a mapped drive's server, a sleeping disk): called on the
/// scan's worker at the start of every scan, never on the interface's thread.
pub fn resolve_system_places(scanned: &str) -> SystemPlaces {
    keep(&KEPT, scanned, spelled(scanned, Look::RealPath))
}

/// [`resolve_system_places`]' last answer for `scanned`, for the interface's thread. A root not scanned yet (the
/// existing item of a move's conflict, already given by its real path) gets the answer as spelled, without opening it.
pub fn system_places(scanned: &str) -> SystemPlaces {
    answered(&KEPT, scanned, spelled)
}

/// Whether the root's real path is asked of Windows (which opens it) or only its spellings are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    RealPath,
    Spelling,
}

/// `kept`'s answer for `scanned`, else `compute(Look::Spelling)` kept.
fn answered(
    kept: &Mutex<Kept>,
    scanned: &str,
    compute: impl FnOnce(&str, Look) -> SystemPlaces,
) -> SystemPlaces {
    let known = kept
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|(root, _)| root == scanned)
        .map(|(_, places)| places.clone());
    known.unwrap_or_else(|| keep(kept, scanned, compute(scanned, Look::Spelling)))
}

/// `places` added to what `kept` knows of `scanned` (never less than before), kept and returned.
fn keep(kept: &Mutex<Kept>, scanned: &str, places: SystemPlaces) -> SystemPlaces {
    let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
    match kept.iter_mut().find(|(root, _)| root == scanned) {
        Some((_, old)) => {
            *old = places.or(old.clone());
            old.clone()
        }
        None => {
            kept.push((scanned.to_owned(), places.clone()));
            places
        }
    }
}

/// Windows' own folders as seen from `scanned`, its real path asked only with [`Look::RealPath`].
#[cfg(windows)]
fn spelled(scanned: &str, look: Look) -> SystemPlaces {
    use windows_sys::Win32::UI::Shell::{
        FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, FOLDERID_Windows,
    };

    let this_pc = std::env::var("COMPUTERNAME").unwrap_or_default();
    let real = |path: &str| match look {
        Look::RealPath => crate::file_ops::real_path(std::path::Path::new(path))
            .map(|real| real.to_string_lossy().into_owned()),
        Look::Spelling => None,
    };
    SystemPlaces::spelled(
        scanned,
        &this_pc,
        real,
        &known(&[
            FOLDERID_Windows,
            FOLDERID_ProgramFiles,
            FOLDERID_ProgramFilesX86,
        ]),
    )
}

/// No system folders known on this platform yet.
#[cfg(not(windows))]
fn spelled(scanned: &str, _look: Look) -> SystemPlaces {
    SystemPlaces::new(scanned, &[])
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

/// No user places known on this platform yet: Clean-up finds only rebuildable folders.
#[cfg(not(windows))]
pub fn user_places(scanned: &str) -> UserPlaces {
    UserPlaces::new(scanned, None, None, &[])
}

#[cfg(test)]
mod tests {
    use super::{Kept, Look, answered, keep};
    use diskdome_core::cleanup::UserPlaces;
    use diskdome_core::protected::SystemPlaces;
    use std::sync::Mutex;

    const ROOT: &str = r"D:\Work";

    /// Nothing of `ROOT` is Windows'.
    fn none() -> SystemPlaces {
        SystemPlaces::new(ROOT, &[])
    }

    /// All of `ROOT` is Windows' (a `subst` into `C:\Windows`, as its real path tells).
    fn all() -> SystemPlaces {
        SystemPlaces::new(ROOT, &[ROOT.to_owned()])
    }

    #[test]
    fn a_root_not_scanned_yet_is_not_opened() {
        let kept: Mutex<Kept> = Mutex::new(Vec::new());
        let places = answered(&kept, ROOT, |_, look| {
            assert_eq!(
                look,
                Look::Spelling,
                "the interface's thread never opens a root"
            );
            all()
        });
        assert_eq!(places, all());
    }

    #[test]
    fn a_scanned_roots_answer_is_read_not_looked_up() {
        let kept: Mutex<Kept> = Mutex::new(Vec::new());
        keep(&kept, ROOT, all());
        let places = answered(&kept, ROOT, |_, _| {
            panic!("a scanned root is not looked up again on the interface's thread")
        });
        assert_eq!(places, all());
    }

    #[test]
    fn a_new_lookup_never_lowers_what_was_known() {
        let kept: Mutex<Kept> = Mutex::new(Vec::new());
        keep(&kept, ROOT, all());
        assert_eq!(
            keep(&kept, ROOT, none()),
            all(),
            "a failed lookup keeps the protection"
        );
        assert_eq!(answered(&kept, ROOT, |_, _| none()), all());
        let other: Mutex<Kept> = Mutex::new(Vec::new());
        keep(&other, ROOT, none());
        assert_eq!(
            keep(&other, ROOT, all()),
            all(),
            "a retargeted root is picked up at the next scan"
        );
    }

    /// Reads only where Windows' folders are: this PC's own share is read by its spelling, never opened.
    #[test]
    fn this_pcs_own_share_of_windows_is_windows() {
        let windows = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let share = format!(r"\\localhost\{}", windows.replacen(':', "$", 1));
        if cfg!(windows) {
            assert_ne!(super::system_places(&share), SystemPlaces::new(&share, &[]));
        }
    }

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
