//! Whether the app runs from a folder a standard user cannot write (`docs/architecture.md` › Administrator rights):
//! only there may it start the elevated scanner next to itself. From a per-user install or a portable copy, malware of
//! the same user could replace the scanner or plant a DLL beside it and be elevated by the user's own UAC click.

use std::path::{Path, PathBuf};

/// The running executable sits under Program Files (either of them), both paths resolved first so a junction or a
/// short name cannot pass for it. `false` when Windows cannot say, and on other platforms.
pub fn runs_from_protected_folder() -> bool {
    let Some(exe) = std::env::current_exe()
        .ok()
        .and_then(|exe| std::fs::canonicalize(exe).ok())
    else {
        return false;
    };
    let protected: Vec<PathBuf> = imp::program_files()
        .into_iter()
        .filter_map(|folder| std::fs::canonicalize(folder).ok())
        .collect();
    is_inside(&exe, &protected)
}

/// `path` lies inside one of `folders`, compared component by component («Program Files Extra» is not inside
/// «Program Files»).
fn is_inside(path: &Path, folders: &[PathBuf]) -> bool {
    folders
        .iter()
        .any(|folder| path != folder && path.starts_with(folder))
}

#[cfg(windows)]
mod imp {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use std::path::PathBuf;
    use std::ptr::null_mut;

    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{
        FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, KF_FLAG_DEFAULT, SHGetKnownFolderPath,
    };
    use windows_sys::core::GUID;

    /// Program Files and Program Files (x86), from the known folders rather than environment variables a parent
    /// process could set.
    pub fn program_files() -> Vec<PathBuf> {
        [FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86]
            .iter()
            .filter_map(known_folder)
            .collect()
    }

    fn known_folder(id: &GUID) -> Option<PathBuf> {
        let mut path = null_mut();
        // SAFETY: a known folder id; `path` receives a NUL-terminated string freed below, even on failure.
        let result =
            unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT as u32, null_mut(), &mut path) };
        let folder = (result >= 0 && !path.is_null()).then(|| {
            // SAFETY: `path` is NUL-terminated.
            let len = (0..).take_while(|&i| unsafe { *path.add(i) } != 0).count();
            // SAFETY: `len` characters before the NUL.
            PathBuf::from(OsString::from_wide(unsafe {
                std::slice::from_raw_parts(path, len)
            }))
        });
        // SAFETY: allocated by SHGetKnownFolderPath for the caller to free; null is allowed.
        unsafe { CoTaskMemFree(path.cast()) };
        folder
    }
}

#[cfg(not(windows))]
mod imp {
    use std::path::PathBuf;

    /// No elevated scanner on this platform: no folder qualifies.
    pub fn program_files() -> Vec<PathBuf> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{is_inside, runs_from_protected_folder};

    #[test]
    fn only_a_path_below_program_files_is_protected() {
        let protected = [PathBuf::from("C:/Program Files")];
        assert!(is_inside(
            Path::new("C:/Program Files/DiskDome/diskdome.exe"),
            &protected
        ));
        for outside in [
            "C:/Program Files Extra/diskdome.exe",
            "C:/Users/me/Downloads/diskdome.exe",
            "C:/Program Files",
        ] {
            assert!(!is_inside(Path::new(outside), &protected), "{outside}");
        }
        assert!(!is_inside(Path::new("C:/Program Files/x.exe"), &[]));
    }

    #[test]
    fn a_test_binary_does_not_run_from_a_protected_folder() {
        // Tests run from `target\`, which the user can write: they always see the folder walk.
        assert!(!runs_from_protected_folder());
    }
}
