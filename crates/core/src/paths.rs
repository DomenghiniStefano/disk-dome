//! Names and paths as Windows reads them: two names compared whatever their case, a whole path's names, a place's path
//! seen from the scanned root, and the folder at such a path in the tree. Shared by the system items
//! (`crate::protected`), Clean-up (`crate::cleanup`), the filters (`crate::Filter`) and the interface's file actions.

use crate::Tree;

/// Whether two names are the same file name for Windows, which ignores case.
pub fn same_name(a: &str, b: &str) -> bool {
    same_name_bytes(a.as_bytes(), b)
}

/// [`same_name`] for a name as the tree holds it. Two ASCII names compare as bytes (the same answer, and most names
/// are ASCII); any other is lower-cased char by char, so nothing allocates. A name that is not UTF-8, which a scanner
/// never writes, matches nothing.
pub(crate) fn same_name_bytes(name: &[u8], part: &str) -> bool {
    if name.is_ascii() && part.is_ascii() {
        return name.eq_ignore_ascii_case(part.as_bytes());
    }
    std::str::from_utf8(name).is_ok_and(|name| {
        name.chars()
            .flat_map(char::to_lowercase)
            .eq(part.chars().flat_map(char::to_lowercase))
    })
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

/// The names this PC answers to as a share's server, besides its own name.
const THIS_PC: [&str; 2] = ["localhost", "127.0.0.1"];

/// The drive letter of an administrative share's name (`C$`), which is that drive's root.
fn admin_share_letter(share: &str) -> Option<&str> {
    share
        .strip_suffix('$')
        .filter(|letter| letter.len() == 1 && letter.as_bytes()[0].is_ascii_alphabetic())
}

/// How many of `path`'s names make its drive's root: 1 for `C:\…` (`\\?\C:\…`, `\\.\C:\…`), 2 for a drive's
/// administrative share (`\\server\C$\…`); `None` off a drive (another share, `/home`).
pub(crate) fn drive_depth(path: &str) -> Option<usize> {
    let names = names_of(path);
    if names.first().is_some_and(|n| n.ends_with(':')) {
        Some(1)
    } else {
        (is_share(path)
            && names
                .get(1)
                .is_some_and(|s| admin_share_letter(s).is_some()))
        .then_some(2)
    }
}

/// `path` on this PC's administrative share of a drive (`\\localhost\C$\x`, `\\?\UNC\127.0.0.1\C$\x`, or with
/// `this_pc`, this PC's name) as that drive's path (`C:\x`); `None` for any other path.
pub(crate) fn local_drive(path: &str, this_pc: &str) -> Option<String> {
    if !is_share(path) {
        return None;
    }
    let names = names_of(path);
    let host = names.first()?;
    let letter = admin_share_letter(names.get(1)?)?;
    let local = same_name(host, this_pc) || THIS_PC.iter().any(|h| same_name(host, h));
    local.then(|| format!("{letter}:\\{}", names[2..].join("\\")))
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
    let mut chain: Vec<u32> = tree.ancestors(i).take_while(|&n| n != tree.root).collect();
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
    use super::{is_share, local_drive, names_of};

    #[test]
    fn this_pcs_administrative_share_is_its_drive() {
        for (path, drive) in [
            (r"\\localhost\C$\Program Files", r"C:\Program Files"),
            (r"\\?\UNC\127.0.0.1\d$", r"d:\"),
            (r"\\MyPc\c$\Windows\System32", r"c:\Windows\System32"),
        ] {
            assert_eq!(local_drive(path, "mypc").as_deref(), Some(drive), "{path}");
        }
        for path in [
            r"\\other\C$\Windows",
            r"\\localhost\share\Windows",
            r"\\localhost\CD$",
            r"C:\Windows",
            r"\\?\C:\Windows",
        ] {
            assert_eq!(local_drive(path, "mypc"), None, "{path}");
        }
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
}
