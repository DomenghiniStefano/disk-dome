//! The selected items' bar, menu and read-only verbs (`crates/ui/src/context_menu.rs`, `docs/screens.md` § 6.1, § 6.3,
//! § 6.5, § 2.1) in the main window over a fake C: (`support/scan.rs`): verbs of one item are disabled for several with
//! their reason, the status bar counts the selection with a nested item counted once, the bar counts a drive root's
//! `Recovery` as a system item, the menu asked for has the
//! several items' header, the list copied is a table in the order on screen, and Open asks before opening more than
//! 10 items; a verb Windows does not run says why in the notice and its details (§ 6.14). Every verb reaches a fake
//! shell: no window opens and the session's clipboard is never touched.

#![cfg(feature = "kit")]

mod support;

use std::cell::RefCell;
use std::rc::Rc;

use diskdome_core::Tree;
use diskdome_platform::shell::{ShellCause, ShellError};
use diskdome_ui::commands::{self, Command, CommandState};
use diskdome_ui::generated::{
    CommandReason, ExploreApi, ItemSource, MainWindow, MenuEntryKind, NoticeApi, NoticeWhat,
    NoticeWords, SelectionApi, ShellApi, ShellProblem, ShellVerb,
};
use diskdome_ui::notices;
use diskdome_ui::table_cells::size_text;
use dome_ui_headless::Headless;
use dome_ui_headless::access::named;
use i_slint_backend_testing::AccessibleRole;
use slint::{ComponentHandle, Model};
use support::scan::{GIB, open_main, open_main_with, scan_to_the_end, select, show_files, tab};
use support::shell::{Heard, failing_shell, fake_shell};
use support::tree::{add, empty};

/// The entries of the fake walk's tree (`support::scan::found`), in the order they were pushed.
const USERS: u32 = 1;
const PHOTO: u32 = 2;
const PAGEFILE: u32 = 3;

/// Files in the tree that Open asks about: one more than it opens without asking.
const MANY: usize = 11;

/// Where the test asks for the items' menu, in Explore's coordinates.
const MENU_X: f32 = 40.0;
const MENU_Y: f32 = 50.0;

/// The main window with C: scanned to its end and shown, a fake shell, and C:'s name.
fn scanned() -> (Headless, MainWindow, Rc<RefCell<Heard>>, String) {
    let (mut headless, window, _walks) = open_main();
    scan_to_the_end(&mut headless, &window, 0);
    let heard = fake_shell();
    let drive = tab(&window, 0).name.to_string();
    (headless, window, heard, drive)
}

/// § 6.1, § 6.13: with two items selected, a verb of one item is disabled and says why; a verb of several runs.
#[test]
fn a_verb_of_one_item_waits_for_one_item() {
    let (mut headless, window, _heard, drive) = scanned();
    select(&mut headless, &window, &drive, &[USERS, PAGEFILE]);
    for command in [
        Command::Properties,
        Command::OpenTerminal,
        Command::ZoomHere,
    ] {
        assert_eq!(
            commands::state(&window, command),
            CommandState {
                enabled: false,
                reason: CommandReason::OneAtATime
            },
            "{command:?}"
        );
    }
    assert!(
        commands::state(&window, Command::CopyPath).enabled,
        "Copy full path takes several items"
    );
    select(&mut headless, &window, &drive, &[USERS]);
    assert!(
        commands::state(&window, Command::Properties).enabled,
        "Properties of one item runs"
    );
}

/// § 2.1, § 6.1: the status bar counts the selection, its size counting a file inside a selected folder once.
#[test]
fn the_status_bar_counts_a_nested_item_once() {
    let (mut headless, window, _heard, drive) = scanned();
    select(&mut headless, &window, &drive, &[USERS, PHOTO, PAGEFILE]);
    // § 6.1's «2 selected · 349 GB · 1 already included»: the photo inside Users is neither an item nor added twice;
    // Users holds the 2 GiB photo, pagefile.sys is 1 GiB.
    let expected = format!(
        "2 selected · {} · 1 already included, counted once",
        size_text((3 * GIB) as f64)
    );
    assert!(
        !named(&window, &expected, AccessibleRole::Text).is_empty(),
        "the status bar says {expected:?}"
    );
}

/// A walk's tree of `root` holding only the drive root's `Recovery`, entry [`RECOVERY`].
fn with_recovery(root: &str) -> Tree {
    let mut tree = empty();
    let top = add(&mut tree, root, 0, 0, true);
    add(&mut tree, "Recovery", top, 0, true);
    tree.finish(top);
    tree
}

/// The drive root's `Recovery` in [`with_recovery`]'s tree.
const RECOVERY: u32 = 1;

/// § 6.1, § 6.4 point 3, rule 3: the bar counts a drive root's `Recovery` as a system item, as the delete asks twice
/// about it: Windows keeps it there by its place, not by its name or attributes.
#[test]
fn the_bar_counts_a_drive_roots_recovery_as_a_system_item() {
    let (mut headless, window, _walks) = open_main_with(with_recovery);
    scan_to_the_end(&mut headless, &window, 0);
    let drive = tab(&window, 0).name.to_string();
    select(&mut headless, &window, &drive, &[RECOVERY]);
    assert_eq!(window.global::<SelectionApi>().get_system(), 1);
}

/// § 6.1, § 6.3: the menu asked for on the table opens where it was asked, its header naming the items and their size.
#[test]
fn the_items_menu_opens_with_the_selections_header() {
    let (mut headless, window, _heard, drive) = scanned();
    select(&mut headless, &window, &drive, &[USERS, PAGEFILE]);
    let asked = window.global::<SelectionApi>().get_menu_requested();
    window
        .global::<ExploreApi>()
        .invoke_item_menu_requested(ItemSource::Table, MENU_X, MENU_Y);
    headless.settle();
    let api = window.global::<SelectionApi>();
    assert_eq!(
        api.get_menu_requested(),
        asked + 1,
        "the menu is asked to open"
    );
    assert_eq!((api.get_menu_x(), api.get_menu_y()), (MENU_X, MENU_Y));
    let header = api
        .get_menu_entries()
        .row_data(0)
        .expect("the menu's first line");
    assert_eq!(header.kind, MenuEntryKind::Section);
    assert_eq!(
        header.label,
        format!("2 items · {}", size_text((3 * GIB) as f64)).as_str()
    );
}

/// § 6.3: «Copy the selection as a list» is a header row, then one row per item in the order on screen.
#[test]
fn the_list_copied_follows_the_rows_on_screen() {
    let (mut headless, window, heard, drive) = scanned();
    // file0.txt comes first in the tree and second on screen, the table sorted by size.
    let files = show_files(&mut headless, &window, &drive, &[GIB, 2 * GIB]);
    select(&mut headless, &window, &drive, &files);
    commands::run(&window, Command::CopyList);
    headless.settle();
    let heard = heard.borrow();
    let list = heard.texts.last().expect("a text on the clipboard");
    let lines: Vec<&str> = list.split("\r\n").collect();
    assert_eq!(lines[0], "Name\tFolder\tSize\tBytes\tAllocated\tModified");
    assert!(lines[1].starts_with("file1.txt\t"), "{list:?}");
    assert!(lines[2].starts_with("file0.txt\t"), "{list:?}");
    assert_eq!(lines.len(), 3, "{list:?}");
}

/// § 6.5, decision 24: Open opens up to 10 items at once; above, it asks first, and opens them only on «Open».
#[test]
fn open_asks_before_opening_more_than_ten_items() {
    let (mut headless, window, heard, drive) = scanned();
    let files = show_files(&mut headless, &window, &drive, &[GIB; MANY]);

    select(&mut headless, &window, &drive, &files[..MANY - 1]);
    commands::run(&window, Command::Open);
    headless.settle();
    assert_eq!(
        heard.borrow().opened.len(),
        MANY - 1,
        "10 open without asking"
    );

    heard.borrow_mut().opened.clear();
    select(&mut headless, &window, &drive, &files);
    commands::run(&window, Command::Open);
    headless.settle();
    let api = window.global::<SelectionApi>();
    assert!(api.get_open_many_shown(), "it asks first");
    assert_eq!(api.get_open_many_count(), MANY as i32);
    assert!(
        heard.borrow().opened.is_empty(),
        "nothing opens before the answer"
    );

    api.invoke_open_many_answered(true);
    assert_eq!(heard.borrow().opened.len(), MANY, "«Open» opens every item");
}

/// Windows' own «no program is associated» error code, whatever its message says on this PC.
const NO_ASSOCIATION: u32 = 1155;

/// Windows' own «the operation was cancelled by the user» code.
const CANCELLED: u32 = 1223;

/// `command` run on `entry` alone with every verb of the shell failing with `error`.
fn run_failing(entry: u32, command: Command, error: ShellError) -> (Headless, MainWindow) {
    let (mut headless, window, _heard, drive) = scanned();
    failing_shell(error);
    select(&mut headless, &window, &drive, &[entry]);
    commands::run(&window, command);
    headless.settle();
    (headless, window)
}

/// § 6.14: an item Windows does not open is said in the notice: the verb's title, the cause and what to do; its «Show
/// details» shows Windows' own message.
#[test]
fn an_item_windows_does_not_open_says_why() {
    let error = ShellError {
        cause: ShellCause::NoProgram,
        os_code: NO_ASSOCIATION,
    };
    let (mut headless, window) = run_failing(PHOTO, Command::Open, error);

    let notice = notices::shown(&window);
    assert_eq!(notice.what, NoticeWhat::ShellFailed);
    assert_eq!(notice.verb, ShellVerb::Open);
    assert_eq!(
        window.global::<NoticeWords>().invoke_text(notice.clone()),
        "Error opening the file. No program is associated with this file type. Try choosing one in File Explorer."
    );
    window.global::<NoticeApi>().invoke_acted(notice);
    headless.settle();
    let api = window.global::<ShellApi>();
    assert!(api.get_details_shown(), "«Show details» opens the details");
    assert_eq!(api.get_message(), error.message().as_str());
}

/// § 6.14: a clipboard another program holds is said as «Copy full path»'s failure, with what to do; without Windows'
/// code there is no Windows message.
#[test]
fn a_busy_clipboard_says_the_path_was_not_copied() {
    let error = ShellError {
        cause: ShellCause::ClipboardBusy,
        os_code: 0,
    };
    let (_headless, window) = run_failing(USERS, Command::CopyPath, error);

    let notice = notices::shown(&window);
    assert_eq!(notice.what, NoticeWhat::ShellFailed);
    assert_eq!(notice.problem, ShellProblem::ClipboardBusy);
    assert_eq!(
        window.global::<NoticeWords>().invoke_text(notice),
        "Error copying the path. Clipboard in use by another program. Try again."
    );
    assert_eq!(window.global::<ShellApi>().get_message(), "");
}

/// § 6.14: an item gone is not File Explorer failing: Show in File Explorer says the item was not found.
#[test]
fn a_gone_item_is_not_file_explorer_failing() {
    let error = ShellError {
        cause: ShellCause::NotFound,
        os_code: 0,
    };
    let (_headless, window) = run_failing(PHOTO, Command::ShowInExplorer, error);

    let notice = notices::shown(&window);
    assert_eq!(notice.verb, ShellVerb::ShowInExplorer);
    assert_eq!(
        window.global::<NoticeWords>().invoke_text(notice),
        "Error showing the item. Item not found. Try scanning the drive again."
    );
}

/// A UAC prompt declined or Windows' own dialog cancelled is the user's choice: no notice.
#[test]
fn a_cancel_says_nothing() {
    let error = ShellError {
        cause: ShellCause::Cancelled,
        os_code: CANCELLED,
    };
    let (_headless, window) = run_failing(PHOTO, Command::Open, error);
    assert_ne!(notices::shown(&window).what, NoticeWhat::ShellFailed);
}

/// § 6.5: «Cancel» opens nothing.
#[test]
fn cancel_opens_nothing() {
    let (mut headless, window, heard, drive) = scanned();
    let files = show_files(&mut headless, &window, &drive, &[GIB; MANY]);
    select(&mut headless, &window, &drive, &files);
    commands::run(&window, Command::Open);
    headless.settle();
    window
        .global::<SelectionApi>()
        .invoke_open_many_answered(false);
    assert!(heard.borrow().opened.is_empty(), "nothing opened");
}

/// #327 (UAT steps 1–2), § 6.1, rule 3: C:'s Windows folder selected with another folder, the bar counts one system
/// item, by the same rule Del uses: Windows is a system place by where it is, not by its items' attributes.
#[cfg(windows)]
#[test]
fn the_bar_counts_the_windows_folder_selected_with_another_as_one_system_item() {
    use support::scan::{WINDOWS, WINDOWS_USERS, found_with_windows};
    let (mut headless, window, _ops, drive) = support::file_ops::scanned_with(found_with_windows);
    select(&mut headless, &window, &drive, &[WINDOWS, WINDOWS_USERS]);
    assert_eq!(window.global::<SelectionApi>().get_system(), 1);
}

/// #327 (UAT step 4), § 6.5, rule 3: F2 on C:'s Windows folder asks a second time before the rename, and «Cancel» there
/// renames nothing.
#[cfg(windows)]
#[test]
fn f2_on_the_windows_folder_asks_twice_and_cancel_renames_nothing() {
    use diskdome_ui::generated::{RenameApi, SystemApi, SystemAsk};
    use support::scan::{WINDOWS, WINDOWS_ROW, found_with_windows};
    let (mut headless, window, ops, drive) = support::file_ops::scanned_with(found_with_windows);
    select(&mut headless, &window, &drive, &[WINDOWS]);
    commands::run(&window, Command::Rename);
    headless.settle();
    window
        .global::<RenameApi>()
        .invoke_committed(WINDOWS_ROW, "Win".into());
    let system = window.global::<SystemApi>();
    assert!(system.get_shown(), "the second question");
    assert_eq!(system.get_ask(), SystemAsk::Rename);
    system.invoke_answered(false);
    support::file_ops::done(&mut headless);
    assert!(ops.renamed().is_empty(), "Cancel renames nothing");
}
