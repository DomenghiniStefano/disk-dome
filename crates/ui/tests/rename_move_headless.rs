//! Rename and Move to… (`crates/ui/src/rename_move.rs`, `crates/ui/src/file_actions.rs`, `docs/screens.md` § 6.5,
//! § 6.13, § 6.14; rule 3) in the main window over a fake C: (`support/scan.rs`), every action reaching a fake of the
//! file actions (`support/file_ops.rs`): F2 opens the field on the selected row, or the map's popup; a name Windows
//! refuses or the folder holds is said and renames nothing; Enter renames and the tree follows; a failure keeps the old
//! name and says why; a system item asks twice; Undo puts the old name back. Move to… waits for a folder with room;
//! another drive is copied, then the original deleted; the same drive moves the entry in the tree; Undo brings it back;
//! the conflicts are asked one at a time («Keep both» for all, «Replace» to the Recycle Bin, «Skip», «Cancel all»); a
//! partly done move says so, keeps its details and tries again.
//!
//! The field's own behaviour (the name selected without its extension, Esc, a click elsewhere and a scroll cancelling)
//! is the Table's, tested with it (`crates/dome-ui-harness/tests/table_headless.rs`).

#![cfg(feature = "kit")]

mod support;

use std::path::{MAIN_SEPARATOR, PathBuf};
use std::sync::{Arc, RwLock};

use diskdome_ui::commands::{self, Command};
use diskdome_ui::explore_tree::read;
use diskdome_ui::generated::{
    ActionKind, ActionProblem, CheckboxState, ConflictApi, ConflictChoice, DeleteApi, ExploreApi,
    ExploreView, MainWindow, MoveApi, MoveBlock, MoveWay, NoticeApi, NoticeWhat, RenameApi,
    RenameProblem,
};
use diskdome_ui::table_cells::size_text;
use diskdome_ui::{explore, settings};
use dome_ui_headless::Headless;
use slint::{ComponentHandle, Model};
use support::file_ops::{at_root, done, scanned, size_of};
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
    select(&mut headless, &window, &drive, &[USERS]);
    commands::run(&window, Command::Rename);
    headless.settle();
    assert_eq!(window.global::<RenameApi>().get_editing_row(), USERS_ROW);
}

/// § 6.5: a name Windows refuses, or one the folder already holds in any case, is said under the field and renames
/// nothing.
#[test]
fn a_name_refused_is_said_and_renames_nothing() {
    let (mut headless, window, ops, drive) = scanned();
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

/// § 6.5: Enter renames; the tree takes the new name and the notice says it, with Undo.
#[test]
fn enter_renames_and_the_tree_follows() {
    let (mut headless, window, ops, drive) = scanned();
    window
        .global::<RenameApi>()
        .invoke_committed(USERS_ROW, "Homes".into());
    done(&mut headless);
    assert_eq!(ops.renamed(), vec![(at_root("Users"), "Homes".to_owned())]);
    assert_eq!(name_of(&drive, USERS), "Homes");
    let notice = window.global::<NoticeApi>().get_notice();
    assert_eq!(notice.what, NoticeWhat::Renamed);
    assert_eq!(notice.name.as_str(), "Homes");
}

/// § 6.5, § 6.14: a rename Windows refuses after Enter keeps the old name, and its details say why.
#[test]
fn a_rename_that_fails_keeps_the_old_name_and_says_why() {
    let (mut headless, window, ops, drive) = scanned();
    ops.fail("Users");
    window
        .global::<RenameApi>()
        .invoke_committed(USERS_ROW, "Homes".into());
    done(&mut headless);
    assert_eq!(name_of(&drive, USERS), "Users");
    let notice = window.global::<NoticeApi>().get_notice();
    assert_eq!(notice.what, NoticeWhat::RenameFailed);
    assert_eq!(notice.name.as_str(), "Users", "the old name");
    let api = window.global::<DeleteApi>();
    assert_eq!(api.get_details_kind(), ActionKind::Rename);
    let failure = api.get_failures().row_data(0).expect("one failure");
    assert_eq!(failure.problem, ActionProblem::InUse);
}

/// § 6.5 Undo: Ctrl+Z puts the old name back.
#[test]
fn undo_puts_the_old_name_back() {
    let (mut headless, window, ops, drive) = scanned();
    window
        .global::<RenameApi>()
        .invoke_committed(USERS_ROW, "Homes".into());
    done(&mut headless);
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

/// § 6.13: a system item's rename asks a second time; only «Rename» renames it.
#[test]
fn a_system_item_asks_before_its_rename() {
    let (mut headless, window, ops, _drive) = scanned();
    let api = window.global::<RenameApi>();
    api.invoke_committed(PAGEFILE_ROW, "swap.sys".into());
    assert!(api.get_system_shown(), "the second question");
    done(&mut headless);
    assert!(ops.renamed().is_empty(), "nothing before its answer");

    api.invoke_system_answered(true);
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
    select(&mut headless, &window, &drive, &[USERS]);
    let api = window.global::<RenameApi>();
    let asked = api.get_popup_asked();
    commands::run(&window, Command::Rename);
    headless.settle();
    assert_ne!(api.get_popup_asked(), asked, "the popup opens");
    assert_eq!(api.get_popup_name().as_str(), "Users");
    assert_eq!(api.get_popup_stem(), "Users".len() as i32);

    api.invoke_popup_committed("Homes".into());
    done(&mut headless);
    assert_eq!(ops.renamed(), vec![(at_root("Users"), "Homes".to_owned())]);
}

/// § 6.5, § 6.14 NoSpace: «Move» waits for a folder; another drive without the room blocks it and says what is free
/// and what is needed; the items' own folder has nothing to do.
#[test]
fn move_waits_for_a_folder_with_room() {
    let (mut headless, window, ops, drive) = scanned();
    ops.free_up_to(GIB);
    select(&mut headless, &window, &drive, &[USERS]);
    commands::run(&window, Command::MoveTo);
    headless.settle();
    let api = window.global::<MoveApi>();
    assert_eq!(api.get_block(), MoveBlock::NoFolder);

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
    show_archive(&mut headless, &window, &drive);
    let archive = archive_on_d();
    ops.put(archive.join("file0.txt"), false);
    ops.put(archive.join("file1.txt"), false);
    move_to(
        &mut headless,
        &window,
        &drive,
        &[FIRST, SECOND],
        &archive.display().to_string(),
    );
    window.global::<MoveApi>().invoke_answered(true);
    let api = window.global::<ConflictApi>();
    wait_until(&mut headless, || api.get_shown());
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

/// § 6.5 Conflicts: «Replace» sends the existing item to the Recycle Bin, then moves the item into its place.
#[test]
fn replace_sends_the_existing_item_to_the_recycle_bin() {
    let (mut headless, window, ops, drive) = scanned();
    show_archive(&mut headless, &window, &drive);
    let archive = archive_on_d();
    ops.put(archive.join("file0.txt"), false);
    move_to(
        &mut headless,
        &window,
        &drive,
        &[FIRST],
        &archive.display().to_string(),
    );
    window.global::<MoveApi>().invoke_answered(true);
    let api = window.global::<ConflictApi>();
    wait_until(&mut headless, || api.get_shown());
    api.invoke_chosen(ConflictChoice::Replace);
    wait_until(&mut headless, || !ops.copied().is_empty());
    done(&mut headless);
    assert_eq!(ops.recycled(), vec![archive.join("file0.txt")]);
    assert_eq!(
        ops.copied(),
        vec![(at_root("file0.txt"), archive.join("file0.txt"))]
    );
}

/// § 6.5 Conflicts: «Skip» leaves its item where it is and asks the next; «Cancel all» moves nothing at all.
#[test]
fn skip_leaves_one_and_cancel_all_moves_nothing() {
    let (mut headless, window, ops, drive) = scanned();
    show_archive(&mut headless, &window, &drive);
    let archive = archive_on_d();
    ops.put(archive.join("file0.txt"), false);
    ops.put(archive.join("file1.txt"), false);
    let api = window.global::<ConflictApi>();
    for (second, copied) in [
        (
            ConflictChoice::KeepBoth,
            vec![(at_root("file1.txt"), archive.join("file1 (2).txt"))],
        ),
        (ConflictChoice::CancelAll, Vec::new()),
    ] {
        let before = ops.copied().len();
        move_to(
            &mut headless,
            &window,
            &drive,
            &[FIRST, SECOND],
            &archive.display().to_string(),
        );
        window.global::<MoveApi>().invoke_answered(true);
        wait_until(&mut headless, || api.get_shown());
        api.invoke_chosen(ConflictChoice::Skip);
        assert!(api.get_shown(), "the next conflict");
        assert_eq!(api.get_name().as_str(), "file1.txt");
        api.invoke_chosen(second);
        assert!(!api.get_shown());
        done(&mut headless);
        assert_eq!(ops.copied()[before..].to_vec(), copied, "{second:?}");
    }
}

/// § 6.5 «Partly done»: a move that fails for one item says how many moved and how many not, where, and keeps the
/// details; «Try again» moves it there.
#[test]
fn a_partly_done_move_says_so_and_tries_again() {
    let (mut headless, window, ops, drive) = scanned();
    show_archive(&mut headless, &window, &drive);
    let archive = archive_on_d();
    ops.fail("file1.txt");
    move_to(
        &mut headless,
        &window,
        &drive,
        &[FIRST, SECOND],
        &archive.display().to_string(),
    );
    window.global::<MoveApi>().invoke_answered(true);
    wait_until(&mut headless, || !ops.copied().is_empty());
    done(&mut headless);
    let notice = window.global::<NoticeApi>().get_notice();
    assert_eq!(notice.what, NoticeWhat::MoveFailed);
    assert_eq!(
        (notice.second_count, notice.count),
        (1, 1),
        "1 moved, 1 not"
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

/// § 6.13: Move to… needs a selection first.
#[test]
fn move_to_needs_a_selection() {
    let (mut headless, window, _ops, drive) = scanned();
    select(&mut headless, &window, &drive, &[]);
    assert!(!commands::state(&window, Command::MoveTo).enabled);
    select(&mut headless, &window, &drive, &[PAGEFILE]);
    assert!(commands::state(&window, Command::MoveTo).enabled);
}
