//! Rescanning (`crates/ui/src/scan.rs`, `docs/screens.md` § 6.17 «Rescan this folder», § 6.13, § 6.2) in the main
//! window over a fake C: (`support/scan.rs`): F5 walks the selected folder again, or a selected file's folder, and swaps
//! what it read into the scan, the folders above changing with it, the notice saying the change in size; F5 on the
//! drive's root and Ctrl+F5 scan the drive again; while a folder is read again, the drive is not read twice and its
//! file actions wait. Every walk is the fake one: nothing is read from the disk.

#![cfg(feature = "kit")]

mod support;

use std::path::PathBuf;

use diskdome_ui::commands::{self, Command, CommandState};
use diskdome_ui::explore_tree::read;
use diskdome_ui::generated::{
    CommandReason, DriveScanState, ExploreApi, InkTone, MainWindow, NoticeWhat, TableRow,
    TableRowState,
};
use diskdome_ui::{explore, notices, scan};
use dome_ui_headless::Headless;
use slint::{ComponentHandle, Model};
use support::scan::{GIB, USERS_ROW, open_main, scan_to_the_end, select, tab, wait_until};

/// The entries of the fake walk's tree (`support::scan::found`), in the order they were pushed.
const ROOT: u32 = 0;
const USERS: u32 = 1;
const PHOTO: u32 = 2;

/// The main window with C: scanned to its end and shown, its walks' gate, and C:'s name.
fn scanned() -> (
    Headless,
    MainWindow,
    std::sync::Arc<support::scan::Walks>,
    String,
) {
    let (mut headless, window, walks) = open_main();
    scan_to_the_end(&mut headless, &window, 0);
    let drive = tab(&window, 0).name.to_string();
    (headless, window, walks, drive)
}

/// The size of `entry` in `drive`'s scan as Explore keeps it.
fn size_of(drive: &str, entry: u32) -> u64 {
    explore::with_scan(drive, |tree, _| read(tree).size[entry as usize]).expect("the scan shown")
}

/// The tree's row at `row` as the table draws it.
fn row(window: &MainWindow, row: i32) -> TableRow {
    window
        .global::<ExploreApi>()
        .get_rows()
        .row_data(row as usize)
        .expect("the row")
}

/// F5 on `entries` selected, and the polls until the notice says the folder was read again.
fn rescan(headless: &mut Headless, window: &MainWindow, drive: &str, entries: &[u32]) {
    select(headless, window, drive, entries);
    commands::run(window, Command::Rescan);
    wait_until(headless, || {
        notices::shown(window).what == NoticeWhat::Rescanned
    });
}

/// § 6.17: «Users» (2 GiB) is walked again and now holds what the fake walk finds, 3 GiB: its total and the drive's
/// change at once, and the notice says «+1 GB since last time» of it.
#[test]
fn f5_walks_the_folder_again_and_says_its_change_in_size() {
    let (mut headless, window, walks, drive) = scanned();
    let root_before = size_of(&drive, ROOT);
    rescan(&mut headless, &window, &drive, &[USERS]);
    let walked = walks.walked();
    assert_eq!(walked.len(), 2, "the drive, then the folder: {walked:?}");
    assert_eq!(walked[1], PathBuf::from(&walked[0]).join("Users"));
    assert_eq!(size_of(&drive, USERS), 3 * GIB, "what the new walk found");
    assert_eq!(
        size_of(&drive, ROOT),
        root_before + GIB,
        "the root rises with it"
    );
    let notice = notices::shown(&window);
    assert_eq!(notice.name, "Users");
    assert_eq!(notice.size_text, scan::size_change_text(2 * GIB, 3 * GIB));
    assert!(!notice.time.is_empty(), "the notice says when");
}

/// § 6.17 «on a file, its folder».
#[test]
fn f5_on_a_file_walks_its_folder() {
    let (mut headless, window, walks, drive) = scanned();
    rescan(&mut headless, &window, &drive, &[PHOTO]);
    let walked = walks.walked();
    assert_eq!(walked[1], PathBuf::from(&walked[0]).join("Users"));
}

/// F5 on the drive's root and Ctrl+F5 (§ 6.2) read the whole drive again, as «Scan again».
#[test]
fn f5_on_the_root_and_ctrl_f5_scan_the_drive_again() {
    let (mut headless, window, walks, drive) = scanned();
    select(&mut headless, &window, &drive, &[ROOT]);
    commands::run(&window, Command::Rescan);
    wait_until(&mut headless, || {
        walks.walked().len() == 2 && tab(&window, 0).state == DriveScanState::Scanned
    });
    commands::run(&window, Command::RescanDrive);
    wait_until(&mut headless, || walks.walked().len() == 3);
    let walked = walks.walked();
    assert!(
        walked.iter().all(|root| *root == walked[0]),
        "every walk is the drive's: {walked:?}"
    );
}

/// § 6.13: while a folder is read again, the drive is not read twice and its delete, rename and move wait, each saying
/// why; once it ends they come back.
#[test]
fn while_a_folder_is_read_again_the_drive_waits() {
    let (mut headless, window, walks, drive) = scanned();
    walks.hold();
    select(&mut headless, &window, &drive, &[USERS]);
    commands::run(&window, Command::Rescan);
    wait_until(&mut headless, || walks.reached());
    assert!(scan::rescanning(&drive));
    // § 6.17: its row shows the ring and says how far, its numbers faint until the new ones.
    wait_until(&mut headless, || !row(&window, USERS_ROW).after.is_empty());
    let reading = row(&window, USERS_ROW);
    assert_eq!(reading.state, TableRowState::Pending);
    assert!(
        reading.after.starts_with("rescanning "),
        "{:?}",
        reading.after
    );
    let size = reading.cells.row_data(1).expect("the Size column");
    assert_eq!(size.tone, InkTone::Faint, "the old size, kept but faint");
    for command in [
        Command::Rescan,
        Command::RescanDrive,
        Command::ScanAgain,
        Command::Recycle,
        Command::DeletePermanently,
        Command::Rename,
        Command::MoveTo,
    ] {
        assert_eq!(
            commands::state(&window, command),
            CommandState {
                enabled: false,
                reason: CommandReason::ScanRunning
            },
            "{command:?}"
        );
    }
    walks.open();
    wait_until(&mut headless, || {
        notices::shown(&window).what == NoticeWhat::Rescanned
    });
    assert!(!scan::rescanning(&drive));
    assert!(commands::state(&window, Command::Rescan).enabled);
    let done = row(&window, USERS_ROW);
    assert_eq!(done.state, TableRowState::Normal);
    assert!(done.after.is_empty());
}
