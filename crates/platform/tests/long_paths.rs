//! `docs/screens.md` § 12 test 17: a file whose path is over 260 characters is renamed, moved and deleted, every
//! action through the long-path form. Works in a folder of its own under the system's temporary folder, removed at
//! the end, and checks that the file beside the long folders stays.

#![cfg(windows)]

use std::fs;

use diskdome_platform::file_ops::{Conflict, FileProgress, delete_permanently, move_item, rename};

/// The length the file's path must pass: over Windows' old 260-character limit.
const LONG: usize = 300;
/// The length of each folder's name on the way down.
const FOLDER_NAME: usize = 50;

#[test]
fn a_path_over_260_characters_is_renamed_moved_and_deleted() {
    let root = std::env::temp_dir().join(format!("diskdome-long-paths-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let top = root.join("d".repeat(FOLDER_NAME));
    let mut deep = top.clone();
    while deep.as_os_str().len() < LONG {
        deep.push("d".repeat(FOLDER_NAME));
    }
    fs::create_dir_all(&deep).expect("make the long folders");
    let beside = root.join("beside.txt");
    fs::write(&beside, b"keep").expect("write the file beside");
    let file = deep.join("report.txt");
    fs::write(&file, b"abc").expect("write the deep file");
    assert!(
        file.as_os_str().len() > LONG,
        "{} characters",
        file.as_os_str().len()
    );

    let renamed = rename(&file, "renamed.txt").expect("renamed");
    let into = deep.join("into");
    fs::create_dir(&into).expect("make the destination");
    let progress = FileProgress::default();
    let moved = move_item(&renamed, &into, Conflict::KeepBoth, &progress)
        .expect("moved")
        .path;
    assert_eq!(fs::read(&moved).expect("read the moved file"), b"abc");
    assert_eq!(delete_permanently(&top, &progress), Ok(()));
    assert!(
        fs::symlink_metadata(&top).is_err(),
        "the long folders are gone"
    );
    assert_eq!(fs::read(&beside).expect("the file beside stays"), b"keep");

    let _ = fs::remove_dir_all(&root);
}
