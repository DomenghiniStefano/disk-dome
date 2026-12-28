//! The selected items' bar, menu and read-only verbs (`crates/ui/src/context_menu.rs`, `docs/screens.md` § 6.1, § 6.3,
//! § 6.5, § 2.1) in the main window over a fake C: (`support/scan.rs`): verbs of one item are disabled for several with
//! their reason, the status bar counts the selection with a nested item counted once, the menu asked for has the
//! several items' header, the list copied is a table in the order on screen, and Open asks before opening more than
//! 10 items. Every verb reaches a fake shell: no window opens and the session's clipboard is never touched.

#![cfg(feature = "kit")]

mod support;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, RwLock};

use diskdome_platform::clipboard::ClipEffect;
use diskdome_ui::commands::{self, Command, CommandState};
use diskdome_ui::context_menu::{self, Shell};
use diskdome_ui::explore;
use diskdome_ui::generated::{
    CommandReason, ExploreApi, ItemSource, MainWindow, MenuEntryKind, SelectionApi,
};
use diskdome_ui::table_cells::size_text;
use dome_ui_headless::Headless;
use dome_ui_headless::access::named;
use i_slint_backend_testing::AccessibleRole;
use slint::{ComponentHandle, Model};
use support::scan::{GIB, open_main, scan_to_the_end, tab};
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

/// What the fake shell was asked: the paths opened and the texts put on the clipboard.
#[derive(Default)]
struct Heard {
    opened: Vec<PathBuf>,
    texts: Vec<String>,
}

/// A shell that only writes down what it is asked.
fn fake_shell() -> Rc<RefCell<Heard>> {
    let heard = Rc::new(RefCell::new(Heard::default()));
    let opened = Rc::clone(&heard);
    let texts = Rc::clone(&heard);
    context_menu::use_shell(Shell {
        open: Box::new(move |path: &Path| {
            opened.borrow_mut().opened.push(path.to_path_buf());
            true
        }),
        show_in_explorer: Box::new(|_: &[PathBuf]| true),
        properties: Box::new(|_: &Path| true),
        open_terminal: Box::new(|_: &Path| true),
        set_text: Box::new(move |text: &str| {
            texts.borrow_mut().texts.push(text.to_owned());
            true
        }),
        set_files: Box::new(|_: &[PathBuf], _: ClipEffect| true),
    });
    heard
}

/// The main window with C: scanned to its end and shown, a fake shell, and C:'s name.
fn scanned() -> (Headless, MainWindow, Rc<RefCell<Heard>>, String) {
    let (mut headless, window, _walks) = open_main();
    scan_to_the_end(&mut headless, &window, 0);
    let heard = fake_shell();
    let drive = tab(&window, 0).name.to_string();
    (headless, window, heard, drive)
}

/// Selects `entries` in C:'s Explore, and lets the bar and the verbs' states follow.
fn select(headless: &mut Headless, window: &MainWindow, drive: &str, entries: &[u32]) {
    explore::select(window, drive, entries);
    headless.settle();
}

/// Shows on C: a scan of one file per size in `sizes` at its root, `file0.txt` and on, and returns them.
fn show_files(
    headless: &mut Headless,
    window: &MainWindow,
    drive: &str,
    sizes: &[u64],
) -> Vec<u32> {
    let mut tree = empty();
    let root = add(&mut tree, "C:\\", 0, 0, true);
    let files = sizes
        .iter()
        .enumerate()
        .map(|(at, &size)| add(&mut tree, &format!("file{at}.txt"), root, size, false))
        .collect();
    tree.finish(root);
    explore::show(window, drive, Arc::new(RwLock::new(tree)), None);
    headless.settle();
    files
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
