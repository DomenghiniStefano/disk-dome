//! System items (`docs/screens.md` § 6.4 point 3, § 4.9 the «system» badge): Windows' own folders and the files a drive's
//! root holds for Windows, which every deletion leaves out until the user includes them.

use crate::Tree;
use crate::paths::{
    below, chain, drive_depth, is_share, local_drive, names_of, same_name, starts_with,
};

/// The files a drive's root holds that Windows keeps open while it runs (the page, hibernation and swap files): a
/// delete fails on them, they are shrunk in Windows' settings (§ 6.4 point 3).
const LOCKED_AT_DRIVE_ROOT: [&str; 3] = ["pagefile.sys", "hiberfil.sys", "swapfile.sys"];

/// What else a drive's root holds for Windows, besides the `$` names (the NTFS metafiles, `$Recycle.Bin`, `$Extend`…).
const AT_DRIVE_ROOT: [&str; 5] = [
    "System Volume Information",
    "Recovery",
    "Boot",
    "bootmgr",
    "BOOTNXT",
];

/// Windows' folders as seen from one scan: built once per scanned drive or folder, read by [`is_protected`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SystemPlaces {
    /// Each folder's names below the scanned root; empty when the folder holds the whole scan.
    folders: Vec<Vec<String>>,
    /// The scan is of a drive's root, where [`AT_DRIVE_ROOT`] and the `$` names live.
    drive_root: bool,
}

impl SystemPlaces {
    /// Windows' `folders` (whole paths: `C:\Windows`, `C:\Program Files`…) for a scan of `scanned` (`C:\` or a folder).
    pub fn new(scanned: &str, folders: &[String]) -> Self {
        let root = names_of(scanned);
        let depth = drive_depth(scanned);
        let mut folders: Vec<Vec<String>> =
            folders.iter().filter_map(|f| below(scanned, f)).collect();
        // A scan inside what a drive's root holds for Windows (`C:\Recovery`, `C:\$Recycle.Bin\…`) is judged by its
        // place on the volume, as the root's scan judges the same items: all of it is system.
        if depth
            .and_then(|d| root.get(d))
            .is_some_and(|top| is_root_item(top))
        {
            folders.push(Vec::new());
        }
        Self {
            folders,
            drive_root: depth == Some(root.len()),
        }
    }

    /// [`SystemPlaces::new`] for every spelling of `scanned`, so none hides Windows' folders: as typed, this PC's
    /// administrative share as its drive (`\\localhost\C$` is `C:\`; `this_pc`, this PC's name), and where a local
    /// path really is (`real`: short names, a `subst` drive, links resolved; never asked about a share).
    pub fn spelled(
        scanned: &str,
        this_pc: &str,
        real: impl Fn(&str) -> Option<String>,
        folders: &[String],
    ) -> Self {
        let mut spellings = vec![scanned.to_owned()];
        spellings.extend(local_drive(scanned, this_pc));
        if let Some(found) = spellings
            .last()
            .filter(|s| !is_share(s))
            .and_then(|s| real(s))
        {
            spellings.extend(local_drive(&found, this_pc));
            spellings.push(found);
        }
        spellings
            .iter()
            .fold(Self::default(), |all, s| all.or(Self::new(s, folders)))
    }

    /// What `self` or `other` protects: two spellings of one scanned root, or two answers for it (the last lookup and
    /// what was known before).
    pub fn or(mut self, other: Self) -> Self {
        for folder in other.folders {
            if !self.folders.contains(&folder) {
                self.folders.push(folder);
            }
        }
        self.drive_root |= other.drive_root;
        self
    }
}

/// Whether `top`, a name right below a drive's root, is one Windows keeps there: a `$` name or [`AT_DRIVE_ROOT`] and
/// [`LOCKED_AT_DRIVE_ROOT`], whatever its case.
fn is_root_item(top: &str) -> bool {
    top.starts_with('$')
        || AT_DRIVE_ROOT
            .iter()
            .chain(&LOCKED_AT_DRIVE_ROOT)
            .any(|n| same_name(top, n))
}

/// Whether entry `i` is a system item: one of Windows' folders or inside one, or at a drive's root a file or folder
/// Windows keeps there (the page and hibernation files, the metafiles…) or inside one. Names compare as Windows does,
/// whatever their case.
pub fn is_protected(tree: &Tree, i: u32, places: &SystemPlaces) -> bool {
    let names: Vec<&str> = chain(tree, i).iter().map(|&e| tree.name(e)).collect();
    is_protected_at(&names, places)
}

/// Whether the place at `names` below the root of `places`' scan is a system item: [`is_protected`]'s rule for a place
/// the tree does not hold (the item a move would replace, the folder it would merge into).
pub fn is_protected_at(names: &[&str], places: &SystemPlaces) -> bool {
    places.folders.iter().any(|f| starts_with(names, f))
        || places.drive_root && names.first().is_some_and(|top| is_root_item(top))
}

/// Whether entry `i` is one of the files Windows keeps open at a drive's root ([`LOCKED_AT_DRIVE_ROOT`]): `places` of
/// a drive's scan, the entry right below its root, its name compared as Windows does.
pub fn is_locked(tree: &Tree, i: u32, places: &SystemPlaces) -> bool {
    places.drive_root
        && i != tree.root
        && tree.parent.get(i as usize) == Some(&tree.root)
        && LOCKED_AT_DRIVE_ROOT
            .iter()
            .any(|n| same_name(tree.name(i), n))
}

#[cfg(test)]
mod tests {
    use super::{SystemPlaces, is_locked, is_protected};
    use crate::Tree;
    use crate::testing::add;

    /// `.` holding `WINDOWS\System32\kernel32.dll`, `program files\App`, `Users\me\pagefile.sys`, the root's
    /// `pagefile.sys`, `hiberfil.sys`, `swapfile.sys`, `$MFT`, `$Extend\$UsnJrnl` and `Recovery`.
    fn drive() -> (Tree, Vec<(&'static str, u32)>) {
        let mut t = Tree::default();
        let root = add(&mut t, ".", 0, 0, true);
        let windows = add(&mut t, "WINDOWS", root, 0, true);
        let system32 = add(&mut t, "System32", windows, 0, true);
        let kernel = add(&mut t, "kernel32.dll", system32, 1, false);
        let program_files = add(&mut t, "program files", root, 0, true);
        let app = add(&mut t, "App", program_files, 0, true);
        let users = add(&mut t, "Users", root, 0, true);
        let me = add(&mut t, "me", users, 0, true);
        let user_pagefile = add(&mut t, "pagefile.sys", me, 1, false);
        let pagefile = add(&mut t, "pagefile.sys", root, 1, false);
        let hiberfil = add(&mut t, "HIBERFIL.SYS", root, 1, false);
        let swapfile = add(&mut t, "swapfile.sys", root, 1, false);
        let mft = add(&mut t, "$MFT", root, 1, false);
        let extend = add(&mut t, "$Extend", root, 0, true);
        let usn = add(&mut t, "$UsnJrnl", extend, 1, false);
        let recovery = add(&mut t, "Recovery", root, 0, true);
        t.finish(root);
        let named = vec![
            ("Windows", windows),
            ("System32", system32),
            ("kernel32.dll", kernel),
            ("Program Files", program_files),
            ("App", app),
            ("Users", users),
            ("me", me),
            ("Users\\me\\pagefile.sys", user_pagefile),
            ("pagefile.sys", pagefile),
            ("hiberfil.sys", hiberfil),
            ("swapfile.sys", swapfile),
            ("$MFT", mft),
            ("$Extend", extend),
            ("$UsnJrnl", usn),
            ("Recovery", recovery),
        ];
        (t, named)
    }

    fn windows_places(scanned: &str) -> SystemPlaces {
        SystemPlaces::new(
            scanned,
            &[r"c:\windows".into(), r"\\?\C:\Program Files\".into()],
        )
    }

    fn protected<'a>(t: &Tree, places: &SystemPlaces, named: &[(&'a str, u32)]) -> Vec<&'a str> {
        named
            .iter()
            .filter(|&&(_, i)| is_protected(t, i, places))
            .map(|&(name, _)| name)
            .collect()
    }

    #[test]
    fn system_paths_compare_whatever_their_case() {
        let (t, named) = drive();
        let found = protected(&t, &windows_places(r"C:\"), &named);
        for name in [
            "Windows",
            "System32",
            "kernel32.dll",
            "Program Files",
            "App",
        ] {
            assert!(found.contains(&name), "{name} is a system item: {found:?}");
        }
        for name in ["Users", "me"] {
            assert!(!found.contains(&name), "{name} is the user's: {found:?}");
        }
    }

    #[test]
    fn a_drive_root_protects_its_metafiles_and_windows_files() {
        let (t, named) = drive();
        let found = protected(&t, &windows_places(r"C:\"), &named);
        for name in [
            "pagefile.sys",
            "hiberfil.sys",
            "swapfile.sys",
            "$MFT",
            "$Extend",
            "$UsnJrnl",
            "Recovery",
        ] {
            assert!(found.contains(&name), "{name} at the root: {found:?}");
        }
        assert!(
            !found.contains(&"Users\\me\\pagefile.sys"),
            "a pagefile.sys elsewhere is the user's file: {found:?}"
        );
    }

    #[test]
    fn the_page_files_at_a_drive_root_are_locked() {
        let (t, named) = drive();
        let places = windows_places(r"C:\");
        let locked: Vec<&str> = named
            .iter()
            .filter(|&&(_, i)| is_locked(&t, i, &places))
            .map(|&(name, _)| name)
            .collect();
        assert_eq!(locked, ["pagefile.sys", "hiberfil.sys", "swapfile.sys"]);
        let folder = windows_places(r"D:\Backup");
        assert!(
            named.iter().all(|&(_, i)| !is_locked(&t, i, &folder)),
            "a folder scan has no drive root"
        );
    }

    #[test]
    fn a_folder_scan_has_no_drive_root_names() {
        let (t, named) = drive();
        let found = protected(&t, &windows_places(r"D:\Backup"), &named);
        assert!(found.is_empty(), "nothing of C: in D:\\Backup: {found:?}");
    }

    #[test]
    fn a_folder_tab_inside_a_drive_roots_windows_item_is_all_system() {
        let (t, named) = drive();
        for scanned in [
            r"C:\Recovery",
            r"c:\$Recycle.Bin\S-1-5-21",
            r"\\?\C:\System Volume Information",
            r"E:\boot",
        ] {
            let places = windows_places(scanned);
            assert!(
                named.iter().all(|&(_, i)| is_protected(&t, i, &places)),
                "everything in {scanned} is a system item"
            );
        }
        for scanned in [r"C:\Users", r"D:\Backup\Recovery"] {
            let found = protected(&t, &windows_places(scanned), &named);
            assert!(found.is_empty(), "{scanned} is the user's: {found:?}");
        }
    }

    #[test]
    fn an_administrative_share_is_a_drive_root() {
        let (t, named) = drive();
        let found = protected(&t, &windows_places(r"\\server\C$\"), &named);
        for name in ["pagefile.sys", "$MFT", "$Extend", "Recovery"] {
            assert!(
                found.contains(&name),
                "{name} at the share's root: {found:?}"
            );
        }
        let share = protected(&t, &windows_places(r"\\server\share"), &named);
        assert!(share.is_empty(), "a share is no drive's root: {share:?}");
    }

    /// `real` as Windows would answer for a short name, a `subst` drive, a drive mapped to this PC's own share and a
    /// mapped drive.
    fn real(path: &str) -> Option<String> {
        match path {
            r"C:\PROGRA~1" => Some(r"C:\Program Files".into()),
            r"S:\" => Some(r"C:\Windows".into()),
            r"Y:\" => Some(r"\\localhost\C$\Windows".into()),
            r"Z:\" => Some(r"\\server\share".into()),
            _ => None,
        }
    }

    #[test]
    fn every_spelling_of_a_root_finds_windows_folders() {
        let (t, named) = drive();
        let folders = [r"C:\Windows".to_owned(), r"\\?\C:\Program Files".to_owned()];
        for scanned in [
            r"C:\PROGRA~1",
            r"S:\",
            r"Y:\",
            r"\\localhost\C$\Windows",
            r"\\?\UNC\MyPc\c$\program files\App",
            r"\\127.0.0.1\C$\PROGRA~1",
        ] {
            let places = SystemPlaces::spelled(scanned, "mypc", real, &folders);
            assert!(
                named.iter().all(|&(_, i)| is_protected(&t, i, &places)),
                "everything in {scanned} is a system item"
            );
        }
        let elsewhere = SystemPlaces::spelled(r"\\other\C$\Windows", "mypc", real, &folders);
        let found = protected(&t, &elsewhere, &named);
        assert!(
            found.is_empty(),
            "another PC's folders are not this PC's: {found:?}"
        );
    }

    #[test]
    fn a_drive_spelled_as_a_share_keeps_its_root_names() {
        let (t, named) = drive();
        let places = SystemPlaces::spelled(r"Z:\", "mypc", real, &[]);
        let found = protected(&t, &places, &named);
        for name in ["pagefile.sys", "$MFT", "Recovery"] {
            assert!(found.contains(&name), "{name} at Z:'s root: {found:?}");
        }
    }

    #[test]
    fn a_scan_inside_windows_is_all_system() {
        let (t, named) = drive();
        let places = windows_places(r"C:\Windows\WinSxS");
        assert!(named.iter().all(|&(_, i)| is_protected(&t, i, &places)));
    }
}
