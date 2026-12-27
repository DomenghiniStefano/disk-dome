//! The directory walk on real folders made under the temp folder (`docs/architecture.md`, Crates).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use diskdome_core::{ScanProgress, Tree, attr};
use diskdome_scan_fs::{FolderScan, ScanError, scan};

/// A folder of its own under the temp folder, removed when the test ends.
struct TempTree(PathBuf);

impl TempTree {
    fn new(test: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("diskdome-scan-fs-{}-{test}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("make the temp folder");
        Self(path)
    }

    fn file(&self, rel: &str, len: usize) {
        let path = self.0.join(rel);
        fs::create_dir_all(path.parent().expect("a parent")).expect("make the folder");
        fs::write(path, vec![0u8; len]).expect("write the file");
    }

    fn dir(&self, rel: &str) {
        fs::create_dir_all(self.0.join(rel)).expect("make the folder");
    }
}

impl Drop for TempTree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// `a/f1` 10 B, `a/b/f2` 5000 B, `f3` 7 B and the empty folder `empty`.
fn sample(test: &str) -> TempTree {
    let t = TempTree::new(test);
    t.file("a/f1", 10);
    t.file("a/b/f2", 5000);
    t.file("f3", 7);
    t.dir("empty");
    t
}

fn walk(root: &Path) -> FolderScan {
    scan(root, &ScanProgress::default()).expect("the walk")
}

fn find(tree: &Tree, path: &str) -> Option<u32> {
    (0..tree.len() as u32).find(|&i| tree.path(i, '/') == path)
}

fn at(tree: &Tree, path: &str) -> u32 {
    find(tree, path).unwrap_or_else(|| panic!("{path} is not in the tree"))
}

#[test]
fn folder_totals_are_the_sum_below() {
    let t = sample("totals");
    let s = walk(&t.0);
    let tree = &s.tree;
    assert_eq!(tree.size[tree.root as usize], 5017);
    assert_eq!(tree.size[at(tree, "a") as usize], 5010);
    assert_eq!(tree.size[at(tree, "a/b") as usize], 5000);
    // Size on disk is estimated in 4 KiB clusters: 1 + 2 + 1.
    assert_eq!(tree.cluster_size, 4096);
    assert_eq!(tree.alloc[tree.root as usize], 4);
    assert_eq!(tree.alloc[at(tree, "a/b") as usize], 2);
    assert!(!s.stopped);
    assert_eq!(s.unreadable, 0);
}

#[test]
fn names_and_paths_are_kept() {
    let t = sample("names");
    let s = walk(&t.0);
    let tree = &s.tree;
    assert_eq!(tree.name(tree.root), t.0.to_string_lossy());
    assert_eq!(tree.name(at(tree, "a/b/f2")), "f2");
    assert_eq!(tree.name(at(tree, "f3")), "f3");
    let a = at(tree, "a");
    let mut below: Vec<&str> = tree.children(a).iter().map(|&i| tree.name(i)).collect();
    below.sort_unstable();
    assert_eq!(below, ["b", "f1"]);
    // Root, a, b, empty, f1, f2, f3: nothing else.
    assert_eq!(tree.len(), 7);
}

#[test]
fn an_empty_folder_is_a_folder_with_nothing_below() {
    let t = sample("empty");
    let s = walk(&t.0);
    let tree = &s.tree;
    let empty = at(tree, "empty");
    assert!(tree.is_dir(empty));
    assert!(tree.children(empty).is_empty());
    assert_eq!(tree.size[empty as usize], 0);
}

#[test]
fn progress_counts_what_was_read() {
    let t = sample("progress");
    let progress = ScanProgress::default();
    scan(&t.0, &progress).unwrap();
    assert_eq!(progress.files(), 3);
    assert_eq!(progress.folders(), 3);
    assert_eq!(progress.bytes(), 5017);
}

#[test]
fn a_stop_before_the_start_keeps_a_finished_tree() {
    let t = sample("stop");
    let progress = ScanProgress::default();
    progress.request_stop();
    let s = scan(&t.0, &progress).unwrap();
    assert!(s.stopped);
    let tree = &s.tree;
    assert_eq!(tree.len(), 1, "only the root was read");
    assert!(tree.is_dir(tree.root));
    assert!(tree.children(tree.root).is_empty());
    assert_eq!(tree.child_start.len(), 2, "finished");
    assert_eq!(tree.size[tree.root as usize], 0);
}

#[test]
fn a_missing_root_is_not_found() {
    let t = TempTree::new("missing");
    let r = scan(&t.0.join("nowhere"), &ScanProgress::default());
    assert_eq!(r.err(), Some(ScanError::RootNotFound));
}

#[test]
fn a_file_root_is_not_a_folder() {
    let t = TempTree::new("file-root");
    t.file("f", 1);
    let r = scan(&t.0.join("f"), &ScanProgress::default());
    assert_eq!(r.err(), Some(ScanError::RootNotFolder));
}

/// On NTFS (the temp folder's drive on Windows) every name of a file shows its size; its clusters count once.
#[cfg(windows)]
#[test]
fn two_names_of_one_file_take_its_space_once() {
    use diskdome_core::flag::EXTRA_LINK;

    let t = TempTree::new("hard-link");
    t.file("a/f", 5000);
    t.dir("b");
    fs::hard_link(t.0.join("a/f"), t.0.join("b/g")).expect("make a hard link");
    let s = walk(&t.0);
    let tree = &s.tree;
    let (f, g) = (at(tree, "a/f") as usize, at(tree, "b/g") as usize);
    assert_eq!(tree.size[f], 5000);
    assert_eq!(tree.size[g], 5000, "every name shows the file's size");
    // 5000 B takes 2 clusters of 4 KiB, on one of the two names.
    assert_eq!(tree.alloc[f] + tree.alloc[g], 2);
    assert_eq!(tree.alloc[tree.root as usize], 2);
    let extra = |i: usize| tree.flags[i] & EXTRA_LINK != 0;
    assert_ne!(extra(f), extra(g), "exactly one name is the extra link");
}

/// An offline file (its content elsewhere, as a cloud provider marks it) keeps its size and takes no space here.
#[cfg(windows)]
#[test]
fn an_offline_file_takes_no_space_on_disk() {
    use diskdome_core::attr::OFFLINE;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_ARCHIVE, FILE_ATTRIBUTE_OFFLINE, SetFileAttributesW,
    };

    let t = TempTree::new("offline");
    t.file("cloud", 5000);
    let wide: Vec<u16> =
        t.0.join("cloud")
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
    // SAFETY: `wide` is a NUL-terminated path that outlives the call.
    let ok = unsafe {
        SetFileAttributesW(
            wide.as_ptr(),
            FILE_ATTRIBUTE_ARCHIVE | FILE_ATTRIBUTE_OFFLINE,
        )
    };
    assert_ne!(ok, 0, "mark the file offline");
    let s = walk(&t.0);
    let tree = &s.tree;
    let cloud = at(tree, "cloud") as usize;
    assert_eq!(tree.size[cloud], 5000, "the declared size stays");
    assert_eq!(tree.alloc[cloud], 0);
    assert_eq!(tree.alloc[tree.root as usize], 0);
    assert_ne!(tree.attrs[cloud] & OFFLINE, 0, "the attribute is kept");
}

#[cfg(unix)]
fn link_dir(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(windows)]
fn link_dir(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_dir(target, link)
}

#[test]
fn a_symlink_is_listed_not_followed() {
    let t = TempTree::new("symlink");
    t.file("target/data", 100);
    if link_dir(&t.0.join("target"), &t.0.join("link")).is_err() {
        // Windows without developer mode cannot create a symlink: nothing to check.
        return;
    }
    let s = walk(&t.0);
    let tree = &s.tree;
    assert_eq!(tree.size[tree.root as usize], 100, "counted once");
    let link = at(tree, "link");
    assert!(!tree.is_dir(link));
    assert_eq!(tree.size[link as usize], 0);
    assert_ne!(tree.attrs[link as usize] & attr::REPARSE_POINT, 0);
    assert_eq!(find(tree, "link/data"), None);
}

/// What `std` says of `path`'s creation, in the model's Unix seconds; 0 where the file system does not keep it.
fn created(path: &Path) -> u32 {
    fs::metadata(path).and_then(|m| m.created()).map_or(0, |t| {
        let secs = t.duration_since(UNIX_EPOCH).expect("after 1970").as_secs();
        u32::try_from(secs).expect("before 2106")
    })
}

#[test]
fn the_creation_time_is_read_apart_from_the_modification_time() {
    let t = sample("created");
    // An old modification time, so a creation time read from it instead would show.
    let modified = UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    fs::File::options()
        .write(true)
        .open(t.0.join("f3"))
        .and_then(|f| f.set_modified(modified))
        .expect("set the modification time");
    let s = walk(&t.0);
    let tree = &s.tree;
    let f3 = at(tree, "f3") as usize;
    assert_eq!(tree.mtime[f3], 1_000_000_000);
    assert_eq!(tree.ctime[f3], created(&t.0.join("f3")));
    assert_eq!(tree.ctime[tree.root as usize], created(&t.0));
}
