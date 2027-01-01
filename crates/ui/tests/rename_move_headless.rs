//! Rename and Move to… (`crates/ui/src/rename_move.rs`, `crates/ui/src/file_actions.rs`, `docs/screens.md` § 6.5,
//! § 6.13, § 6.14; rule 3) in the main window over a fake C: (`support/scan.rs`), every action reaching a fake of the
//! file actions (`support/file_ops.rs`): F2 opens the field on the selected row, or the map's popup; a name Windows
//! refuses or the folder holds is said and renames nothing; Enter renames and the tree follows; a failure keeps the old
//! name and says why under its row; a name typed acts on the item F2 kept, never on another row; a system item asks
//! twice; Undo puts the old name back. Move to… waits for a whole path to a folder with room; another drive is copied,
//! then the original deleted; the same drive moves the entry in the tree; Undo brings it back; system items ask twice;
//! the conflicts are asked one at a time, each side with its own kind («Keep both» for all, «Replace» to the Recycle
//! Bin, a system file there asked about twice, «Skip», «Cancel all»); a move with nothing to take back offers no Undo;
//! a partly done move says so, keeps its details and tries again; a destination that cannot be read moves nothing and
//! says why.
//!
//! The field's own behaviour (the name selected without its extension, Esc, a click elsewhere and a scroll cancelling)
//! is the Table's, tested with it (`crates/dome-ui-harness/tests/table_headless.rs`).

#![cfg(feature = "kit")]

mod support;

use std::path::{MAIN_SEPARATOR, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, RwLock};

use diskdome_platform::file_ops::FileError;
use diskdome_ui::commands::{self, Command};
use diskdome_ui::explore_tree::read;
use diskdome_ui::generated::{
    ActionKind, ActionProblem, CheckboxState, ConflictApi, ConflictChoice, DeleteApi, ExploreApi,
    ExploreView, MainWindow, MoveApi, MoveBlock, MoveWay, NoticeApi, NoticeWhat, RenameApi,
    RenameProblem, SystemApi, SystemAsk,
};
use diskdome_ui::table_cells::size_text;
use diskdome_ui::{explore, settings};
use dome_ui_headless::Headless;
use slint::{ComponentHandle, Model};
use support::file_ops::{FakeOps, at_root, done, scanned, size_of};
use support::scan::{GIB, PAGEFILE_ROW, USERS_ROW, select, wait_until};
use support::tree::{add, empty};

/// The entries of the fake walk's tree (`support::scan::found`), in the order they were pushed.
const ROOT: u32 = 0;
const USERS: u32 = 1;
const PAGEFILE: u32 = 3;

/// The archive of the trees `show_archive` builds: C:\Archive, and two files beside it.
const ARCHIVE: u32 = 1;
const FIRST: u32 = 2;
const SECOND: u32 = 3;

/// The name of entry `entry` in the scan Explore shows of `drive`.
fn name_of(drive: &str, entry: u32) -> String {
    explore::with_scan(drive, |tree, _| read(tree).name(entry).to_owned()).expect("a scan shown")
}

/// The folder entry `entry` is in, in the scan Explore shows of `drive`.
fn parent_of(drive: &str, entry: u32) -> u32 {
    explore::with_scan(drive, |tree, _| read(tree).parent[entry as usize]).expect("a scan shown")
}

/// D:\Archive, the other drive's destination, as the fake file actions hear it.
fn archive_on_d() -> PathBuf {
    PathBuf::from(format!("D:{MAIN_SEPARATOR}Archive"))
}

/// Shows on `drive` C:\ holding the folder «Archive» and two 1 GB files, `file0.txt` and `file1.txt`.
fn show_archive(headless: &mut Headless, window: &MainWindow, drive: &str) {
    let mut tree = empty();
    let root = add(&mut tree, "C:\\", 0, 0, true);
    add(&mut tree, "Archive", root, 0, true);
    add(&mut tree, "file0.txt", root, GIB, false);
    add(&mut tree, "file1.txt", root, GIB, false);
    tree.finish(root);
    explore::show(window, drive, Arc::new(RwLock::new(tree)), None);
    headless.settle();
}

/// F2 on entry `entry` of `drive`, selected alone.
fn rename(headless: &mut Headless, window: &MainWindow, drive: &str, entry: u32) {
    select(headless, window, drive, &[entry]);
    commands::run(window, Command::Rename);
    headless.settle();
}

/// F2 on Users, «Homes» typed and Enter, and the job waited for.
fn homes(headless: &mut Headless, window: &MainWindow, drive: &str) {
    rename(headless, window, drive, USERS);
    window
        .global::<RenameApi>()
        .invoke_committed(USERS_ROW, "Homes".into());
    done(headless);
}

/// C:\ as `show_archive` makes it, both files already in D:\Archive when `taken`, and both selected and Move to…
/// opened on D:\Archive; the archive's path.
fn move_both(
    headless: &mut Headless,
    window: &MainWindow,
    ops: &FakeOps,
    drive: &str,
    taken: bool,
) -> PathBuf {
    show_archive(headless, window, drive);
    let archive = archive_on_d();
    for name in ["file0.txt", "file1.txt"].iter().filter(|_| taken) {
        ops.put(archive.join(name), false);
    }
    move_to(
        headless,
        window,
        drive,
        &[FIRST, SECOND],
        &archive.display().to_string(),
    );
    archive
}

/// C:\ as `show_archive` makes it, and `file0.txt` selected and Move to… opened on D:\Archive; the archive's path. Its
/// conflicts are looked for at «Move»: the test puts what is there after.
fn move_first(headless: &mut Headless, window: &MainWindow, drive: &str) -> PathBuf {
    show_archive(headless, window, drive);
    let archive = archive_on_d();
    move_to(
        headless,
        window,
        drive,
        &[FIRST],
        &archive.display().to_string(),
    );
    archive
}

/// «Move» answered, and the first conflict waited for.
fn first_conflict(headless: &mut Headless, window: &MainWindow) {
    window.global::<MoveApi>().invoke_answered(true);
    let api = window.global::<ConflictApi>();
    wait_until(headless, || api.get_shown());
}

/// «Move» answered, its first conflict answered «Replace», and the job waited for.
fn replaced(headless: &mut Headless, window: &MainWindow, ops: &FakeOps) {
    first_conflict(headless, window);
    window
        .global::<ConflictApi>()
        .invoke_chosen(ConflictChoice::Replace);
    wait_until(headless, || !ops.copied().is_empty());
    done(headless);
}

/// `entries` selected, then Move to… opened with `folder` typed, and its facts read.
fn move_to(
    headless: &mut Headless,
    window: &MainWindow,
    drive: &str,
    entries: &[u32],
    folder: &str,
) {
    select(headless, window, drive, entries);
    commands::run(window, Command::MoveTo);
    headless.settle();
    let api = window.global::<MoveApi>();
    assert!(api.get_shown(), "Move to… opens");
    api.set_path(folder.into());
    api.invoke_path_edited(folder.into());
    wait_until(headless, || api.get_block() != MoveBlock::Checking);
}

/// § 6.5: F2 on the selected item opens the field over its row in the table.
#[test]
fn rename_opens_the_field_on_the_selected_row() {
    let (mut headless, window, _ops, drive) = scanned();
    rename(&mut headless, &window, &drive, USERS);
    assert_eq!(window.global::<RenameApi>().get_editing_row(), USERS_ROW);
}

/// § 6.5: a name Windows refuses, or one the folder already holds in any case, is said under the field and renames
/// nothing.
#[test]
fn a_name_refused_is_said_and_renames_nothing() {
    let (mut headless, window, ops, drive) = scanned();
    rename(&mut headless, &window, &drive, USERS);
    let api = window.global::<RenameApi>();
    api.invoke_edited(USERS_ROW, "a:b".into());
    assert_eq!(api.get_problem(), RenameProblem::Character);
    assert_eq!(api.get_character().as_str(), ":");
    api.invoke_committed(USERS_ROW, "PAGEFILE.SYS".into());
    assert_eq!(api.get_problem(), RenameProblem::Taken);
    api.invoke_edited(USERS_ROW, "Homes".into());
    assert_eq!(
        api.get_problem(),
        RenameProblem::None,
        "a good name clears it"
    );
    done(&mut headless);
    assert!(ops.renamed().is_empty());
    assert_eq!(name_of(&drive, USERS), "Users");
}

/// § 6.5, rule 3: a name typed acts on the item F2 kept; when that item is no longer on the field's row (the rows
/// moved), the field closes and nothing is renamed.
#[test]
fn the_field_renames_its_own_item_only() {
    let (mut headless, window, ops, drive) = scanned();
    rename(&mut headless, &window, &drive, USERS);
    let api = window.global::<RenameApi>();
    api.invoke_committed(PAGEFILE_ROW, "Homes".into());
    done(&mut headless);
    assert!(ops.renamed().is_empty(), "nothing renamed");
    assert_eq!(api.get_editing_row(), -1, "the field closes");
    assert_eq!(name_of(&drive, PAGEFILE), "pagefile.sys");
}

/// § 6.5: Enter renames; the tree takes the new name and the notice says it, with Undo.
#[test]
fn enter_renames_and_the_tree_follows() {
    let (mut headless, window, ops, drive) = scanned();
    homes(&mut headless, &window, &drive);
    assert_eq!(ops.renamed(), vec![(at_root("Users"), "Homes".to_owned())]);
    assert_eq!(name_of(&drive, USERS), "Homes");
    let notice = window.global::<NoticeApi>().get_notice();
    assert_eq!(notice.what, NoticeWhat::Renamed);
    assert_eq!(notice.name.as_str(), "Homes");
    assert!(notice.step > 0, "with Undo");
}

/// § 6.5, § 6.14: a rename Windows refuses after Enter keeps the old name and says why in an InfoBar under its row;
/// its details say it too.
#[test]
fn a_rename_that_fails_keeps_the_old_name_and_says_why_under_its_row() {
    let (mut headless, window, ops, drive) = scanned();
    ops.fail("Users");
    rename(&mut headless, &window, &drive, USERS);
    let api = window.global::<RenameApi>();
    api.invoke_committed(USERS_ROW, "Homes".into());
    done(&mut headless);
    assert_eq!(name_of(&drive, USERS), "Users");
    assert_eq!(api.get_failed_row(), USERS_ROW, "under its row");
    assert_eq!(api.get_failed().name.as_str(), "Users", "the old name");
    assert_eq!(api.get_failed().problem, ActionProblem::InUse);
    let details = window.global::<DeleteApi>();
    assert_eq!(details.get_details_kind(), ActionKind::Rename);
}

/// § 6.5 Undo: Ctrl+Z puts the old name back.
#[test]
fn undo_puts_the_old_name_back() {
    let (mut headless, window, ops, drive) = scanned();
    homes(&mut headless, &window, &drive);
    commands::run(&window, Command::Undo);
    done(&mut headless);
    assert_eq!(
        ops.renamed().last(),
        Some(&(at_root("Homes"), "Users".to_owned()))
    );
    assert_eq!(name_of(&drive, USERS), "Users");
    assert_eq!(
        window.global::<NoticeApi>().get_notice().what,
        NoticeWhat::RenameUndone
    );
}

/// § 6.5 Undo, rule 3: an Undo that failed keeps its details but offers no «Try again»: tried again from its item
/// alone, it would leave what «Replace» had recycled in the bin unsaid.
#[test]
fn a_failed_undo_offers_no_try_again() {
    let (mut headless, window, ops, drive) = scanned();
    homes(&mut headless, &window, &drive);
    ops.fail("Homes");
    commands::run(&window, Command::Undo);
    done(&mut headless);
    let notice = window.global::<NoticeApi>().get_notice();
    assert_eq!(notice.what, NoticeWhat::UndoFailed);
    let details = window.global::<DeleteApi>();
    assert_eq!(details.get_details_kind(), ActionKind::Rename);
    assert!(!details.get_details_retry(), "no «Try again»");
    details.invoke_retry_requested();
    done(&mut headless);
    assert_eq!(ops.renamed().len(), 1, "nothing tried again");
}

/// § 6.5, rule 3: a name typed in the map's popup after another scan replaced the item's own renames nothing: its entry
/// names a slot of the old scan.
#[test]
fn a_popup_name_after_a_new_scan_renames_nothing() {
    let (mut headless, window, ops, drive) = scanned();
    window.global::<ExploreApi>().set_view(ExploreView::Map);
    headless.settle();
    rename(&mut headless, &window, &drive, USERS);
    show_archive(&mut headless, &window, &drive);
    window
        .global::<RenameApi>()
        .invoke_popup_committed("Homes".into());
    done(&mut headless);
    assert!(ops.renamed().is_empty());
}

/// § 6.13: a system item's rename asks a second time; only «Rename» renames it.
#[test]
fn a_system_item_asks_before_its_rename() {
    let (mut headless, window, ops, drive) = scanned();
    rename(&mut headless, &window, &drive, PAGEFILE);
    window
        .global::<RenameApi>()
        .invoke_committed(PAGEFILE_ROW, "swap.sys".into());
    let system = window.global::<SystemApi>();
    assert!(system.get_shown(), "the second question");
    assert_eq!(system.get_ask(), SystemAsk::Rename);
    done(&mut headless);
    assert!(ops.renamed().is_empty(), "nothing before its answer");

    system.invoke_answered(true);
    done(&mut headless);
    assert_eq!(
        ops.renamed(),
        vec![(at_root("pagefile.sys"), "swap.sys".to_owned())]
    );
}

/// § 6.5: in the Map layout, Rename opens the popup over the item with its name, a folder's selected whole; Enter there
/// renames too.
#[test]
fn the_map_popup_renames() {
    let (mut headless, window, ops, drive) = scanned();
    window.global::<ExploreApi>().set_view(ExploreView::Map);
    headless.settle();
    let api = window.global::<RenameApi>();
    let asked = api.get_popup_asked();
    rename(&mut headless, &window, &drive, USERS);
    assert_ne!(api.get_popup_asked(), asked, "the popup opens");
    assert_eq!(api.get_popup_name().as_str(), "Users");
    assert_eq!(api.get_popup_stem(), "Users".len() as i32);

    api.invoke_popup_committed("Homes".into());
    done(&mut headless);
    assert_eq!(ops.renamed(), vec![(at_root("Users"), "Homes".to_owned())]);
}

/// § 6.5, § 6.14 NoSpace: «Move» waits for a whole path to a folder; another drive without the room blocks it and says
/// what is free and what is needed; the items' own folder has nothing to do.
#[test]
fn move_waits_for_a_folder_with_room() {
    let (mut headless, window, ops, drive) = scanned();
    ops.free_up_to(GIB);
    select(&mut headless, &window, &drive, &[USERS]);
    commands::run(&window, Command::MoveTo);
    headless.settle();
    let api = window.global::<MoveApi>();
    assert_eq!(api.get_block(), MoveBlock::NoFolder);

    move_to(&mut headless, &window, &drive, &[USERS], "Archive");
    assert_eq!(
        api.get_block(),
        MoveBlock::NotWhole,
        "never read from where DiskDome runs"
    );

    move_to(
        &mut headless,
        &window,
        &drive,
        &[USERS],
        &archive_on_d().display().to_string(),
    );
    assert_eq!(api.get_block(), MoveBlock::NoSpace, "Users holds 2 GB");
    assert_eq!(api.get_way(), MoveWay::OtherDrive);
    assert_eq!(api.get_free_text().as_str(), size_text(GIB as f64));

    move_to(
        &mut headless,
        &window,
        &drive,
        &[USERS],
        &format!("C:{MAIN_SEPARATOR}"),
    );
    assert_eq!(api.get_block(), MoveBlock::AlreadyThere);
}

/// § 6.5, rule 3: to another drive the item is copied, then its original deleted; it leaves the scan with its space,
/// the notice names the destination and the destination joins the recent ones.
#[test]
fn a_move_to_another_drive_copies_then_deletes_the_original() {
    let (mut headless, window, ops, drive) = scanned();
    let archive = archive_on_d();
    move_to(
        &mut headless,
        &window,
        &drive,
        &[USERS],
        &archive.display().to_string(),
    );
    assert_eq!(window.global::<MoveApi>().get_block(), MoveBlock::None);
    window.global::<MoveApi>().invoke_answered(true);
    wait_until(&mut headless, || !ops.deleted().is_empty());
    done(&mut headless);
    assert_eq!(
        ops.copied(),
        vec![(at_root("Users"), archive.join("Users"))]
    );
    assert_eq!(ops.deleted(), vec![at_root("Users")]);
    assert_eq!(size_of(&drive, ROOT), GIB, "only pagefile.sys is left");
    let notice = window.global::<NoticeApi>().get_notice();
    assert_eq!(notice.what, NoticeWhat::Moved);
    assert_eq!(notice.place.as_str(), archive.display().to_string());
    assert_eq!(
        settings::current(&window).recent_destinations.first(),
        Some(&archive.display().to_string())
    );
}

/// § 6.13, rule 3: system items ticked in Move to… are asked about a second time; nothing moves before «yes».
#[test]
fn system_items_in_a_move_ask_twice() {
    let (mut headless, window, ops, drive) = scanned();
    move_to(
        &mut headless,
        &window,
        &drive,
        &[PAGEFILE],
        &archive_on_d().display().to_string(),
    );
    let api = window.global::<MoveApi>();
    assert_eq!(
        api.get_block(),
        MoveBlock::OnlySystem,
        "left out until ticked"
    );
    api.set_include_system(CheckboxState::Checked);
    api.invoke_include_toggled();
    wait_until(&mut headless, || api.get_block() == MoveBlock::None);
    api.invoke_answered(true);
    let system = window.global::<SystemApi>();
    assert!(system.get_shown(), "the second question");
    assert_eq!(system.get_ask(), SystemAsk::Move);
    assert_eq!(system.get_count(), 1);
    done(&mut headless);
    assert!(ops.copied().is_empty(), "nothing before its answer");

    system.invoke_answered(true);
    wait_until(&mut headless, || !ops.copied().is_empty());
    done(&mut headless);
    assert_eq!(ops.copied()[0].0, at_root("pagefile.sys"));
}

/// § 6.5: on the same drive the item moves into the folder in the tree, with every folder's totals; Undo brings it
/// back.
#[test]
fn a_move_on_the_same_drive_moves_the_entry_and_undo_brings_it_back() {
    let (mut headless, window, ops, drive) = scanned();
    show_archive(&mut headless, &window, &drive);
    let folder = at_root("Archive");
    move_to(
        &mut headless,
        &window,
        &drive,
        &[FIRST],
        &folder.display().to_string(),
    );
    assert_eq!(window.global::<MoveApi>().get_way(), MoveWay::SameDrive);
    window.global::<MoveApi>().invoke_answered(true);
    wait_until(&mut headless, || !ops.moved().is_empty());
    done(&mut headless);
    assert_eq!(ops.moved(), vec![(at_root("file0.txt"), folder.clone())]);
    assert!(ops.copied().is_empty(), "nothing copied on one drive");
    assert_eq!(parent_of(&drive, FIRST), ARCHIVE);
    assert_eq!(size_of(&drive, ARCHIVE), GIB);

    commands::run(&window, Command::Undo);
    wait_until(&mut headless, || ops.moved().len() == 2);
    done(&mut headless);
    assert_eq!(
        ops.moved().last(),
        Some(&(folder.join("file0.txt"), at_root("")))
    );
    assert_eq!(parent_of(&drive, FIRST), ROOT);
    assert_eq!(size_of(&drive, ARCHIVE), 0);
}

/// § 6.5 Conflicts: «Keep both» with «Do the same for the other 1 conflict» answers both, each copied to a numbered
/// place; nothing is written over.
#[test]
fn keep_both_for_the_others_too() {
    let (mut headless, window, ops, drive) = scanned();
    let archive = move_both(&mut headless, &window, &ops, &drive, true);
    first_conflict(&mut headless, &window);
    let api = window.global::<ConflictApi>();
    assert_eq!(api.get_name().as_str(), "file0.txt");
    assert_eq!(api.get_others(), 1);

    api.set_same_for_others(CheckboxState::Checked);
    api.invoke_chosen(ConflictChoice::KeepBoth);
    assert!(!api.get_shown(), "both answered");
    wait_until(&mut headless, || ops.copied().len() == 2);
    done(&mut headless);
    assert_eq!(
        ops.copied(),
        vec![
            (at_root("file0.txt"), archive.join("file0 (2).txt")),
            (at_root("file1.txt"), archive.join("file1 (2).txt")),
        ]
    );
    assert!(ops.recycled().is_empty());
}

/// § 6.5 Conflicts: each side shows its own kind: a file meeting a folder is said as a folder there.
#[test]
fn a_file_meeting_a_folder_shows_each_as_it_is() {
    let (mut headless, window, ops, drive) = scanned();
    let archive = move_first(&mut headless, &window, &drive);
    ops.put(archive.join("file0.txt"), true);
    first_conflict(&mut headless, &window);
    let api = window.global::<ConflictApi>();
    assert!(!api.get_moving_folder());
    assert!(api.get_existing_folder());
}

/// § 6.5 Conflicts: «Replace» sends the existing item to the Recycle Bin, then moves the item into its place.
#[test]
fn replace_sends_the_existing_item_to_the_recycle_bin() {
    let (mut headless, window, ops, drive) = scanned();
    let archive = move_first(&mut headless, &window, &drive);
    ops.put(archive.join("file0.txt"), false);
    replaced(&mut headless, &window, &ops);
    assert_eq!(ops.recycled(), vec![archive.join("file0.txt")]);
    assert_eq!(
        ops.copied(),
        vec![(at_root("file0.txt"), archive.join("file0.txt"))]
    );
}

/// § 6.13, rule 3: «Replace» on a system file there asks a second time; nothing goes to the bin before «yes».
#[test]
fn replace_of_a_system_file_asks_twice() {
    let (mut headless, window, ops, drive) = scanned();
    let archive = move_first(&mut headless, &window, &drive);
    ops.put_system(archive.join("file0.txt"));
    first_conflict(&mut headless, &window);
    assert!(window.global::<ConflictApi>().get_existing_system());
    window
        .global::<ConflictApi>()
        .invoke_chosen(ConflictChoice::Replace);
    let system = window.global::<SystemApi>();
    assert!(system.get_shown(), "the second question");
    assert_eq!(system.get_ask(), SystemAsk::Replace);
    done(&mut headless);
    assert!(ops.recycled().is_empty(), "nothing before its answer");

    system.invoke_answered(true);
    wait_until(&mut headless, || !ops.recycled().is_empty());
    done(&mut headless);
    assert_eq!(ops.recycled(), vec![archive.join("file0.txt")]);
}

/// § 6.5 Conflicts: «Skip» leaves its item where it is and asks the next.
#[test]
fn skip_leaves_its_item_and_asks_the_next() {
    let (mut headless, window, ops, drive) = scanned();
    let archive = move_both(&mut headless, &window, &ops, &drive, true);
    first_conflict(&mut headless, &window);
    let api = window.global::<ConflictApi>();
    api.invoke_chosen(ConflictChoice::Skip);
    assert!(api.get_shown(), "the next conflict");
    assert_eq!(api.get_name().as_str(), "file1.txt");
    api.invoke_chosen(ConflictChoice::KeepBoth);
    assert!(!api.get_shown());
    wait_until(&mut headless, || !ops.copied().is_empty());
    done(&mut headless);
    assert_eq!(
        ops.copied(),
        vec![(at_root("file1.txt"), archive.join("file1 (2).txt"))]
    );
}

/// § 6.5 Conflicts: «Cancel all» moves nothing at all, even the items answered before.
#[test]
fn cancel_all_moves_nothing() {
    let (mut headless, window, ops, drive) = scanned();
    move_both(&mut headless, &window, &ops, &drive, true);
    first_conflict(&mut headless, &window);
    let api = window.global::<ConflictApi>();
    api.invoke_chosen(ConflictChoice::KeepBoth);
    api.invoke_chosen(ConflictChoice::CancelAll);
    assert!(!api.get_shown());
    done(&mut headless);
    assert!(ops.copied().is_empty());
}

/// § 6.5: a move whose items all merged into the folders of their names has nothing Undo can take back: its notice
/// offers no «Undo».
#[test]
fn a_move_with_nothing_to_take_back_offers_no_undo() {
    let (mut headless, window, ops, drive) = scanned();
    show_archive(&mut headless, &window, &drive);
    let destination = PathBuf::from(format!("D:{MAIN_SEPARATOR}"));
    ops.put(destination.join("Archive"), true);
    move_to(
        &mut headless,
        &window,
        &drive,
        &[ARCHIVE],
        &destination.display().to_string(),
    );
    replaced(&mut headless, &window, &ops);
    let notice = window.global::<NoticeApi>().get_notice();
    assert_eq!(notice.what, NoticeWhat::Moved);
    assert_eq!(notice.step, 0, "no Undo");
}

/// § 6.5 «Partly done»: a move that fails for one item says how many of how many moved, where, and keeps the details;
/// «Try again» moves it there.
#[test]
fn a_partly_done_move_says_so_and_tries_again() {
    let (mut headless, window, ops, drive) = scanned();
    ops.fail("file1.txt");
    let archive = move_both(&mut headless, &window, &ops, &drive, false);
    window.global::<MoveApi>().invoke_answered(true);
    wait_until(&mut headless, || !ops.copied().is_empty());
    done(&mut headless);
    let notice = window.global::<NoticeApi>().get_notice();
    assert_eq!(notice.what, NoticeWhat::MoveFailed);
    assert_eq!(
        (
            notice.second_count,
            notice.count,
            notice.total_text.as_str()
        ),
        (1, 1, "2"),
        "1 of 2 moved, 1 not"
    );
    assert_eq!(notice.place.as_str(), archive.display().to_string());
    let details = window.global::<DeleteApi>();
    assert_eq!(details.get_details_kind(), ActionKind::Move);
    assert_eq!(
        explore::selection(&drive),
        vec![SECOND],
        "what failed stays selected"
    );

    ops.heal("file1.txt");
    details.invoke_retry_requested();
    wait_until(&mut headless, || ops.copied().len() == 2);
    done(&mut headless);
    assert_eq!(
        ops.copied().last(),
        Some(&(at_root("file1.txt"), archive.join("file1.txt")))
    );
}

/// § 6.5, § 6.14, rule 3: a destination that cannot be read for one item is never taken as empty: the move stops
/// before anything moves, and every item, the readable one too, is said as not moved with Windows' cause.
#[test]
fn an_unreadable_destination_moves_nothing_and_says_why() {
    let (mut headless, window, ops, drive) = scanned();
    ops.unreadable("file1.txt", FileError::AccessDenied);
    move_both(&mut headless, &window, &ops, &drive, false);
    window.global::<MoveApi>().invoke_answered(true);
    let notices = window.global::<NoticeApi>();
    wait_until(&mut headless, || {
        notices.get_notice().what == NoticeWhat::MoveFailed
    });
    done(&mut headless);
    assert!(ops.copied().is_empty(), "nothing copied");
    assert!(ops.moved().is_empty(), "nothing moved");
    assert_eq!(
        ops.looked.load(Ordering::Relaxed),
        2,
        "each item's place looked into once, before any job: no move started"
    );
    assert_eq!(notices.get_notice().count, 2, "both items not moved");
    let problems: Vec<ActionProblem> = window
        .global::<DeleteApi>()
        .get_failures()
        .iter()
        .map(|failure| failure.problem)
        .collect();
    assert_eq!(
        problems,
        [ActionProblem::AccessDenied, ActionProblem::AccessDenied]
    );
}

/// § 6.13: Move to… needs a selection first.
#[test]
fn move_to_needs_a_selection() {
    let (mut headless, window, _ops, drive) = scanned();
    select(&mut headless, &window, &drive, &[]);
    assert!(!commands::state(&window, Command::MoveTo).enabled);
    select(&mut headless, &window, &drive, &[PAGEFILE]);
    assert!(commands::state(&window, Command::MoveTo).enabled);
}

/// #342 (UAT step 2), § 6.5, skill `dome-wording`: in Italian, a name Windows refuses, typed key by key in the field,
/// is said under it in Italian, naming the character, and renames nothing.
#[test]
fn in_italian_a_refused_name_is_said_in_italian() {
    use dome_ui_headless::access::named;
    use i_slint_backend_testing::AccessibleRole;
    let (mut headless, window, ops, drive) = scanned();
    settings::use_language(settings::Language::Italian);
    headless.settle();
    rename(&mut headless, &window, &drive, USERS);
    headless.type_keys("a:b");
    headless.settle();
    assert!(
        !named(
            &window,
            "Carattere non consentito nel nome: :",
            AccessibleRole::Text
        )
        .is_empty(),
        "the refusal in Italian under the field"
    );
    done(&mut headless);
    assert!(ops.renamed().is_empty());
}
