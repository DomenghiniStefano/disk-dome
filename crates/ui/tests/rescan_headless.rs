//! Rescanning (`crates/ui/src/scan.rs`, `docs/screens.md` § 6.17 «Rescan this folder», § 6.13, § 6.2) in the main
//! window over a fake C: (`support/scan.rs`): F5 walks the selected folder again, or a selected file's folder, and swaps
//! what it read into the scan, the folders above changing with it, the notice saying the change in size; F5 on the
//! drive's root and Ctrl+F5 scan the drive again; a link is walked as its folder; while a folder is read again, the
//! drive is not read twice, its file actions and Undo wait, and its row stays usable; a walk that fails, is stopped,
//! loses its tab or waits for a reader leaves the folder as it was; the drive's unreadable folders and its Undo steps
//! follow the swap. Every walk is the fake one, every file action the fake one (`support/file_ops.rs`): nothing is read
//! from the disk or touched.

#![cfg(feature = "kit")]

mod support;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use diskdome_core::{Tree, attr, flag};
use diskdome_ui::commands::{self, Command, CommandState};
use diskdome_ui::explore_tree::read;
use diskdome_ui::generated::{
    CommandReason, DriveScanState, DrivesApi, ExploreApi, ExploreView, InkTone, MainWindow, NavApi,
    NoticeWhat, OperationsApi, RenameApi, ScanApi, Section, Size, TableRow, TableRowState,
};
use diskdome_ui::{drives, explore, notices, scan};
use dome_ui_headless::Headless;
use dome_ui_headless::access::only;
use dome_ui_headless::waits::PAST_BASE;
use i_slint_backend_testing::AccessibleRole;
use slint::platform::Key;
use slint::{ComponentHandle, Model};
use support::file_ops::{FakeOps, done};
use support::scan::{
    GIB, USERS_ROW, Walks, open_main, open_main_with, scan_to_the_end, select, tab, wait_until,
};
use support::table::{HEADER, ROW};
use support::tree::{add, empty};

/// The entries of the fake walk's tree (`support::scan::found`), in the order they were pushed.
const ROOT: u32 = 0;
const USERS: u32 = 1;
const PHOTO: u32 = 2;
/// The link `found_with_link` puts inside «Users».
const LINK: u32 = 4;
/// «Users»' depth in the tree: inside the root.
const USERS_DEPTH: i32 = 1;

/// The folders the drive's walk says it could not list, «Users» among them, and those the walk of «Users» again says it
/// could not list (`the_drives_unreadable_count_trades_the_folders_old_for_its_new`).
const DRIVE_UNREADABLE: u64 = 3;
const USERS_UNREADABLE: u64 = 1;

/// The place of a folder's own tab in the bar, after Start, C: and D:.
const OPENED_PLACE: i32 = 3;
/// A folder opened in its own tab; the fake walk reads nothing of it.
const FOLDER: &str = "C:\\Projects";

/// The fake walk's tree with a link (a junction or a mount point, a folder holding another place) inside «Users».
fn found_with_link(root: &str) -> Tree {
    let mut tree = empty();
    let top = add(&mut tree, root, 0, 0, true);
    let users = add(&mut tree, "Users", top, 0, true);
    add(&mut tree, "photo.jpg", users, 2 * GIB, false);
    add(&mut tree, "pagefile.sys", top, GIB, false);
    let link = add(&mut tree, "Elsewhere", users, 0, true);
    tree.attrs[link as usize] = attr::REPARSE_POINT;
    tree.finish(top);
    tree
}

/// The fake walk's tree with «Users» marked as a folder the walk could not list.
fn found_with_users_unreadable(root: &str) -> Tree {
    let mut tree = support::scan::found(root);
    tree.flags[USERS as usize] |= flag::UNREADABLE;
    tree
}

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

/// [`scanned`] shown in Explore, over the fake file actions.
fn scanned_with_ops() -> (Headless, MainWindow, Arc<Walks>, Arc<FakeOps>, String) {
    let (mut headless, window, walks, drive) = scanned();
    window.global::<NavApi>().invoke_go(Section::Explore);
    headless.wait(PAST_BASE);
    let ops = FakeOps::install();
    (headless, window, walks, ops, drive)
}

/// F5 on «Users» with the walks held, and the polls until its walk has started.
fn rescan_held(headless: &mut Headless, window: &MainWindow, walks: &Walks, drive: &str) {
    walks.hold();
    select(headless, window, drive, &[USERS]);
    commands::run(window, Command::Rescan);
    wait_until(headless, || walks.reached());
}

/// The polls until no folder of `drive` is read again any more.
fn rescan_ended(headless: &mut Headless, drive: &str) {
    wait_until(headless, || !scan::rescanning(drive));
}

/// The drive's «folders not read» count as its bar says it.
fn unreadable(window: &MainWindow) -> i32 {
    let api = window.global::<ScanApi>();
    api.invoke_view(tab(window, 0), api.get_tick()).unreadable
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
    // § 6.17: its row says how far, its numbers faint until the new ones; it stays a usable row, not a pending one.
    wait_until(&mut headless, || !row(&window, USERS_ROW).after.is_empty());
    let reading = row(&window, USERS_ROW);
    assert_eq!(reading.state, TableRowState::Normal);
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

/// Rule 3: F5 on a link walks the folder it sits in; the other place it holds is never grafted into the scan.
#[test]
fn f5_on_a_link_walks_its_folder() {
    let (mut headless, window, walks) = open_main_with(found_with_link);
    scan_to_the_end(&mut headless, &window, 0);
    let drive = tab(&window, 0).name.to_string();
    rescan(&mut headless, &window, &drive, &[LINK]);
    let walked = walks.walked();
    assert_eq!(walked[1], PathBuf::from(&walked[0]).join("Users"));
}

/// § 6.17, § 6.14: a folder that cannot be read again stays as it was, and the notice says so and what to do.
#[test]
fn a_failed_walk_leaves_the_folder_as_it_was() {
    let (mut headless, window, walks, drive) = scanned();
    walks.fail(true);
    select(&mut headless, &window, &drive, &[USERS]);
    commands::run(&window, Command::Rescan);
    wait_until(&mut headless, || {
        notices::shown(&window).what == NoticeWhat::RescanFailed
    });
    assert!(!scan::rescanning(&drive));
    assert_eq!(size_of(&drive, USERS), 2 * GIB, "the old content stays");
    assert!(row(&window, USERS_ROW).after.is_empty(), "no reading left");
}

/// § 6.13 «Stop»: a folder's walk stopped from its status-bar row leaves the folder as it was, without a notice.
#[test]
fn a_stopped_rescan_leaves_the_folder_as_it_was() {
    let (mut headless, window, walks, drive) = scanned();
    rescan_held(&mut headless, &window, &walks, &drive);
    let operations = window.global::<OperationsApi>();
    let id = operations
        .get_operations()
        .row_data(0)
        .expect("the folder's row")
        .id;
    operations.invoke_stop_requested(id);
    walks.open();
    rescan_ended(&mut headless, &drive);
    assert_eq!(size_of(&drive, USERS), 2 * GIB, "the old content stays");
    assert_ne!(notices::shown(&window).what, NoticeWhat::Rescanned);
}

/// § 6.13 «Close tab»: a tab closed while one of its folders is read again drops the walk; the tree it had is not
/// edited.
#[test]
fn a_tab_closed_mid_rescan_swaps_nothing() {
    let (mut headless, window, walks) = open_main();
    drives::open_folder(&window, Path::new(FOLDER));
    let at = OPENED_PLACE as usize - 1;
    wait_until(&mut headless, || {
        tab(&window, at).state == DriveScanState::Scanned
    });
    let drive = tab(&window, at).name.to_string();
    let tree = explore::with_scan(&drive, |tree, _| tree.clone()).expect("the folder's scan");
    rescan_held(&mut headless, &window, &walks, &drive);
    window
        .global::<DrivesApi>()
        .invoke_close_requested(OPENED_PLACE);
    walks.open();
    wait_until(&mut headless, || walks.finished().len() == 2);
    headless.wait(PAST_BASE);
    assert!(!scan::rescanning(&drive));
    assert_eq!(read(&tree).size[USERS as usize], 2 * GIB, "not edited");
    assert_ne!(notices::shown(&window).what, NoticeWhat::Rescanned);
}

/// `docs/architecture.md` › Keeping the model current: while a reader holds the scan, the folder's tree waits for the next polls
/// instead of the interface waiting for the lock; once the reader lets go, it is swapped in.
#[test]
fn the_swap_waits_while_a_reader_holds_the_scan() {
    let (mut headless, window, walks, drive) = scanned();
    let tree = explore::with_scan(&drive, |tree, _| tree.clone()).expect("the scan shown");
    rescan_held(&mut headless, &window, &walks, &drive);
    let reader = read(&tree);
    walks.open();
    wait_until(&mut headless, || walks.finished().len() == 2);
    headless.wait(PAST_BASE);
    assert!(scan::rescanning(&drive), "still waiting for the reader");
    assert_eq!(
        reader.size[USERS as usize],
        2 * GIB,
        "not swapped under a reader"
    );
    drop(reader);
    wait_until(&mut headless, || {
        notices::shown(&window).what == NoticeWhat::Rescanned
    });
    assert_eq!(size_of(&drive, USERS), 3 * GIB);
}

/// The drive's «folders not read» bar: the folder read again takes its old unreadable folders out of the count and
/// puts its new ones in, the drive's others kept.
#[test]
fn the_drives_unreadable_count_trades_the_folders_old_for_its_new() {
    let (mut headless, window, walks) = open_main_with(found_with_users_unreadable);
    walks.set_unreadable(DRIVE_UNREADABLE);
    scan_to_the_end(&mut headless, &window, 0);
    let drive = tab(&window, 0).name.to_string();
    assert_eq!(unreadable(&window), DRIVE_UNREADABLE as i32);
    walks.set_unreadable(USERS_UNREADABLE);
    rescan(&mut headless, &window, &drive, &[USERS]);
    // «Users» counted one of the drive's three: two stay, and the new walk's one comes in.
    assert_eq!(
        unreadable(&window),
        (DRIVE_UNREADABLE - 1 + USERS_UNREADABLE) as i32
    );
}

/// § 6.5, § 6.17: Undo waits while a folder of its drive is read again, saying why, and puts nothing back meanwhile.
#[test]
fn undo_waits_while_a_folder_is_read_again() {
    let (mut headless, window, walks, ops, drive) = scanned_with_ops();
    rename_photo(&mut headless, &window, &drive);
    assert!(commands::state(&window, Command::Undo).enabled);
    rescan_held(&mut headless, &window, &walks, &drive);
    assert_eq!(
        commands::state(&window, Command::Undo),
        CommandState {
            enabled: false,
            reason: CommandReason::ScanRunning
        }
    );
    let renamed = ops.renamed().len();
    commands::run(&window, Command::Undo);
    done(&mut headless);
    assert_eq!(ops.renamed().len(), renamed, "nothing renamed back");
    walks.open();
    rescan_ended(&mut headless, &drive);
}

/// § 6.17, rule 3: an Undo step whose item was inside the folder read again goes with the old content, and the notice
/// says it can no longer be undone.
#[test]
fn undo_steps_inside_the_folder_go_with_its_old_content() {
    let (mut headless, window, _walks, ops, drive) = scanned_with_ops();
    rename_photo(&mut headless, &window, &drive);
    rescan(&mut headless, &window, &drive, &[USERS]);
    assert_eq!(notices::shown(&window).count, 1, "one step dropped");
    assert_eq!(
        commands::state(&window, Command::Undo).reason,
        CommandReason::NothingToUndo
    );
    let renamed = ops.renamed().len();
    commands::run(&window, Command::Undo);
    done(&mut headless);
    assert_eq!(ops.renamed().len(), renamed, "nothing renamed back");
}

/// «photo.jpg», inside «Users», renamed from the map (its popup field), and the job waited for: an Undo step inside
/// «Users».
fn rename_photo(headless: &mut Headless, window: &MainWindow, drive: &str) {
    window.global::<ExploreApi>().set_view(ExploreView::Map);
    headless.settle();
    select(headless, window, drive, &[PHOTO]);
    commands::run(window, Command::Rename);
    headless.settle();
    window
        .global::<RenameApi>()
        .invoke_popup_committed("picture.jpg".into());
    done(headless);
}

/// [`scanned_with_ops`] with «Users» selected and the walks held, then the F5 key pressed as the owner presses it, and
/// the polls until the folder's walk has started.
fn f5_held(headless: &mut Headless, window: &MainWindow, walks: &Walks, drive: &str) {
    walks.hold();
    select(headless, window, drive, &[USERS]);
    headless.key(Key::F5);
    wait_until(headless, || walks.reached());
    headless.settle();
}

/// #294 (UAT step 2): the F5 key on a folder of Explore veils its box in the map while it is read, and the veil goes
/// once the folder is swapped in.
#[test]
fn the_f5_key_veils_the_folders_box_in_the_map_while_it_is_read() {
    let (mut headless, window, walks, _ops, drive) = scanned_with_ops();
    f5_held(&mut headless, &window, &walks, &drive);
    let api = window.global::<ExploreApi>();
    let veiled = api.get_map_reading_rect();
    assert!(
        veiled.width > 0 && veiled.height > 0,
        "Users' box veiled: {veiled:?}"
    );
    walks.open();
    rescan_ended(&mut headless, &drive);
    headless.settle();
    let after = api.get_map_reading_rect();
    assert!(
        after.width <= 0 || after.height <= 0,
        "no veil once it is read: {after:?}"
    );
}

/// The gap between the Name cell's icon slot and what is beside it (`Spacing.space-4`).
const ICON_GAP: f32 = 4.0;

/// The pixels of the icon slot of the tree's row `row`, at `depth`: after the cell's padding, the indent and the
/// chevron's place (`table-name.slint`), where a folder's icon or a progress ring is drawn.
fn icon_slot(headless: &Headless, window: &MainWindow, row: i32, depth: i32) -> Vec<[u8; 4]> {
    let tree = only(window, "Tree", AccessibleRole::Table);
    let at = tree.absolute_position();
    let size = window.global::<Size>();
    let left = at.x + size.get_cell_pad_x() + size.get_indent() * depth as f32 + size.get_icon();
    let top = at.y + HEADER + ROW * row as f32;
    headless.pixels_in(
        left as usize..(left + size.get_icon() + 2.0 * ICON_GAP) as usize,
        top as usize..(top + ROW) as usize,
    )
}

/// #294 (UAT step 2), § 6.17 «Its row shows the 16 px progress ring instead of the icon»: while «Users» is read again
/// its row draws the ring where the folder's icon was.
#[test]
#[ignore = "bug: a folder read again shows no progress ring in its row (the Table draws the ring only for a pending row)"]
fn a_folder_read_again_shows_the_ring_in_its_row() {
    let (mut headless, window, walks, _ops, drive) = scanned_with_ops();
    select(&mut headless, &window, &drive, &[USERS]);
    headless.settle();
    let at_rest = icon_slot(&headless, &window, USERS_ROW, USERS_DEPTH);
    f5_held(&mut headless, &window, &walks, &drive);
    let reading = icon_slot(&headless, &window, USERS_ROW, USERS_DEPTH);
    walks.open();
    rescan_ended(&mut headless, &drive);
    assert_ne!(reading, at_rest, "the ring in place of the folder's icon");
}
