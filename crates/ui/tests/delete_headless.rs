//! Deleting from Explore (`crates/ui/src/file_actions.rs`, `docs/screens.md` § 6.4, § 6.5, § 6.13, § 6.14; rule 3) in
//! the main window over a fake C: (`support/scan.rs`), every action reaching a fake of the file actions
//! (`support/file_ops.rs`): nothing is touched before the answer, the confirmation lists five items and counts the
//! rest, system items and items the filters hide are left out until ticked, system items ask twice, Enter never deletes
//! for good, the totals fall as the items go, a row being deleted cannot be selected and its folder waits, the drive is
//! not scanned again meanwhile, Undo puts the items back (the notice's own step only), what failed stays selected with
//! its reason and can be tried again, and the window asks before closing while a job runs and stops it at its item.

#![cfg(feature = "kit")]

mod support;

use std::sync::{Arc, RwLock};

use diskdome_core::attr;
use diskdome_platform::file_ops::FileError;
use diskdome_platform::shell::{ShellCause, ShellError};
use diskdome_ui::commands::{self, Command, CommandState};
use diskdome_ui::generated::{
    ActionProblem, CheckboxState, CommandReason, DeleteApi, DeleteBlock, DeleteKind, DeleteSpecial,
    FiltersApi, MainWindow, NoticeApi, NoticeWhat, OperationKind, OperationState, OperationsApi,
};
use diskdome_ui::table_cells::size_text;
use diskdome_ui::test_tree::wide_drive;
use diskdome_ui::{explore, file_actions, filters};
use dome_ui_headless::Headless;
use dome_ui_headless::waits::PAST_BASE;
use slint::platform::Key;
use slint::{ComponentHandle, Model};
use support::file_ops::{HOLDER, at_root, done, scanned, size_of};
use support::scan::{GIB, select, show_files, wait_on_workers, wait_until};
use support::shell::failing_shell;
use support::tree::{add, empty};

/// The entries of the fake walk's tree (`support::scan::found`), in the order they were pushed.
const ROOT: u32 = 0;
const USERS: u32 = 1;
const PHOTO: u32 = 2;
const PAGEFILE: u32 = 3;

/// The items a confirmation lists before «and N more» (§ 6.4 point 1).
const LISTED: usize = 5;

/// A wide drive whose filters' count outlasts the checks made while it runs: about a million files.
const WIDE_TOP: u64 = 100;
const WIDE_SUB: u64 = 10;
const WIDE_FILES: u64 = 1_000;
/// The wide drive's first folder, «top0».
const WIDE_FIRST: u32 = 1;

/// `entries` selected, then «Move to Recycle Bin» (Del) asked for.
fn ask_recycle(headless: &mut Headless, window: &MainWindow, drive: &str, entries: &[u32]) {
    select(headless, window, drive, entries);
    commands::run(window, Command::Recycle);
    headless.settle();
}

/// Rule 3, § 6.4 point 1: Del asks first; nothing goes to the Recycle Bin before the answer, nor after «Cancel».
#[test]
fn nothing_is_touched_before_the_answer() {
    let (mut headless, window, ops, drive) = scanned();
    ask_recycle(&mut headless, &window, &drive, &[USERS]);
    let api = window.global::<DeleteApi>();
    assert!(api.get_shown(), "the confirmation opens");
    assert_eq!(api.get_kind(), DeleteKind::Recycle);
    assert!(ops.recycled().is_empty(), "nothing before the answer");

    api.invoke_answered(false);
    done(&mut headless);
    assert!(ops.recycled().is_empty(), "nothing after «Cancel»");
    assert_eq!(
        size_of(&drive, ROOT),
        3 * GIB,
        "the totals are as they were"
    );
}

/// § 6.4 point 1: the confirmation lists the first five items, then «and N more», and the total of them all.
#[test]
fn the_confirmation_lists_five_items_then_how_many_more() {
    let (mut headless, window, _ops, drive) = scanned();
    let files = show_files(&mut headless, &window, &drive, &[GIB; LISTED + 2]);
    ask_recycle(&mut headless, &window, &drive, &files);
    let api = window.global::<DeleteApi>();
    assert_eq!(api.get_items().count, (LISTED + 2) as i32);
    assert_eq!(api.get_items().rows.row_count(), LISTED);
    assert_eq!(api.get_items().more, 2);
    assert_eq!(
        api.get_items().total_text.as_str(),
        size_text(((LISTED + 2) as u64 * GIB) as f64)
    );
}

/// § 6.4 point 6: «Move to Recycle Bin» sends the items there, and every folder above them falls by what they held.
#[test]
fn confirming_moves_to_the_recycle_bin_and_lowers_the_totals() {
    let (mut headless, window, ops, drive) = scanned();
    ask_recycle(&mut headless, &window, &drive, &[USERS]);
    window.global::<DeleteApi>().invoke_answered(true);
    done(&mut headless);
    assert_eq!(ops.recycled(), vec![at_root("Users")]);
    assert_eq!(size_of(&drive, ROOT), GIB, "only pagefile.sys is left");
    let notice = window.global::<NoticeApi>().get_notice();
    assert_eq!(notice.what, NoticeWhat::Recycled);
    assert_eq!(notice.count, 1);
}

/// § 6.4 point 3: a system item is left out until «Include system items» is ticked; the others go.
#[test]
fn a_system_item_is_left_out_until_ticked() {
    let (mut headless, window, ops, drive) = scanned();
    ask_recycle(&mut headless, &window, &drive, &[USERS, PAGEFILE]);
    let api = window.global::<DeleteApi>();
    assert_eq!(api.get_system(), 1, "pagefile.sys is a system item");
    assert_eq!(api.get_items().count, 1, "only Users is acted on");
    assert!(api.get_others(), "the button says «the other 1»");
    api.invoke_answered(true);
    done(&mut headless);
    assert_eq!(ops.recycled(), vec![at_root("Users")]);
}

/// § 6.4 point 3: with only system items, the primary button is disabled with its reason.
#[test]
fn only_system_items_leave_nothing_to_do() {
    let (mut headless, window, ops, drive) = scanned();
    ask_recycle(&mut headless, &window, &drive, &[PAGEFILE]);
    let api = window.global::<DeleteApi>();
    assert_eq!(api.get_block(), DeleteBlock::System, "nothing to act on");
    api.invoke_answered(true);
    done(&mut headless);
    assert!(
        ops.recycled().is_empty(),
        "the disabled answer does nothing"
    );
}

/// § 6.4 point 3: system items ticked, a second dialog asks again; its «Cancel» touches nothing, «Delete system files»
/// acts.
#[test]
fn ticked_system_items_ask_a_second_time() {
    let (mut headless, window, ops, drive) = scanned();
    ask_recycle(&mut headless, &window, &drive, &[PAGEFILE]);
    let api = window.global::<DeleteApi>();
    api.set_include_system(CheckboxState::Checked);
    api.invoke_include_toggled();
    assert_eq!(api.get_block(), DeleteBlock::None);
    assert!(api.get_asks_twice(), "«Continue»");
    api.invoke_answered(true);
    headless.settle();
    assert!(api.get_system_shown(), "the second dialog opens");
    assert_eq!(api.get_system_count(), 1);
    assert!(api.get_locked_files(), "it says pagefile.sys is in use");
    assert!(
        ops.recycled().is_empty(),
        "nothing before the second answer"
    );

    api.invoke_system_answered(true);
    done(&mut headless);
    assert_eq!(ops.recycled(), vec![at_root("pagefile.sys")]);
}

/// § 6.4 point 2: on the permanent delete's confirmation, Enter answers «Cancel».
#[test]
fn enter_on_the_permanent_delete_cancels() {
    let (mut headless, window, ops, drive) = scanned();
    select(&mut headless, &window, &drive, &[USERS]);
    commands::run(&window, Command::DeletePermanently);
    headless.wait(PAST_BASE);
    let api = window.global::<DeleteApi>();
    assert!(api.get_shown());
    assert_eq!(api.get_kind(), DeleteKind::Permanent);
    headless.key(Key::Return);
    done(&mut headless);
    assert!(!api.get_shown(), "Enter closes it");
    assert!(ops.deleted().is_empty(), "and deletes nothing");
}

/// Two files at C:'s root, both selected, and the search «file0» asked for: file1.txt is hidden once it is counted.
fn two_files_searched(headless: &mut Headless, window: &MainWindow, drive: &str) -> Vec<u32> {
    let files = show_files(headless, window, drive, &[GIB, GIB]);
    select(headless, window, drive, &files);
    let filters_api = window.global::<FiltersApi>();
    filters_api.set_text("file0".into());
    filters_api.invoke_search_requested("file0".into());
    files
}

/// Rule 3: a count that ended on its worker is still counting until its totals are taken; a delete asked meanwhile
/// opens nothing, and once they are taken the hidden item is left out.
#[test]
fn a_count_ended_but_not_taken_still_holds_the_delete() {
    let (mut headless, window, _ops, drive) = scanned();
    let files = two_files_searched(&mut headless, &window, &drive);
    // The event loop does not run: the worker ends, its totals wait in the channel.
    wait_on_workers(|| filters::count_ended(&drive));
    assert!(filters::counting(&drive), "not taken yet: still counting");
    file_actions::recycle(&window, &drive, files.clone());
    let api = window.global::<DeleteApi>();
    assert!(!api.get_shown(), "nothing is asked yet");

    wait_until(&mut headless, || !filters::counting(&drive));
    file_actions::recycle(&window, &drive, files);
    assert!(api.get_shown());
    assert_eq!(api.get_hidden(), 1, "file1.txt is left out");
}

/// § 6.4 point 4: ticking «Include the hidden one too» takes the hidden item with the others.
#[test]
fn the_hidden_item_goes_once_included() {
    let (mut headless, window, ops, drive) = scanned();
    two_files_searched(&mut headless, &window, &drive);
    wait_until(&mut headless, || !filters::counting(&drive));
    commands::run(&window, Command::Recycle);
    headless.settle();
    let api = window.global::<DeleteApi>();
    api.set_include_hidden(CheckboxState::Checked);
    api.invoke_include_toggled();
    assert_eq!(api.get_items().count, 2, "both files");
    assert_eq!(api.get_block(), DeleteBlock::None);
    api.invoke_answered(true);
    done(&mut headless);
    assert_eq!(
        ops.recycled(),
        vec![at_root("file0.txt"), at_root("file1.txt")]
    );
}

/// § 6.4 point 4: an item the search hides is left out until «Include the hidden one too» is ticked.
#[test]
fn an_item_the_filters_hide_is_left_out_until_included() {
    let (mut headless, window, ops, drive) = scanned();
    two_files_searched(&mut headless, &window, &drive);
    wait_until(&mut headless, || !filters::counting(&drive));

    commands::run(&window, Command::Recycle);
    headless.settle();
    let api = window.global::<DeleteApi>();
    assert_eq!(api.get_hidden(), 1, "file1.txt is hidden");
    assert_eq!(api.get_items().count, 1, "only file0.txt is acted on");
    api.invoke_answered(true);
    done(&mut headless);
    assert_eq!(ops.recycled(), vec![at_root("file0.txt")]);
}

/// Rule 3, § 6.13: while the filters count what they hide, Del and Shift+Del are disabled with their reason.
#[test]
fn deletes_wait_while_the_filters_count() {
    let (mut headless, window, _ops, drive) = scanned();
    explore::show(
        &window,
        &drive,
        Arc::new(RwLock::new(wide_drive(WIDE_TOP, WIDE_SUB, WIDE_FILES))),
        None,
    );
    headless.settle();
    select(&mut headless, &window, &drive, &[WIDE_FIRST]);
    let filters_api = window.global::<FiltersApi>();
    filters_api.set_text("file1".into());
    filters_api.invoke_search_requested("file1".into());
    assert!(filters::counting(&drive), "the count is still running");
    for command in [Command::Recycle, Command::DeletePermanently] {
        assert_eq!(
            commands::state(&window, command),
            CommandState {
                enabled: false,
                reason: CommandReason::FiltersCounting
            },
            "{command:?}"
        );
    }
    file_actions::recycle(&window, &drive, vec![WIDE_FIRST]);
    assert!(
        !window.global::<DeleteApi>().get_shown(),
        "nothing is asked either"
    );
}

/// § 4.9, § 6.4 point 6: a row being deleted cannot be selected, and the status bar shows the job while it runs.
#[test]
fn a_row_being_deleted_cannot_be_selected() {
    let (mut headless, window, ops, drive) = scanned();
    ops.gate.hold();
    ask_recycle(&mut headless, &window, &drive, &[USERS]);
    window.global::<DeleteApi>().invoke_answered(true);
    headless.settle();
    assert!(file_actions::running());
    let operations = window.global::<OperationsApi>().get_operations();
    assert_eq!(operations.row_count(), 1, "the job's row");
    assert_eq!(
        operations.row_data(0).map(|row| row.kind),
        Some(OperationKind::Recycle)
    );

    select(&mut headless, &window, &drive, &[USERS]);
    assert!(
        explore::selection(&drive).is_empty(),
        "the pending row stays out of the selection"
    );
    ops.gate.open();
    done(&mut headless);
    assert_eq!(operations.row_count(), 0, "the row goes with the job");
}

/// § 6.5: Undo (Ctrl+Z) puts what went to the Recycle Bin back where it was, with its totals; the restore has its row in
/// the status bar while it runs.
#[test]
fn undo_puts_the_items_back() {
    let (mut headless, window, ops, drive) = scanned();
    ask_recycle(&mut headless, &window, &drive, &[USERS]);
    window.global::<DeleteApi>().invoke_answered(true);
    done(&mut headless);
    assert!(commands::state(&window, Command::Undo).enabled);

    ops.gate.hold();
    commands::run(&window, Command::Undo);
    headless.settle();
    let operations = window.global::<OperationsApi>().get_operations();
    assert_eq!(
        operations.row_data(0).map(|row| row.kind),
        Some(OperationKind::Restore),
        "the restore's row"
    );
    ops.gate.open();
    done(&mut headless);
    assert_eq!(ops.restored(), vec![at_root("Users")]);
    assert_eq!(size_of(&drive, ROOT), 3 * GIB, "Users counts again");
    assert_eq!(
        commands::state(&window, Command::Undo).reason,
        CommandReason::NothingToUndo
    );
}

/// § 6.5: a notice's «Undo» takes back its own action only: clicked twice, the older action stays in the Recycle Bin;
/// the notice closes as its undo starts.
#[test]
fn a_notice_undoes_its_own_action_only() {
    let (mut headless, window, ops, drive) = scanned();
    let files = show_files(&mut headless, &window, &drive, &[GIB, GIB]);
    for &file in &files {
        ask_recycle(&mut headless, &window, &drive, &[file]);
        window.global::<DeleteApi>().invoke_answered(true);
        done(&mut headless);
    }
    let notices = window.global::<NoticeApi>();
    let second = notices.get_notice();
    assert_eq!(second.what, NoticeWhat::Recycled);
    let withdrawn = notices.get_withdrawn();

    notices.invoke_acted(second.clone());
    assert_ne!(notices.get_withdrawn(), withdrawn, "the notice closes");
    done(&mut headless);
    notices.invoke_acted(second);
    done(&mut headless);
    assert_eq!(
        ops.restored(),
        vec![at_root("file1.txt")],
        "file0.txt stays in the bin"
    );
}

/// § 6.1 «After an action», § 6.14: an item that failed stays selected, and its details say why.
#[test]
fn a_failed_item_stays_selected_with_its_reason() {
    let (mut headless, window, ops, drive) = scanned();
    ops.fail("Users");
    ask_recycle(&mut headless, &window, &drive, &[USERS]);
    window.global::<DeleteApi>().invoke_answered(true);
    done(&mut headless);
    assert_eq!(explore::selection(&drive), vec![USERS]);
    assert_eq!(size_of(&drive, ROOT), 3 * GIB, "nothing was taken out");
    let failures = window.global::<DeleteApi>().get_failures();
    let failure = failures.row_data(0).expect("one failure");
    assert_eq!(failure.problem, ActionProblem::InUse);
    assert_eq!(failure.by.as_str(), HOLDER);
    assert_eq!(
        window.global::<NoticeApi>().get_notice().what,
        NoticeWhat::RecycleFailed
    );
}

/// § 6.5 «Partly done»: «Try again» does the same action on what failed, without asking again.
#[test]
fn try_again_does_what_failed() {
    let (mut headless, window, ops, drive) = scanned();
    ops.fail("Users");
    ask_recycle(&mut headless, &window, &drive, &[USERS]);
    let api = window.global::<DeleteApi>();
    // Answered as the user does, so the confirmation closes: then «Try again» could be seen opening it again.
    headless.key(Key::Return);
    done(&mut headless);
    assert!(!api.get_shown());
    assert!(ops.recycled().is_empty());

    ops.heal("Users");
    api.invoke_retry_requested();
    done(&mut headless);
    assert!(!api.get_shown(), "nothing is asked again");
    assert_eq!(ops.recycled(), vec![at_root("Users")]);
    assert_eq!(size_of(&drive, ROOT), GIB, "only pagefile.sys is left");
}

/// § 6.14: «Show in File Explorer» on what failed that File Explorer cannot show keeps the action's notice, with its
/// «Try again», in place: no notice of the shell's takes it.
#[test]
fn show_in_explorer_failing_keeps_the_action_notice() {
    let (mut headless, window, ops, drive) = scanned();
    ops.fail("Users");
    ask_recycle(&mut headless, &window, &drive, &[USERS]);
    window.global::<DeleteApi>().invoke_answered(true);
    done(&mut headless);
    failing_shell(ShellError {
        cause: ShellCause::NotFound,
        os_code: 0,
    });
    window.global::<DeleteApi>().invoke_show_failed_requested();
    headless.settle();
    assert_eq!(
        window.global::<NoticeApi>().get_notice().what,
        NoticeWhat::RecycleFailed
    );
}

/// § 6.14: an item Windows deleted for good instead of recycling it is gone from the tree, said as not recycled, and not
/// kept selected.
#[test]
fn an_item_deleted_for_good_is_gone_and_said_so() {
    let (mut headless, window, ops, drive) = scanned();
    ops.fail_with("Users", FileError::NotRecycled);
    ask_recycle(&mut headless, &window, &drive, &[USERS]);
    window.global::<DeleteApi>().invoke_answered(true);
    done(&mut headless);
    assert_eq!(size_of(&drive, ROOT), GIB, "Users is gone");
    assert!(explore::selection(&drive).is_empty(), "nothing to keep");
    let failure = window
        .global::<DeleteApi>()
        .get_failures()
        .row_data(0)
        .expect("one failure");
    assert_eq!(failure.problem, ActionProblem::NotRecycled);
    assert_eq!(
        window.global::<NoticeApi>().get_notice().what,
        NoticeWhat::RecycleFailed
    );
}

/// § 6.4 point 1: an item too large for the Recycle Bin is left out and the title says nothing fits; the bin's limit is
/// read once for all the items.
#[test]
fn an_item_too_large_for_the_bin_is_left_out() {
    let (mut headless, window, ops, drive) = scanned();
    ops.limit_bin(GIB);
    ask_recycle(&mut headless, &window, &drive, &[USERS]);
    let api = window.global::<DeleteApi>();
    assert_eq!(api.get_too_large(), 1, "Users holds 2 GB");
    assert_eq!(api.get_block(), DeleteBlock::TooLarge);
    assert_eq!(api.get_too_large_names().as_str(), "Users");
    api.invoke_answered(true);
    done(&mut headless);
    assert!(ops.recycled().is_empty() && ops.deleted().is_empty());

    let files = show_files(&mut headless, &window, &drive, &[GIB; LISTED + 2]);
    let read_before = ops.limits_read.load(std::sync::atomic::Ordering::Relaxed);
    ask_recycle(&mut headless, &window, &drive, &files);
    assert_eq!(
        ops.limits_read.load(std::sync::atomic::Ordering::Relaxed) - read_before,
        1,
        "one read for the drive"
    );
}

/// § 6.4 points 1 and 2: «Delete these permanently…» closes the confirmation and opens the permanent one for the items
/// too large alone, «Cancel» its default: Enter there deletes nothing.
#[test]
fn enter_after_delete_these_permanently_cancels() {
    let (mut headless, window, ops, drive) = scanned();
    ops.limit_bin(GIB);
    ask_recycle(&mut headless, &window, &drive, &[USERS, PAGEFILE]);
    let api = window.global::<DeleteApi>();
    api.invoke_too_large_requested();
    assert!(!api.get_shown(), "the first confirmation closes");
    headless.wait(PAST_BASE);
    assert!(api.get_shown(), "and opens again");
    assert_eq!(api.get_kind(), DeleteKind::Permanent);
    assert_eq!(api.get_items().count, 1, "Users alone");

    headless.key(Key::Return);
    done(&mut headless);
    assert!(!api.get_shown(), "Enter closes it");
    assert!(ops.recycled().is_empty() && ops.deleted().is_empty());
}

/// § 4.9: a folder a file action works inside is left out of a delete, with its reason, until the action ends.
#[test]
fn a_folder_a_delete_works_inside_waits() {
    let (mut headless, window, ops, drive) = scanned();
    ops.gate.hold();
    ask_recycle(&mut headless, &window, &drive, &[PHOTO]);
    let api = window.global::<DeleteApi>();
    api.invoke_answered(true);
    headless.settle();

    file_actions::recycle(&window, &drive, vec![USERS]);
    assert!(api.get_shown());
    assert_eq!(api.get_busy(), 1);
    assert_eq!(api.get_block(), DeleteBlock::Busy);
    api.invoke_answered(true);
    ops.gate.open();
    done(&mut headless);
    assert_eq!(
        ops.recycled(),
        vec![at_root("Users").join("photo.jpg")],
        "Users was not touched"
    );
}

/// § 6.13: while a file action works on the drive, it is not scanned again and its deletes wait, with their reason.
#[test]
fn the_drive_is_not_scanned_again_during_a_delete() {
    let (mut headless, window, ops, drive) = scanned();
    let scan = explore::with_scan(&drive, |tree, _| tree.clone()).expect("a scan shown");
    ops.gate.hold();
    ask_recycle(&mut headless, &window, &drive, &[USERS]);
    window.global::<DeleteApi>().invoke_answered(true);
    headless.settle();
    // Another item selected: the deletes would otherwise act on it (Rescan has no handler yet).
    select(&mut headless, &window, &drive, &[PAGEFILE]);
    for command in [
        Command::ScanAgain,
        Command::Recycle,
        Command::DeletePermanently,
    ] {
        assert_eq!(
            commands::state(&window, command),
            CommandState {
                enabled: false,
                reason: CommandReason::FileActionRunning
            },
            "{command:?}"
        );
    }
    commands::run(&window, Command::ScanAgain);
    ops.gate.open();
    done(&mut headless);
    let shown = explore::with_scan(&drive, |tree, _| tree.clone()).expect("a scan shown");
    assert!(Arc::ptr_eq(&scan, &shown), "the same scan, edited");
    assert_eq!(size_of(&drive, ROOT), GIB);
    assert!(commands::state(&window, Command::ScanAgain).enabled);
}

/// § 6.13: while a file action runs, closing the window asks first.
#[test]
fn closing_asks_while_a_job_runs() {
    let (mut headless, window, ops, drive) = scanned();
    ops.gate.hold();
    ask_recycle(&mut headless, &window, &drive, &[USERS]);
    window.global::<DeleteApi>().invoke_answered(true);
    headless.settle();
    file_actions::close_requested(&window);
    assert!(window.global::<DeleteApi>().get_close_shown());
    ops.gate.open();
    done(&mut headless);
}

/// § 6.13: «Stop and close» ends the job after the item in hand, and the app's exit waits for that item: none after it
/// starts.
#[test]
fn stop_and_close_ends_the_job_after_its_item() {
    let (mut headless, window, ops, drive) = scanned();
    let files = show_files(&mut headless, &window, &drive, &[GIB; 3]);
    ops.gate.hold();
    ask_recycle(&mut headless, &window, &drive, &files);
    window.global::<DeleteApi>().invoke_answered(true);
    wait_until(&mut headless, || ops.gate.reached());

    window.global::<DeleteApi>().invoke_close_answered(true);
    ops.gate.open();
    file_actions::finish();
    assert!(!file_actions::running());
    assert_eq!(
        ops.recycled(),
        vec![at_root("file0.txt")],
        "the item in hand, none after it"
    );
}

/// § 6.13 «Stop»: a job stopped from its row in the status bar says «Stopping…», then ends after the item in hand.
#[test]
fn stop_in_the_status_bar_ends_the_job_after_its_item() {
    let (mut headless, window, ops, drive) = scanned();
    let files = show_files(&mut headless, &window, &drive, &[GIB; 3]);
    ops.gate.hold();
    ask_recycle(&mut headless, &window, &drive, &files);
    window.global::<DeleteApi>().invoke_answered(true);
    wait_until(&mut headless, || ops.gate.reached());

    let api = window.global::<OperationsApi>();
    let operations = api.get_operations();
    let id = operations.row_data(0).expect("the job's row").id;
    api.invoke_stop_requested(id);
    assert_eq!(
        operations.row_data(0).map(|row| row.state),
        Some(OperationState::Stopping)
    );
    ops.gate.open();
    done(&mut headless);
    assert_eq!(
        ops.recycled(),
        vec![at_root("file0.txt")],
        "the item in hand, none after it"
    );
    assert_eq!(operations.row_count(), 0, "the row goes with the job");
}

/// The edits wait while a reader holds the tree: the window never blocks on it, and the outcomes are taken once it is
/// free.
#[test]
fn the_edits_wait_for_a_reader_of_the_tree() {
    let (mut headless, window, ops, drive) = scanned();
    let scan = explore::with_scan(&drive, |tree, _| tree.clone()).expect("a scan shown");
    ask_recycle(&mut headless, &window, &drive, &[USERS]);
    {
        let reader = scan.read().expect("the tree");
        window.global::<DeleteApi>().invoke_answered(true);
        wait_until(&mut headless, || !ops.recycled().is_empty());
        headless.wait(PAST_BASE);
        assert!(file_actions::running(), "the outcome waits");
        assert_eq!(reader.size[ROOT as usize], 3 * GIB, "not edited yet");
    }
    done(&mut headless);
    assert_eq!(size_of(&drive, ROOT), GIB);
}

/// § 6.4 point 5: a link among the items is named in a neutral line.
#[test]
fn a_link_is_named_in_the_confirmation() {
    let (mut headless, window, _ops, drive) = scanned();
    let mut tree = empty();
    let root = add(&mut tree, "C:\\", 0, 0, true);
    let link = add(&mut tree, "Projects", root, 0, true);
    tree.attrs[link as usize] |= attr::REPARSE_POINT;
    tree.finish(root);
    explore::show(&window, &drive, Arc::new(RwLock::new(tree)), None);
    headless.settle();
    ask_recycle(&mut headless, &window, &drive, &[link]);
    let api = window.global::<DeleteApi>();
    assert_eq!(api.get_special(), DeleteSpecial::Link);
    assert_eq!(api.get_special_name().as_str(), "Projects");
}

/// #326 (UAT steps 2–3), § 6.4 point 3, rule 3: Del on C:'s Windows folder, a system place by where it is (its items
/// carry no system attribute), leaves it out until ticked, asks a second time once ticked, and «Cancel» there sends
/// nothing to the Recycle Bin.
#[cfg(windows)]
#[test]
fn the_windows_folder_is_asked_about_twice_and_cancel_deletes_nothing() {
    use support::scan::{WINDOWS, found_with_windows};
    let (mut headless, window, ops, drive) = support::file_ops::scanned_with(found_with_windows);
    ask_recycle(&mut headless, &window, &drive, &[WINDOWS]);
    let api = window.global::<DeleteApi>();
    assert_eq!(api.get_system(), 1, "Windows is a system item");
    assert_eq!(
        api.get_block(),
        DeleteBlock::System,
        "left out until ticked"
    );
    api.set_include_system(CheckboxState::Checked);
    api.invoke_include_toggled();
    api.invoke_answered(true);
    headless.settle();
    assert!(api.get_system_shown(), "the second question");
    api.invoke_system_answered(false);
    done(&mut headless);
    assert!(ops.recycled().is_empty(), "Cancel deletes nothing");
}
