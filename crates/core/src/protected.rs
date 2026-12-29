//! System items (`docs/screens.md` § 6.4 point 3, § 4.9 the «system» badge): Windows' own folders and the files a drive's
//! root holds for Windows, which every deletion leaves out until the user includes them. Also the path helpers Clean-up
//! shares (`crate::cleanup`): names compared as Windows compares them, a place's path seen from the scanned root.

use crate::{NONE, Tree};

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
        Self {
            folders: folders.iter().filter_map(|f| below(scanned, f)).collect(),
            drive_root: root.len() == 1 && root[0].ends_with(':'),
        }
    }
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
        || places.drive_root
            && names.first().is_some_and(|top| {
                top.starts_with('$')
                    || AT_DRIVE_ROOT
                        .iter()
                        .chain(&LOCKED_AT_DRIVE_ROOT)
                        .any(|n| same_name(top, n))
            })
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

/// Whether two names are the same file name for Windows, which ignores case.
pub fn same_name(a: &str, b: &str) -> bool {
    a.chars()
        .flat_map(char::to_lowercase)
        .eq(b.chars().flat_map(char::to_lowercase))
}

/// The prefix of a verbatim path (`\\?\C:\x`), as `std::fs::canonicalize` gives them on Windows.
const VERBATIM: &str = r"\\?\";
/// The prefix of a share's verbatim path (`\\?\UNC\server\share`, which is `\\server\share`).
const VERBATIM_SHARE: &str = r"\\?\UNC\";

/// `path` without its verbatim share prefix, compared whatever its case as Windows does; `None` when it has none.
fn strip_verbatim_share(path: &str) -> Option<&str> {
    path.get(..VERBATIM_SHARE.len())
        .is_some_and(|p| p.eq_ignore_ascii_case(VERBATIM_SHARE))
        .then(|| &path[VERBATIM_SHARE.len()..])
}

/// Whether `path` is on a network share (`\\server\share…`, `\\?\UNC\server\share…`), whose root is two names deep.
pub(crate) fn is_share(path: &str) -> bool {
    strip_verbatim_share(path).is_some() || path.starts_with(r"\\") && !path.starts_with(VERBATIM)
}

/// The names of a whole path (`C:\Users\x`, `\\?\C:\Users\x`, `\\server\share\x`, `\\?\UNC\server\share\x`,
/// `/home/x`), without empty ones and `.`: a share's names begin with its server's.
pub(crate) fn names_of(path: &str) -> Vec<&str> {
    let path = strip_verbatim_share(path)
        .or_else(|| path.strip_prefix(VERBATIM))
        .unwrap_or(path);
    path.split(['\\', '/'])
        .filter(|n| !n.is_empty() && *n != ".")
        .collect()
}

/// Whether `names` begins with every name of `prefix`.
pub(crate) fn starts_with(names: &[impl AsRef<str>], prefix: &[impl AsRef<str>]) -> bool {
    prefix.len() <= names.len()
        && names
            .iter()
            .zip(prefix)
            .all(|(n, p)| same_name(n.as_ref(), p.as_ref()))
}

/// `path`'s names below the scanned root `scanned`: empty when `path` is the root or holds it, `None` when it is
/// elsewhere (or is no path at all).
pub(crate) fn below(scanned: &str, path: &str) -> Option<Vec<String>> {
    let (root, place) = (names_of(scanned), names_of(path));
    if place.is_empty() {
        return None;
    }
    if starts_with(&root, &place) {
        return Some(Vec::new());
    }
    starts_with(&place, &root).then(|| place[root.len()..].iter().map(|n| n.to_string()).collect())
}

/// The entries from the root's child down to `i` (empty for the root), walking up the parents.
pub(crate) fn chain(tree: &Tree, i: u32) -> Vec<u32> {
    let mut chain = Vec::new();
    let mut node = i;
    while node != tree.root && node != NONE && chain.len() < tree.len() {
        chain.push(node);
        node = tree.parent[node as usize];
    }
    chain.reverse();
    chain
}

/// The folder at `names` below the root (the root for none), compared as Windows does.
pub fn find(tree: &Tree, names: &[String]) -> Option<u32> {
    names.iter().try_fold(tree.root, |folder, name| {
        tree.children(folder)
            .iter()
            .copied()
            .find(|&c| tree.is_dir(c) && same_name(tree.name(c), name))
    })
}

#[cfg(test)]
mod tests {
    use super::{SystemPlaces, is_locked, is_protected, is_share, names_of};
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
    fn a_verbatim_share_path_names_the_share() {
        for path in [
            r"\\server\share\x",
            r"\\?\UNC\server\share\x",
            r"\\?\unc\server\share\x",
        ] {
            assert_eq!(names_of(path), ["server", "share", "x"], "{path}");
            assert!(is_share(path), "{path}");
        }
        assert_eq!(names_of(r"\\?\C:\Users"), ["C:", "Users"]);
        assert!(!is_share(r"\\?\C:\Users"));
        assert!(!is_share(r"C:\Users"));
    }

    #[test]
    fn a_scan_inside_windows_is_all_system() {
        let (t, named) = drive();
        let places = windows_places(r"C:\Windows\WinSxS");
        assert!(named.iter().all(|&(_, i)| is_protected(&t, i, &places)));
    }
}
