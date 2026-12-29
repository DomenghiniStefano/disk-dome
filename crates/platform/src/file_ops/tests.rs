//! The file actions' tests (`docs/screens.md` § 6.4, § 6.5, rules 3 and 4). Each works in a folder of its own under
//! the system's temporary folder, removed at the end, and checks that the folder beside its work folder did not
//! change. None touches the user's Recycle Bin, except those marked `#[ignore]`, run on demand.

use super::{NameProblem, check_name};

#[test]
fn the_name_rules_follow_windows() {
    let at_limit = "x".repeat(255);
    let over_limit = "x".repeat(256);
    let cases: [(&str, Result<(), NameProblem>); 18] = [
        ("Report 2025.pdf", Ok(())),
        (".gitignore", Ok(())),
        ("CONSOLE", Ok(())),
        ("COM10", Ok(())),
        (&at_limit, Ok(())),
        ("", Err(NameProblem::Empty)),
        (&over_limit, Err(NameProblem::TooLong)),
        ("tab\there", Err(NameProblem::Character('\t'))),
        ("CON", Err(NameProblem::Reserved)),
        ("con.txt", Err(NameProblem::Reserved)),
        ("Com1.log", Err(NameProblem::Reserved)),
        ("LPT9", Err(NameProblem::Reserved)),
        ("CON .txt", Err(NameProblem::Reserved)),
        ("nul.tar.gz", Err(NameProblem::Reserved)),
        ("photo.", Err(NameProblem::TrailingDotOrSpace)),
        ("photo ", Err(NameProblem::TrailingDotOrSpace)),
        (".", Err(NameProblem::TrailingDotOrSpace)),
        ("..", Err(NameProblem::TrailingDotOrSpace)),
    ];
    for (name, expected) in cases {
        assert_eq!(check_name(name), expected, "{name:?}");
    }
}

#[test]
fn every_character_windows_refuses_is_named() {
    for c in ['\\', '/', ':', '*', '?', '"', '<', '>', '|'] {
        assert_eq!(
            check_name(&format!("a{c}b")),
            Err(NameProblem::Character(c)),
            "{c:?}"
        );
    }
}

#[cfg(windows)]
mod windows {
    use std::ffi::OsStr;
    use std::fs::{self, OpenOptions};
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::atomic::Ordering;

    use super::super::recycle::{newest_record, parse_record, restore_from, shell_path};
    use super::super::transfer::{Naming, Route, Way, copy_tree, free_name, known, transfer};
    use super::super::win::{FileId, item_id, item_parent};
    use super::super::{
        Conflict, CopyFailed, FileError, FileProgress, MAX_NAME_UNITS, NameProblem, Recycled,
        bytes_of, check_merge, check_replace, copy_item, copy_to, delete_permanently, existing_at,
        fits_recycle_bin, move_item, numbered_place, real_path, recycle, rename, restore_recycled,
        same_volume,
    };

    /// `FILE_SHARE_READ`: a handle that lets others read, not delete.
    const SHARE_READ_ONLY: u32 = 1;
    /// `CREATE_NO_WINDOW`: `mklink` runs without a console window of its own.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    /// `ERROR_NOT_SUPPORTED`: a link met by a copy to another volume.
    const NOT_SUPPORTED: i32 = 50;
    const INVALID_PARAMETER: i32 = 87;
    const T1: u64 = 133_000_000_000_000_000;
    const T2: u64 = T1 + 10_000_000;
    /// A deletion time in the 2390s: no record Windows wrote for a delete.
    const FUTURE: u64 = 250_000_000_000_000_000;

    /// A test's own folder under the system's temporary folder: `work` for the test, `outside` beside it with a file
    /// that must not change, removed on drop.
    struct Sandbox {
        root: PathBuf,
        outside: Vec<(PathBuf, u64)>,
    }

    impl Sandbox {
        fn new(test: &str) -> Self {
            let root = std::env::temp_dir()
                .join(format!("diskdome-file-ops-{test}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(root.join("work")).expect("make the work folder");
            fs::create_dir_all(root.join("outside").join("target")).expect("make the outside");
            fs::write(
                root.join("outside").join("target").join("keep.txt"),
                b"keep",
            )
            .expect("write the file that must stay");
            // The long names of the folders (no `STEFA~1`), in the plain form, as the shell records them.
            let canonical = fs::canonicalize(&root).expect("the sandbox's real path");
            let text = canonical.to_string_lossy();
            let root = PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text));
            let outside = inventory(&root.join("outside"));
            Self { root, outside }
        }

        fn work(&self) -> PathBuf {
            self.root.join("work")
        }

        fn target(&self) -> PathBuf {
            self.root.join("outside").join("target")
        }

        /// Writes `bytes` to `relative` under `work`, its folders made.
        fn file(&self, relative: &str, bytes: &[u8]) -> PathBuf {
            let path = self.work().join(relative);
            fs::create_dir_all(path.parent().expect("a folder")).expect("make the folders");
            fs::write(&path, bytes).expect("write the file");
            path
        }

        fn folder(&self, relative: &str) -> PathBuf {
            let path = self.work().join(relative);
            fs::create_dir_all(&path).expect("make the folder");
            path
        }

        /// A junction at `relative` under `work` to the outside folder.
        fn junction(&self, relative: &str) -> PathBuf {
            self.junction_to(relative, &self.target())
        }

        /// A junction at `relative` under `work` to `target`.
        fn junction_to(&self, relative: &str, target: &Path) -> PathBuf {
            let link = self.work().join(relative);
            let made = Command::new("cmd")
                .arg("/C")
                .arg("mklink")
                .arg("/J")
                .arg(&link)
                .arg(target)
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .expect("run mklink");
            assert!(made.status.success(), "make the junction: {made:?}");
            link
        }

        fn assert_outside_kept(&self) {
            assert_eq!(
                inventory(&self.root.join("outside")),
                self.outside,
                "nothing beside the work folder changed"
            );
        }
    }

    impl Drop for Sandbox {
        fn drop(&mut self) {
            // `remove_dir_all` deletes links as links (Rust 1.58.1 and later).
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    /// Every item under `dir` with its size, links not followed, sorted.
    fn inventory(dir: &Path) -> Vec<(PathBuf, u64)> {
        let mut items = Vec::new();
        let mut pending = vec![dir.to_path_buf()];
        while let Some(folder) = pending.pop() {
            for entry in fs::read_dir(&folder).expect("list the folder").flatten() {
                let meta = fs::symlink_metadata(entry.path()).expect("read the item");
                if meta.is_dir() {
                    pending.push(entry.path());
                }
                items.push((entry.path(), meta.len()));
            }
        }
        items.sort();
        items
    }

    fn read(path: &Path) -> Vec<u8> {
        fs::read(path).expect("read the file")
    }

    fn exists(path: &Path) -> bool {
        fs::symlink_metadata(path).is_ok()
    }

    /// `path` in the long form, so a name Win32 would rewrite is read and written as itself.
    fn verbatim(path: &Path) -> PathBuf {
        PathBuf::from(format!(r"\\?\{}", path.display()))
    }

    /// A Windows 10 record (`$I…`) of `original`, deleted at `deleted_at`.
    fn record_10(original: &Path, deleted_at: u64) -> Vec<u8> {
        let wide: Vec<u16> = original.as_os_str().encode_wide().chain([0]).collect();
        let mut bytes = Vec::new();
        bytes.extend(2u64.to_le_bytes());
        bytes.extend(4u64.to_le_bytes());
        bytes.extend(deleted_at.to_le_bytes());
        bytes.extend(u32::try_from(wide.len()).expect("short").to_le_bytes());
        for unit in wide {
            bytes.extend(unit.to_le_bytes());
        }
        bytes
    }

    /// A fake bin under `work`: one user's folder, returned, with `entries` (record name after `$I`, original, time,
    /// content).
    fn fake_bin(sandbox: &Sandbox, entries: &[(&str, &Path, u64, &[u8])]) -> PathBuf {
        let user = sandbox.folder(r"$Recycle.Bin\S-1-5-21-0-0-0-1001");
        for (name, original, deleted_at, content) in entries {
            fs::write(
                user.join(format!("$I{name}")),
                record_10(original, *deleted_at),
            )
            .expect("write the record");
            fs::write(user.join(format!("$R{name}")), content).expect("write the content");
        }
        user
    }

    #[test]
    fn an_action_refuses_a_relative_path_a_dotted_one_and_a_root() {
        assert!(item_parent(Path::new("report.txt")).is_err());
        assert!(item_parent(Path::new(r"C:\Users\..\Windows")).is_err());
        assert!(item_parent(Path::new(r"C:\Users\.\a")).is_err());
        assert!(item_parent(Path::new("C:/Users/./a")).is_err());
        assert!(item_parent(Path::new(r"C:\Users\a\.")).is_err());
        assert!(item_parent(Path::new(r"C:\Users\a\..")).is_err());
        assert!(item_parent(Path::new("C:/Users/../a")).is_err());
        assert!(item_parent(Path::new(r"\\?\C:\Users\.\a")).is_err());
        // A NUL ends the path for Windows: `C:\Users\a` would be what it acts on.
        assert!(item_parent(Path::new("C:\\Users\\a\0b")).is_err());
        assert!(item_parent(Path::new(r"C:\")).is_err());
        assert!(item_parent(Path::new(r"\\?\C:\")).is_err());
        assert_eq!(
            item_parent(Path::new(r"C:\Users\a.txt")),
            Ok(Path::new(r"C:\Users"))
        );
    }

    #[test]
    fn delete_removes_a_folder_with_its_content() {
        let sandbox = Sandbox::new("delete-tree");
        sandbox.file(r"tree\a.txt", b"abc");
        let held = sandbox.file(r"tree\sub\b.txt", b"12345");
        let mut permissions = fs::metadata(&held).expect("read").permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&held, permissions).expect("make it read-only");
        let progress = FileProgress::default();
        let tree = sandbox.work().join("tree");
        assert_eq!(delete_permanently(&tree, &progress), Ok(()));
        assert!(!exists(&tree));
        assert_eq!(
            progress.done.load(Ordering::Relaxed),
            8,
            "both files counted"
        );
        sandbox.assert_outside_kept();
    }

    #[test]
    fn delete_never_goes_through_a_junction_inside_the_folder() {
        let sandbox = Sandbox::new("delete-junction-inside");
        sandbox.file(r"victim\own.txt", b"own");
        sandbox.junction(r"victim\link");
        let victim = sandbox.work().join("victim");
        assert_eq!(
            delete_permanently(&victim, &FileProgress::default()),
            Ok(())
        );
        assert!(!exists(&victim));
        assert!(
            sandbox.target().join("keep.txt").is_file(),
            "the target stays"
        );
        sandbox.assert_outside_kept();
    }

    #[test]
    fn delete_of_a_junction_deletes_only_the_link() {
        let sandbox = Sandbox::new("delete-junction");
        let link = sandbox.junction("link");
        assert_eq!(delete_permanently(&link, &FileProgress::default()), Ok(()));
        assert!(!exists(&link));
        sandbox.assert_outside_kept();
    }

    #[test]
    fn delete_stops_when_asked() {
        let sandbox = Sandbox::new("delete-stop");
        let file = sandbox.file("a.txt", b"abc");
        let progress = FileProgress::default();
        progress.stop.store(true, Ordering::Relaxed);
        assert_eq!(
            delete_permanently(&file, &progress),
            Err(FileError::Stopped)
        );
        assert!(file.is_file());
    }

    #[test]
    fn delete_of_a_file_held_without_shared_delete_says_in_use() {
        let sandbox = Sandbox::new("delete-in-use");
        let file = sandbox.file("held.txt", b"abc");
        let _held = OpenOptions::new()
            .read(true)
            .share_mode(SHARE_READ_ONLY)
            .open(&file)
            .expect("hold the file");
        let result = delete_permanently(&file, &FileProgress::default());
        assert!(matches!(result, Err(FileError::InUse { .. })), "{result:?}");
        assert!(file.is_file());
    }

    #[test]
    fn rename_of_a_held_file_says_in_use() {
        let sandbox = Sandbox::new("rename-in-use");
        let file = sandbox.file("held.txt", b"abc");
        let _held = OpenOptions::new()
            .read(true)
            .share_mode(SHARE_READ_ONLY)
            .open(&file)
            .expect("hold the file");
        let result = rename(&file, "other.txt");
        assert!(matches!(result, Err(FileError::InUse { .. })), "{result:?}");
        assert!(file.is_file());
    }

    #[test]
    fn rename_renames_in_place() {
        let sandbox = Sandbox::new("rename");
        let file = sandbox.file("old.txt", b"abc");
        let renamed = rename(&file, "new.txt").expect("renamed");
        assert_eq!(renamed, sandbox.work().join("new.txt"));
        assert!(!exists(&file));
        assert_eq!(read(&renamed), b"abc");
        sandbox.assert_outside_kept();
    }

    #[test]
    fn rename_can_change_only_the_case() {
        let sandbox = Sandbox::new("rename-case");
        let file = sandbox.file("photo.jpg", b"abc");
        rename(&file, "Photo.jpg").expect("renamed");
        let names: Vec<_> = fs::read_dir(sandbox.work())
            .expect("list")
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["Photo.jpg"]);
    }

    #[test]
    fn rename_onto_a_name_taken_in_another_case_says_taken() {
        let sandbox = Sandbox::new("rename-taken");
        let file = sandbox.file("a.txt", b"first");
        let other = sandbox.file("B.txt", b"second");
        assert_eq!(rename(&file, "b.txt"), Err(FileError::NameTaken));
        assert_eq!(read(&file), b"first");
        assert_eq!(read(&other), b"second");
    }

    #[test]
    fn rename_with_an_invalid_name_touches_nothing() {
        let sandbox = Sandbox::new("rename-invalid");
        let file = sandbox.file("a.txt", b"abc");
        assert_eq!(
            rename(&file, "a:b"),
            Err(FileError::NameInvalid(NameProblem::Character(':')))
        );
        assert!(file.is_file());
    }

    #[test]
    fn a_conflict_is_found_with_case_ignored() {
        let sandbox = Sandbox::new("conflict");
        let from = sandbox.file(r"from\a.txt", b"new");
        let into = sandbox.folder("into");
        assert_eq!(existing_at(&from, &into), Ok(None));
        sandbox.file(r"into\A.TXT", b"old");
        assert!(existing_at(&from, &into).expect("read").is_some());
    }

    #[test]
    fn move_on_one_volume_moves_the_item() {
        let sandbox = Sandbox::new("move");
        let from = sandbox.file(r"from\a.txt", b"abc");
        let into = sandbox.folder("into");
        let moved = move_item(&from, &into, Conflict::KeepBoth, &FileProgress::default())
            .expect("moved")
            .path;
        assert_eq!(moved, into.join("a.txt"));
        assert!(!exists(&from));
        assert_eq!(read(&moved), b"abc");
        sandbox.assert_outside_kept();
    }

    #[test]
    fn move_with_keep_both_adds_a_number() {
        let sandbox = Sandbox::new("move-keep-both");
        let from = sandbox.file(r"from\a.txt", b"new");
        let existing = sandbox.file(r"into\a.txt", b"old");
        let into = sandbox.work().join("into");
        let moved = move_item(&from, &into, Conflict::KeepBoth, &FileProgress::default())
            .expect("moved")
            .path;
        assert_eq!(moved, into.join("a (2).txt"));
        assert_eq!(read(&moved), b"new");
        assert_eq!(read(&existing), b"old");
    }

    #[test]
    fn move_with_skip_leaves_both_in_place() {
        let sandbox = Sandbox::new("move-skip");
        let from = sandbox.file(r"from\a.txt", b"new");
        let existing = sandbox.file(r"into\a.txt", b"old");
        let into = sandbox.work().join("into");
        let result = move_item(&from, &into, Conflict::Skip, &FileProgress::default());
        assert_eq!(result.map(|moved| moved.path), Ok(from.clone()));
        assert_eq!(read(&from), b"new");
        assert_eq!(read(&existing), b"old");
    }

    #[test]
    fn move_with_merge_joins_two_folders_and_keeps_both_files() {
        let sandbox = Sandbox::new("move-merge");
        sandbox.file(r"from\photos\x.jpg", b"new");
        sandbox.file(r"from\photos\y.jpg", b"only");
        sandbox.file(r"into\photos\x.jpg", b"old");
        let from = sandbox.work().join("from").join("photos");
        let into = sandbox.work().join("into");
        let moved =
            move_item(&from, &into, Conflict::Merge, &FileProgress::default()).expect("merged");
        let merged = moved.path;
        assert_eq!(merged, into.join("photos"));
        assert_eq!(read(&merged.join("x.jpg")), b"old");
        assert_eq!(read(&merged.join("x (2).jpg")), b"new");
        assert_eq!(read(&merged.join("y.jpg")), b"only");
        assert!(!exists(&from), "the emptied folder goes");
        assert_eq!(
            moved.kept_both,
            vec![(from.join("x.jpg"), merged.join("x (2).jpg"))],
            "the one kept both is said with its new name"
        );
    }

    #[test]
    fn move_into_the_item_itself_is_refused() {
        let sandbox = Sandbox::new("move-into-itself");
        let folder = sandbox.folder("dir");
        let inner = sandbox.folder(r"dir\sub");
        let result = move_item(
            &folder,
            &inner,
            Conflict::KeepBoth,
            &FileProgress::default(),
        );
        assert_eq!(result, Err(FileError::Other(INVALID_PARAMETER)));
        assert!(inner.is_dir());
    }

    #[test]
    fn replace_by_the_folder_holding_the_item_is_refused() {
        let sandbox = Sandbox::new("replace-holder");
        let from = sandbox.file(r"a\a", b"inner");
        let result = move_item(
            &from,
            &sandbox.work(),
            Conflict::Replace,
            &FileProgress::default(),
        );
        assert_eq!(result, Err(FileError::IntoItself));
        assert_eq!(read(&from), b"inner");
    }

    #[test]
    fn a_move_to_another_volume_copies_then_deletes_each_original() {
        let sandbox = Sandbox::new("move-across");
        sandbox.file(r"from\tree\a.txt", b"abc");
        sandbox.file(r"from\tree\sub\b.txt", b"12345");
        let from = sandbox.work().join("from").join("tree");
        let into = sandbox.folder("into");
        let progress = FileProgress::default();
        let moved = transfer(
            &from,
            &into,
            Conflict::KeepBoth,
            &progress,
            Way::Move,
            Route::ThroughCopy,
        )
        .expect("moved")
        .path;
        assert_eq!(read(&moved.join("a.txt")), b"abc");
        assert_eq!(read(&moved.join("sub").join("b.txt")), b"12345");
        assert!(!exists(&from), "the originals and their folders are gone");
        assert_eq!(progress.done.load(Ordering::Relaxed), 8);
        sandbox.assert_outside_kept();
    }

    #[test]
    fn a_stopped_move_to_another_volume_leaves_the_source() {
        let sandbox = Sandbox::new("move-across-stop");
        let from = sandbox.file(r"from\a.txt", b"abc");
        let into = sandbox.folder("into");
        let progress = FileProgress::default();
        progress.stop.store(true, Ordering::Relaxed);
        let result = transfer(
            &from,
            &into,
            Conflict::KeepBoth,
            &progress,
            Way::Move,
            Route::ThroughCopy,
        );
        assert_eq!(result, Err(FileError::Stopped));
        assert_eq!(read(&from), b"abc");
        assert!(!exists(&into.join("a.txt")));
    }

    #[test]
    fn a_move_to_another_volume_leaves_a_link_where_it_is() {
        let sandbox = Sandbox::new("move-across-link");
        sandbox.folder("from");
        let link = sandbox.junction(r"from\link");
        let into = sandbox.folder("into");
        let result = transfer(
            &sandbox.work().join("from"),
            &into,
            Conflict::KeepBoth,
            &FileProgress::default(),
            Way::Move,
            Route::ThroughCopy,
        );
        assert_eq!(result, Err(FileError::Other(NOT_SUPPORTED)));
        assert!(exists(&link), "the link stays");
        sandbox.assert_outside_kept();
    }

    #[test]
    fn copy_keeps_the_original() {
        let sandbox = Sandbox::new("copy");
        let from = sandbox.file(r"from\a.txt", b"abc");
        let into = sandbox.folder("into");
        let progress = FileProgress::default();
        let copied = copy_item(&from, &into, Conflict::KeepBoth, &progress)
            .expect("copied")
            .path;
        assert_eq!(read(&copied), b"abc");
        assert_eq!(read(&from), b"abc");
        assert_eq!(progress.done.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn a_copy_into_its_own_folder_takes_explorers_name() {
        let sandbox = Sandbox::new("copy-same-folder");
        let from = sandbox.file("a.txt", b"abc");
        let progress = FileProgress::default();
        let first = copy_item(&from, &sandbox.work(), Conflict::KeepBoth, &progress)
            .expect("copied")
            .path;
        let second = copy_item(&from, &sandbox.work(), Conflict::KeepBoth, &progress)
            .expect("copied again")
            .path;
        assert_eq!(first, sandbox.work().join("a - Copy.txt"));
        assert_eq!(second, sandbox.work().join("a - Copy (2).txt"));
    }

    #[test]
    fn two_folders_of_one_drive_are_on_one_volume() {
        let sandbox = Sandbox::new("same-volume");
        let a = sandbox.folder("a");
        let b = sandbox.folder("b");
        assert!(same_volume(&a, &b));
    }

    #[test]
    fn no_bin_takes_an_item_of_any_size() {
        let sandbox = Sandbox::new("bin-size");
        let file = sandbox.file("a.txt", b"abc");
        assert!(!fits_recycle_bin(&file, u64::MAX));
    }

    #[test]
    fn the_bin_refuses_long_paths_and_wildcards_before_the_shell() {
        // Long as a whole, every name short: a single name over 255 characters is refused as a name first.
        let long = PathBuf::from(format!(
            r"C:\{}a.txt",
            format!(r"{}\", "d".repeat(50)).repeat(6)
        ));
        assert_eq!(shell_path(&long), Err(FileError::PathTooLong));
        assert!(!fits_recycle_bin(&long, 0));
        assert_eq!(
            shell_path(Path::new(r"C:\Users\*")),
            Err(FileError::NameInvalid(NameProblem::Character('*')))
        );
    }

    #[test]
    fn the_bin_refuses_a_name_windows_would_rewrite() {
        let sandbox = Sandbox::new("bin-rewritten");
        let plain = sandbox.file("a", b"plain");
        let dotted = sandbox.work().join("a.");
        // Only the long form makes `a.`: the plain one would write `a`.
        fs::write(verbatim(&dotted), b"dotted").expect("write `a.`");
        assert_eq!(
            shell_path(&dotted),
            Err(FileError::NameInvalid(NameProblem::TrailingDotOrSpace))
        );
        assert_eq!(
            shell_path(&sandbox.work().join("NUL.txt").join("b.txt")),
            Err(FileError::NameInvalid(NameProblem::Reserved))
        );
        assert_eq!(
            recycle(&dotted),
            Err(FileError::NameInvalid(NameProblem::TrailingDotOrSpace))
        );
        assert_eq!(read(&plain), b"plain", "the item the shell would reach");
        assert_eq!(read(&verbatim(&dotted)), b"dotted");
    }

    #[test]
    fn a_record_of_either_version_is_read() {
        let original = Path::new(r"C:\Users\a\report.pdf");
        assert_eq!(
            parse_record(&record_10(original, T1)),
            Some((original.to_path_buf(), T1))
        );
        let mut vista = Vec::new();
        vista.extend(1u64.to_le_bytes());
        vista.extend(4u64.to_le_bytes());
        vista.extend(T2.to_le_bytes());
        let mut path: Vec<u16> = original.as_os_str().encode_wide().collect();
        path.resize(260, 0);
        for unit in path {
            vista.extend(unit.to_le_bytes());
        }
        assert_eq!(parse_record(&vista), Some((original.to_path_buf(), T2)));
        assert_eq!(parse_record(&[9; 40]), None, "an unknown version");
    }

    #[test]
    fn the_newest_record_since_the_delete_is_found() {
        let sandbox = Sandbox::new("bin-newest");
        let original = sandbox.work().join("a.txt");
        let bin = fake_bin(
            &sandbox,
            &[
                ("OLD.txt", original.as_path(), T1, b"1".as_slice()),
                ("NEW.txt", original.as_path(), T2, b"2".as_slice()),
            ],
        );
        assert_eq!(newest_record(&bin, &original, T1), Some(T2));
        assert_eq!(newest_record(&bin, &original, T2 + 100_000_000), None);
    }

    #[test]
    fn restore_puts_back_only_the_item_and_removes_its_record() {
        let sandbox = Sandbox::new("bin-restore");
        let original = sandbox.work().join("gone").join("a.txt");
        let stranger = PathBuf::from(r"C:\elsewhere\b.txt");
        let bin = fake_bin(
            &sandbox,
            &[
                ("AB12.txt", original.as_path(), T1, b"mine".as_slice()),
                ("CD34.txt", stranger.as_path(), T1, b"theirs".as_slice()),
            ],
        );
        let item = Recycled {
            original: original.clone(),
            deleted_at: T1,
        };
        assert_eq!(restore_from(&bin, &item), Ok(()));
        assert_eq!(read(&original), b"mine", "back in its folder, made again");
        assert!(!exists(&bin.join("$IAB12.txt")));
        assert!(!exists(&bin.join("$RAB12.txt")));
        assert!(
            exists(&bin.join("$ICD34.txt")),
            "another item's record stays"
        );
        assert_eq!(read(&bin.join("$RCD34.txt")), b"theirs");
        sandbox.assert_outside_kept();
    }

    #[test]
    fn restore_onto_a_taken_place_says_changed() {
        let sandbox = Sandbox::new("bin-restore-taken");
        let original = sandbox.file("a.txt", b"new");
        let bin = fake_bin(
            &sandbox,
            &[("AB12.txt", original.as_path(), T1, b"old".as_slice())],
        );
        let item = Recycled {
            original: original.clone(),
            deleted_at: T1,
        };
        assert_eq!(restore_from(&bin, &item), Err(FileError::Changed));
        assert_eq!(read(&original), b"new");
        assert_eq!(read(&bin.join("$RAB12.txt")), b"old");
        assert!(exists(&bin.join("$IAB12.txt")));
    }
    #[test]
    fn a_record_dated_in_the_future_is_never_followed() {
        let sandbox = Sandbox::new("bin-future");
        let original = sandbox.work().join("gone").join("a.txt");
        let bin = fake_bin(
            &sandbox,
            &[(
                "AB12.txt",
                original.as_path(),
                FUTURE,
                b"planted".as_slice(),
            )],
        );
        assert_eq!(newest_record(&bin, &original, T1), None);
        let item = Recycled {
            original: original.clone(),
            deleted_at: FUTURE,
        };
        assert_eq!(restore_from(&bin, &item), Err(FileError::NotFound));
        assert!(!exists(&original));
        assert!(exists(&bin.join("$RAB12.txt")));
    }

    #[test]
    fn a_bin_folder_that_is_a_link_holds_no_record() {
        let sandbox = Sandbox::new("bin-link");
        let original = sandbox.work().join("gone").join("a.txt");
        let bin = fake_bin(
            &sandbox,
            &[("AB12.txt", original.as_path(), T1, b"planted".as_slice())],
        );
        let link = sandbox.junction_to("link", &bin);
        assert_eq!(newest_record(&link, &original, T1), None);
        let item = Recycled {
            original: original.clone(),
            deleted_at: T1,
        };
        assert_eq!(restore_from(&link, &item), Err(FileError::NotFound));
        assert!(!exists(&original));
        assert!(exists(&bin.join("$RAB12.txt")));
    }

    #[test]
    fn a_move_into_a_link_to_its_own_folder_stays_put() {
        let sandbox = Sandbox::new("move-alias");
        let from = sandbox.file(r"from\a.txt", b"mine");
        let alias = sandbox.junction_to("alias", &sandbox.work().join("from"));
        // Read by its spelling, `alias\a.txt` is an item in the way; it is `from` itself, so «Replace» must not send it
        // to the bin.
        let moved = move_item(&from, &alias, Conflict::Replace, &FileProgress::default())
            .expect("nothing to do");
        assert_eq!(moved.path, from);
        assert_eq!(moved.replaced, None);
        assert_eq!(read(&from), b"mine");
        sandbox.assert_outside_kept();
    }

    #[test]
    fn a_copy_into_a_link_to_its_own_folder_takes_explorers_name() {
        let sandbox = Sandbox::new("copy-alias");
        let from = sandbox.file(r"from\a.txt", b"mine");
        let alias = sandbox.junction_to("alias", &sandbox.work().join("from"));
        let copied = copy_item(&from, &alias, Conflict::KeepBoth, &FileProgress::default())
            .expect("copied")
            .path;
        assert_eq!(copied, alias.join("a - Copy.txt"));
        assert_eq!(read(&from), b"mine");
    }

    #[test]
    fn a_move_into_a_link_below_the_item_is_refused() {
        let sandbox = Sandbox::new("move-into-alias");
        let folder = sandbox.folder("dir");
        sandbox.folder(r"dir\sub");
        let alias = sandbox.junction_to("alias", &folder.join("sub"));
        let result = move_item(
            &folder,
            &alias,
            Conflict::KeepBoth,
            &FileProgress::default(),
        );
        assert_eq!(result, Err(FileError::Other(INVALID_PARAMETER)));
        assert!(folder.join("sub").is_dir());
    }

    #[test]
    fn a_copy_into_its_own_subfolder_copies_what_was_there() {
        let sandbox = Sandbox::new("copy-tree-inside");
        let folder = sandbox.folder("dir");
        sandbox.file(r"dir\a.txt", b"abc");
        let target = folder.join("copy");
        assert_eq!(
            copy_tree(&folder, &target, &FileProgress::default(), Way::Copy),
            Ok(())
        );
        assert_eq!(read(&target.join("a.txt")), b"abc");
        assert!(
            !exists(&target.join("copy")),
            "the copy is not copied into itself"
        );
    }

    #[test]
    fn a_free_name_over_the_name_limit_is_an_error() {
        let sandbox = Sandbox::new("free-name-long");
        let name = format!("{}.txt", "a".repeat(MAX_NAME_UNITS - ".txt".len()));
        assert_eq!(
            free_name(&sandbox.work(), OsStr::new(&name), false, Naming::Numbered),
            Err(FileError::NameInvalid(NameProblem::TooLong))
        );
        assert_eq!(
            free_name(&sandbox.work(), OsStr::new(&name), false, Naming::Copy),
            Err(FileError::NameInvalid(NameProblem::TooLong))
        );
    }

    #[test]
    #[ignore = "uses the user's real Recycle Bin: run on demand"]
    fn recycle_and_restore_go_through_the_real_bin() {
        let sandbox = Sandbox::new("bin-real");
        let file = sandbox.file("a.txt", b"abc");
        let recycled = recycle(&file).expect("recycled");
        assert!(!exists(&file));
        assert_ne!(recycled.deleted_at, 0, "the bin's record is found");
        assert_eq!(restore_recycled(&recycled), Ok(()));
        assert_eq!(read(&file), b"abc");
    }

    #[test]
    #[ignore = "uses the user's real Recycle Bin: run on demand"]
    fn recycling_a_junction_takes_only_the_link() {
        let sandbox = Sandbox::new("bin-junction");
        let link = sandbox.junction("link");
        let recycled = recycle(&link).expect("recycled");
        assert!(!exists(&link));
        sandbox.assert_outside_kept();
        assert_eq!(restore_recycled(&recycled), Ok(()));
        assert!(exists(&link), "the link is back");
        sandbox.assert_outside_kept();
    }

    #[test]
    #[ignore = "uses the user's real Recycle Bin: run on demand"]
    fn replace_sends_the_existing_item_to_the_bin() {
        let sandbox = Sandbox::new("bin-replace");
        let from = sandbox.file(r"from\a.txt", b"new");
        let existing = sandbox.file(r"into\a.txt", b"old");
        let into = sandbox.work().join("into");
        let moved =
            move_item(&from, &into, Conflict::Replace, &FileProgress::default()).expect("moved");
        assert_eq!(read(&moved.path), b"new");
        let replaced = moved.replaced.expect("the old one is in the bin");
        assert_eq!(replaced.original, existing);
        // Back out of the user's bin, then into the sandbox, which goes with it.
        let renamed = rename(&moved.path, "b.txt").expect("make room");
        assert_eq!(restore_recycled(&replaced), Ok(()));
        assert_eq!(read(&existing), b"old");
        assert!(renamed.is_file());
    }

    #[test]
    #[ignore = "uses the user's real Recycle Bin: run on demand"]
    fn a_failed_replace_puts_the_existing_item_back() {
        let sandbox = Sandbox::new("bin-replace-fails");
        let from = sandbox.file(r"from\a.txt", b"new");
        let existing = sandbox.file(r"into\a.txt", b"old");
        let into = sandbox.work().join("into");
        // Held without shared delete: the move fails once the existing item is in the bin.
        let held = OpenOptions::new()
            .read(true)
            .share_mode(SHARE_READ_ONLY)
            .open(&from)
            .expect("hold the file");
        let result = move_item(&from, &into, Conflict::Replace, &FileProgress::default());
        drop(held);
        assert!(
            matches!(result, Err(FileError::InUse { .. })),
            "the move's own error, the existing item back: {result:?}"
        );
        assert_eq!(read(&existing), b"old");
        assert_eq!(read(&from), b"new");
    }

    #[test]
    fn copy_to_copies_a_folder_and_keeps_the_original() {
        let sandbox = Sandbox::new("copy-to");
        sandbox.file(r"from\tree\a.txt", b"abc");
        sandbox.file(r"from\tree\sub\b.txt", b"12345");
        let from = sandbox.work().join("from").join("tree");
        let target = sandbox.folder("into").join("tree");
        let progress = FileProgress::default();
        assert_eq!(copy_to(&from, &target, &progress), Ok(()));
        assert_eq!(read(&target.join("sub").join("b.txt")), b"12345");
        assert_eq!(read(&from.join("a.txt")), b"abc", "the original stays");
        assert_eq!(progress.done.load(Ordering::Relaxed), 8);
        sandbox.assert_outside_kept();
    }

    #[test]
    fn copy_to_never_writes_over_an_existing_item() {
        let sandbox = Sandbox::new("copy-to-taken");
        let from = sandbox.file(r"from\a.txt", b"new");
        let existing = sandbox.file(r"into\a.txt", b"old");
        assert_eq!(
            copy_to(&from, &existing, &FileProgress::default()),
            Err(CopyFailed {
                error: FileError::NameTaken,
                made: false
            })
        );
        assert_eq!(read(&existing), b"old");
    }

    /// Rule 3: a copy that fails after it made its folder says so (only then may the caller remove the target); one
    /// that fails before says it made nothing.
    #[test]
    fn copy_to_says_whether_it_made_the_target() {
        let sandbox = Sandbox::new("copy-to-made");
        sandbox.file(r"from\tree\a.txt", b"abc");
        sandbox.junction(r"from\tree\link");
        let from = sandbox.work().join("from").join("tree");
        let target = sandbox.folder("into").join("tree");
        let failed =
            copy_to(&from, &target, &FileProgress::default()).expect_err("a link stops it");
        assert!(failed.made, "{failed:?}");
        let missing = sandbox.work().join("from").join("none");
        let failed = copy_to(
            &missing,
            &sandbox.work().join("into").join("none"),
            &FileProgress::default(),
        )
        .expect_err("nothing to copy");
        assert!(!failed.made, "{failed:?}");
        sandbox.assert_outside_kept();
    }

    /// § 6.5, rule 3: «Replace» never recycles the moved item's own folder, nor a folder above it.
    #[test]
    fn replace_is_refused_for_the_folder_holding_the_item() {
        let sandbox = Sandbox::new("check-replace");
        let from = sandbox.file(r"x\photos\photos", b"moved");
        let holder = sandbox.work().join("x").join("photos");
        assert!(check_replace(&from, &holder).is_err());
        assert!(check_replace(&from, &sandbox.work().join("x")).is_err());
        assert!(check_replace(&from, &from).is_err());
        let other = sandbox.file(r"y\photos", b"other");
        assert_eq!(check_replace(&from, &other), Ok(()));
    }

    /// Rule 3: a merge into the item itself under another spelling (a junction to it), or into a folder inside it, is
    /// refused.
    #[test]
    fn merge_is_refused_into_the_item_itself_or_inside_it() {
        let sandbox = Sandbox::new("check-merge");
        let from = sandbox.folder(r"a\photos");
        let inner = sandbox.folder(r"a\photos\photos");
        let alias = sandbox.junction_to("alias", &from);
        assert!(check_merge(&from, &inner).is_err());
        assert!(check_merge(&from, &alias).is_err());
        let other = sandbox.folder(r"b\photos");
        assert_eq!(check_merge(&from, &other), Ok(()));
    }

    /// § 6.13: an item reached through a link is named by where it really is, in the plain form (no `\\?\`).
    #[test]
    fn the_real_path_follows_a_link_to_its_place() {
        let sandbox = Sandbox::new("real-path");
        let folder = sandbox.folder(r"a\b");
        let file = sandbox.file(r"a\b\c.txt", b"c");
        let alias = sandbox.junction_to("alias", &folder);
        let real = real_path(&alias.join("c.txt")).expect("resolved");
        assert!(!real.to_string_lossy().starts_with(r"\\?\"), "{real:?}");
        assert_eq!(real_path(&file), Some(real));
    }

    /// Rule 3: an id that tells nothing (some network file systems answer it for every file) cannot tell an alias of
    /// the item from another item, so «Replace» and «Merge» refuse on it; a real id passes.
    #[test]
    fn an_id_that_tells_nothing_refuses_replace_and_merge() {
        assert_eq!(known(FileId::unknown()).err(), Some(FileError::CannotTell));
        let sandbox = Sandbox::new("known-id");
        let file = sandbox.file("a.txt", b"a");
        assert!(known(item_id(&file).expect("an id")).is_ok());
    }

    #[test]
    fn the_numbered_place_is_the_first_name_not_taken() {
        let sandbox = Sandbox::new("numbered-place");
        let from = sandbox.file(r"from\a.txt", b"new");
        sandbox.file(r"into\a.txt", b"old");
        sandbox.file(r"into\a (2).txt", b"old");
        let into = sandbox.work().join("into");
        assert_eq!(numbered_place(&from, &into), Ok(into.join("a (3).txt")));
    }

    #[test]
    fn the_bytes_of_a_folder_are_its_files_without_a_link_followed() {
        let sandbox = Sandbox::new("bytes-of");
        sandbox.file(r"tree\a.txt", b"abc");
        sandbox.file(r"tree\sub\b.txt", b"12345");
        sandbox.junction(r"tree\link");
        let tree = sandbox.work().join("tree");
        assert_eq!(bytes_of(&tree), Ok(8));
        assert_eq!(bytes_of(&tree.join("a.txt")), Ok(3));
        assert_eq!(bytes_of(&tree.join("gone")), Err(FileError::NotFound));
    }

    #[test]
    fn the_existing_item_says_what_it_is() {
        let sandbox = Sandbox::new("existing-at");
        let from = sandbox.file(r"from\A.TXT", b"new");
        let path = sandbox.file(r"into\a.txt", b"older");
        let found = existing_at(&from, &sandbox.work().join("into"))
            .expect("read")
            .expect("a conflict");
        assert!(!found.folder);
        assert_eq!(found.size, 5);
        assert!(found.modified > 0);
        assert!(
            found
                .path
                .to_string_lossy()
                .eq_ignore_ascii_case(&path.to_string_lossy()),
            "{found:?}"
        );
        assert_eq!(
            existing_at(&from, &sandbox.work().join("from").join("none")),
            Ok(None)
        );
    }
}
