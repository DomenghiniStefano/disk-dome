//! The main window off screen (`crates/ui/ui/app.slint`, `src/main_window.rs`, `docs/screens.md` § 2.1, § 2.2), fed a
//! fake PC through the same functions as the real one: the local drives become tabs and the network drive waits in the
//! «+» menu; the recommended drive's tab is current, with one call to action whose hero asks Rust to scan that drive,
//! and every other drive in a row of its own; Start shows every drive as a card with one primary button; the toolbar's
//! Back is an icon button; the section bar shows only once a drive is scanned; a network drive opened from «+» gets a
//! closable tab and goes back when it closes; the window opens with the focus on the title bar's tabs, so Ctrl+Tab
//! works before any click; Tab goes from those tabs, a tab list «Drives and folders», to
//! «+», to the toolbar's «⋯» (the app menu, every entry there) and into the content, where Ctrl+Tab still chooses the
//! next tab, as it does from the section bar; the content fills the room between the bars at both window extremes, in
//! both themes and densities, and nothing is cut at the bottom. The window menu, asked for by Windows (Alt+Space, a
//! right click on the title bar), opens under the app mark or at the pointer with Windows' items, enabled as Windows
//! enables them in a restored and a maximised window, and its «Close» closes the window.
//!
//! The scans (`src/scan.rs`, § 2.2, § 6.17), over a fake walk the test drives instead of the real drive: «Scan C:»
//! shows the progress view with its percentage, what it does and its counters, the tab's ring and the status bar's
//! operation; a second «Scan» of the same drive starts nothing; «Stop» keeps what was read, shown in Explore under a
//! warning info bar whose «Resume» reads the drive again while the partial scan stays; a walk that ends shows the
//! section bar and «scanned today at …» in the status bar; a walk that cannot start brings the call to action back
//! under a danger info bar; a walk read to its end saves the drive's summary, a stopped one none (§ 4.8, recorded by the
//! test, never written). In the drive's-index mode, over a fake index read (never a UAC prompt), an NTFS drive's
//! index is read and an exFAT drive walked; a stopped index read says nothing, a declined prompt or a missing scanner
//! offers «Scan folder by folder», a drive not NTFS after all is walked; «Change» shows the three modes and the one
//! chosen applies to the next scan, the index only when the app runs from a protected folder; there the bar about
//! folders a walk could not read says how to count them and «Scan with the index» reads the drive's index, elsewhere it
//! says only an administrator can read them.
//!
//! `DISKDOME_KIT_SHOTS=<folder>` also saves Start, the call to action and the progress view at 960 × 600 and
//! 1920 × 1080, dark and light, normal and compact, for a look.

#![cfg(feature = "kit")]

mod support;

use std::cell::RefCell;
use std::path::{MAIN_SEPARATOR, Path};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use diskdome_core::{ScanProgress, Summary, Tree};
use diskdome_platform::VolumeSpace;
use diskdome_platform::clock::local_offset_seconds;
use diskdome_platform::elevated::{ElevatedError, Owner};
use diskdome_platform::titlebar::{Event, MenuPlace};
use diskdome_platform::volumes::{Volume, VolumeKind};
use diskdome_scan_fs::{FolderScan, ScanError};
use diskdome_ui::generated::{
    Drive, DriveScanState, DrivesApi, ExploreApi, MainWindow, OperationKind, OperationsApi,
    ScanApi, ScanLook, ScanMode, ScanNotice, ScanView, Size, TableGesture, TableRow, Theme,
    ThemeMode,
};
use diskdome_ui::{main_window, scan, scan_time};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{named, only, press_button};
use dome_ui_headless::pixels::rgba;
use dome_ui_headless::waits::PAST_BASE;
use i_slint_backend_testing::{AccessibleRole, ElementHandle, ElementQuery};
use slint::platform::Key;
use slint::{ComponentHandle, Model};
use support::table::cell_text;
use support::tree::{add, empty};

/// The window's smallest and a large size (§ 2.1: 1280 × 800 at first, never under 960 × 600).
const SMALL: (u32, u32) = (960, 600);
const LARGE: (u32, u32) = (1920, 1080);
/// Into a button from its start, past its rounded corner and before its icon or text: its fill.
const FILL_DX: f32 = 2.0;

/// `table_cells::GIB` as a volume's `u64` bytes.
const GIB: u64 = diskdome_ui::table_cells::GIB as u64;

/// A content screen as the test finds it: its tab, its title (the empty state's accessible name), the label of its
/// lowest control, and the name of its shots.
struct Screen {
    current: i32,
    title: &'static str,
    last: &'static str,
    shot: &'static str,
}

/// Start ends with the scan mode's «Change» (named for a screen reader), the call with «Scan a folder…».
const START: Screen = Screen {
    current: 0,
    title: "What do you want to analyze?",
    last: "Change the scan mode",
    shot: "start",
};
const CALL_ON_C: Screen = Screen {
    current: 1,
    title: "Find out what takes up space on C:",
    last: "Scan a folder…",
    shot: "call",
};
/// The same in Italian, longer.
const START_IT: Screen = Screen {
    current: 0,
    title: "Cosa vuoi analizzare?",
    last: "Cambia la modalità di analisi",
    shot: "start-it",
};
const CALL_ON_C_IT: Screen = Screen {
    current: 1,
    title: "Scopri cosa occupa spazio su C:",
    last: "Analizza una cartella…",
    shot: "call-it",
};

fn volume(
    kind: VolumeKind,
    name: &str,
    label: &str,
    file_system: &str,
    used: u64,
    total: u64,
) -> Volume {
    Volume {
        kind,
        name: name.to_owned(),
        label: label.to_owned(),
        file_system: file_system.to_owned(),
        space: Some(VolumeSpace {
            capacity: total * GIB,
            free: (total - used) * GIB,
            free_to_user: (total - used) * GIB,
        }),
        system: name == "C:",
    }
}

/// A PC with the system drive half full, a data drive, a USB stick and a network drive.
fn this_pc() -> Vec<Volume> {
    vec![
        volume(VolumeKind::Fixed, "C:", "Windows", "NTFS", 476, 953),
        volume(VolumeKind::Fixed, "D:", "Dati", "NTFS", 1210, 1863),
        volume(VolumeKind::Removable, "E:", "USB", "exFAT", 12, 58),
        volume(VolumeKind::Network, "Z:", "foto", "NTFS", 2900, 3725),
    ]
}

/// The prefix of this test's shots (`Headless::save_shot`).
const SHOTS: &str = "main-window";

/// The menu button named `label`: a `MenuButton`'s root and its inner button both carry the name, and only the root
/// says it opens a menu.
fn menu_button(window: &MainWindow, label: &str) -> ElementHandle {
    ElementQuery::from_root(window)
        .match_accessible_role(AccessibleRole::Button)
        .match_accessible_label(label)
        .match_predicate(|button| button.accessible_expandable() == Some(true))
        .find_first()
        .unwrap_or_else(|| panic!("a menu button «{label}»"))
}

/// Where the keyboard focus is, told by what a key does there.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stop {
    /// → chooses the next tab.
    Tabs,
    /// ↓ opens «+».
    Picker,
    /// ↓ opens the app menu, which holds every entry of § 6.19: Help and Report a problem run, the others wait for
    /// their cards.
    AppMenu,
    /// Space on Start's first card asks to scan.
    Content,
    Unknown,
}

/// More Tabs than the stops before the content: a `MenuButton` may take two (its key scope and its button).
const TAB_LIMIT: usize = 8;

/// The app menu's entries (§ 6.19), and whether each runs already (`src/commands.rs`).
const APP_MENU: [(&str, bool); 7] = [
    ("Export…", false),
    ("Command palette", false),
    ("Keyboard shortcuts", false),
    ("Settings", false),
    ("Help", true),
    ("Report a problem", true),
    ("About DiskDome", false),
];

/// Which stop holds the focus on Start, leaving the window as it was (Start current, menus closed).
fn probe(headless: &mut Headless, window: &MainWindow, scans: &RefCell<Vec<String>>) -> Stop {
    let api = window.global::<DrivesApi>();
    headless.press_key(Key::RightArrow);
    headless.settle();
    if api.get_current_index() != 0 {
        headless.press_key(Key::LeftArrow);
        headless.wait(PAST_BASE);
        return Stop::Tabs;
    }
    headless.press_key(Key::DownArrow);
    headless.wait(PAST_BASE);
    let picker = menu_button(window, "Open a drive or folder").accessible_expanded() == Some(true);
    let app_menu = menu_button(window, "More").accessible_expanded() == Some(true);
    if app_menu {
        for (entry, runs) in APP_MENU {
            let rows = named(window, entry, AccessibleRole::ListItem);
            assert_eq!(rows.len(), 1, "the app menu holds «{entry}»");
            assert_eq!(
                rows[0].accessible_enabled(),
                Some(runs),
                "«{entry}» runs only once its handler exists"
            );
        }
    }
    if picker || app_menu {
        headless.press_key(Key::Escape);
        headless.wait(PAST_BASE);
        return if picker { Stop::Picker } else { Stop::AppMenu };
    }
    let asked = scans.borrow().len();
    headless.press_key(Key::Space);
    headless.settle();
    if scans.borrow().len() > asked {
        Stop::Content
    } else {
        Stop::Unknown
    }
}

fn centre(element: &ElementHandle) -> (f32, f32) {
    let at = element.absolute_position();
    let size = element.size();
    (at.x + size.width / 2.0, at.y + size.height / 2.0)
}

/// A button filled with the accent, at rest or under the pointer: the screen's primary one.
/// A card's action, named with its drive («Scan D:»).
fn card_action(window: &MainWindow, label: &str) -> ElementHandle {
    named(window, label, AccessibleRole::Button)
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("a card's action named «{label}»"))
}

fn is_primary(headless: &Headless, window: &MainWindow, button: &ElementHandle) -> bool {
    let at = button.absolute_position();
    let size = button.size();
    let fill = headless.pixel(
        (at.x + FILL_DX) as usize,
        (at.y + size.height / 2.0) as usize,
    );
    let theme = window.global::<Theme>();
    [
        theme.get_accent(),
        theme.get_accent_hover(),
        theme.get_accent_pressed(),
    ]
    .into_iter()
    .any(|accent| fill == rgba(accent))
}

/// The screen takes the whole room between the toolbar and the status bar, and its lowest control is not cut at the
/// bottom.
fn check_fills(window: &MainWindow, screen: &Screen, (width, height): (u32, u32), shot: &str) {
    let size = window.global::<Size>();
    let content = only(window, screen.title, AccessibleRole::Groupbox);
    let top = content.absolute_position().y;
    let bottom = top + content.size().height;
    assert_eq!(
        top,
        size.get_titlebar() + size.get_toolbar(),
        "{shot}: the content starts under the toolbar"
    );
    assert_eq!(
        bottom,
        height as f32 - size.get_statusbar(),
        "{shot}: the content reaches the status bar"
    );
    assert_eq!(
        content.size().width,
        width as f32,
        "{shot}: the content is as wide as the window"
    );
    let last = only(window, screen.last, AccessibleRole::Button);
    assert!(
        last.absolute_position().y + last.size().height <= bottom,
        "{shot}: «{}» is not cut",
        screen.last
    );
}

/// The screen at both extremes, in both themes and densities: it fills the room and nothing is cut.
fn check_every_look(headless: &mut Headless, window: &MainWindow, screens: &[Screen]) {
    for (mode, compact, look) in [
        (ThemeMode::Dark, false, "dark-normal"),
        (ThemeMode::Light, false, "light-normal"),
        (ThemeMode::Dark, true, "dark-compact"),
        (ThemeMode::Light, true, "light-compact"),
    ] {
        window.global::<Theme>().set_mode(mode);
        window.global::<Size>().set_compact(compact);
        for extreme in [SMALL, LARGE] {
            headless.resize(extreme.0, extreme.1);
            // The same size as before draws nothing new into the new buffer.
            headless.request_redraw();
            for screen in screens {
                window
                    .global::<DrivesApi>()
                    .set_current_index(screen.current);
                headless.wait(PAST_BASE);
                let shot = format!("{}-{look}-{}x{}", screen.shot, extreme.0, extreme.1);
                check_fills(window, screen, extreme, &shot);
                headless.save_shot(SHOTS, &shot);
            }
        }
    }
}

/// The main window over `this_pc()`, shown in English, and the drives its «Scan» buttons asked to scan.
fn open() -> (Headless, MainWindow, Rc<RefCell<Vec<String>>>) {
    let mut headless = Headless::install(SMALL.0, SMALL.1).expect("the headless platform");
    let window = MainWindow::new().expect("the main window");
    slint::select_bundled_translation("en").expect("English is the source");
    main_window::install(&window);
    let scans: Rc<RefCell<Vec<String>>> = Rc::default();
    let heard = scans.clone();
    // The real answer only logs: the test listens in its place.
    window
        .global::<DrivesApi>()
        .on_scan_requested(move |drive| heard.borrow_mut().push(drive.name.to_string()));
    main_window::show_volumes(&window, &this_pc());
    window.show().expect("shown");
    headless.wait(PAST_BASE);
    (headless, window, scans)
}

/// The drives' names, in order.
fn names(model: slint::ModelRc<Drive>) -> Vec<String> {
    model.iter().map(|drive| drive.name.to_string()).collect()
}

/// The Start tab chosen.
fn show_start(headless: &mut Headless, window: &MainWindow) {
    window.global::<DrivesApi>().set_current_index(0);
    headless.wait(PAST_BASE);
}

#[test]
fn local_drives_are_tabs_the_network_drive_waits_in_the_picker_and_c_is_current() {
    let (_headless, window, _scans) = open();
    let api = window.global::<DrivesApi>();
    assert_eq!(names(api.get_tabs()), ["C:", "D:", "E:"]);
    assert_eq!(names(api.get_picker_drives()), ["Z:"]);
    assert_eq!(api.get_recommended(), "C:");
    assert_eq!(api.get_current_index(), 1, "C:'s tab");
}

/// C: not scanned yet: one call to action.
#[test]
fn the_call_to_actions_hero_is_the_only_primary_button() {
    let (headless, window, _scans) = open();
    let hero = only(&window, "Scan C:", AccessibleRole::Button);
    assert!(is_primary(&headless, &window, &hero), "the hero is primary");
    for other in ["Scan D:", "Scan E:", "Scan Z:"] {
        assert!(
            !is_primary(
                &headless,
                &window,
                &only(&window, other, AccessibleRole::Button)
            ),
            "{other} is not primary"
        );
    }
}

#[test]
fn each_scan_of_the_call_to_action_asks_for_its_own_drive() {
    let (mut headless, window, scans) = open();
    let (x, y) = centre(&only(&window, "Scan C:", AccessibleRole::Button));
    headless.click(x, y);
    headless.settle();
    let (x, y) = centre(&only(&window, "Scan Z:", AccessibleRole::Button));
    headless.click(x, y);
    headless.settle();
    assert_eq!(
        *scans.borrow(),
        ["C:", "Z:"],
        "each «Scan» asks for its own drive"
    );
}

#[test]
fn the_call_to_action_fills_the_room_between_the_bars() {
    let (_headless, window, _scans) = open();
    check_fills(&window, &CALL_ON_C, SMALL, "call");
}

#[test]
fn the_section_bar_shows_only_once_the_drive_is_scanned() {
    let (mut headless, window, _scans) = open();
    let api = window.global::<DrivesApi>();
    assert!(
        named(&window, "Sections", AccessibleRole::TabList).is_empty(),
        "no section bar before a scan"
    );
    let c = api.get_tabs().row_data(0).expect("C:");
    api.get_tabs().set_row_data(
        0,
        Drive {
            state: DriveScanState::Scanned,
            ..c
        },
    );
    headless.settle();
    assert!(
        !named(&window, "Sections", AccessibleRole::TabList).is_empty(),
        "the section bar once scanned"
    );
}

#[test]
fn start_shows_every_drive_as_a_card_with_only_cs_action_primary() {
    let (mut headless, window, _scans) = open();
    show_start(&mut headless, &window);
    for card in ["Windows (C:)", "Dati (D:)", "USB (E:)", "foto (Z:)"] {
        assert_eq!(
            named(&window, card, AccessibleRole::Groupbox).len(),
            1,
            "{card}'s card"
        );
    }
    let primary: Vec<bool> = ["Scan C:", "Scan D:", "Scan E:", "Scan Z:"]
        .iter()
        .map(|label| is_primary(&headless, &window, &card_action(&window, label)))
        .collect();
    assert_eq!(
        primary,
        [true, false, false, false],
        "only C:'s card holds the primary button"
    );
}

#[test]
fn a_cards_scan_asks_for_its_drive() {
    let (mut headless, window, scans) = open();
    show_start(&mut headless, &window);
    let (x, y) = centre(&card_action(&window, "Scan D:"));
    headless.click(x, y);
    headless.settle();
    assert_eq!(
        scans.borrow().last().map(String::as_str),
        Some("D:"),
        "a card asks for its drive"
    );
}

#[test]
fn start_fills_the_room_between_the_bars() {
    let (mut headless, window, _scans) = open();
    show_start(&mut headless, &window);
    check_fills(&window, &START, SMALL, "start");
}

#[test]
fn a_network_drive_from_the_picker_gets_a_closable_tab_and_goes_back_when_closed() {
    let (mut headless, window, _scans) = open();
    let api = window.global::<DrivesApi>();
    api.invoke_drive_chosen(0);
    headless.settle();
    assert_eq!(names(api.get_tabs()), ["C:", "D:", "E:", "Z:"]);
    assert!(
        api.get_tabs().row_data(3).expect("Z:").closable,
        "a network tab closes"
    );
    assert_eq!(api.get_picker_drives().row_count(), 0, "«+» holds no drive");
    assert_eq!(api.get_current_index(), 4);
    api.invoke_close_requested(4);
    headless.settle();
    assert_eq!(names(api.get_tabs()), ["C:", "D:", "E:"]);
    assert_eq!(names(api.get_picker_drives()), ["Z:"]);
    assert!(!api.get_picker_drives().row_data(0).expect("Z:").closable);
    assert_eq!(api.get_current_index(), 3, "the tab before it");
}

#[test]
fn a_drives_tab_never_closes() {
    let (_headless, window, _scans) = open();
    let api = window.global::<DrivesApi>();
    api.invoke_close_requested(1);
    assert_eq!(
        names(api.get_tabs()),
        ["C:", "D:", "E:"],
        "a drive's tab never closes"
    );
}

/// From Start: the title bar's tabs, which hold the focus as the window opens, then «+», the toolbar's «⋯» (the app
/// menu, every entry there and waiting for its card), then the content, C:'s card first.
#[test]
fn tab_goes_from_the_tabs_to_the_picker_the_app_menu_and_the_content() {
    let (mut headless, window, scans) = open();
    show_start(&mut headless, &window);
    let mut order = vec![probe(&mut headless, &window, &scans)];
    for _ in 0..TAB_LIMIT {
        headless.press_key(Key::Tab);
        headless.settle();
        let stop = probe(&mut headless, &window, &scans);
        if order.last() != Some(&stop) {
            order.push(stop);
        }
        if stop == Stop::Content {
            break;
        }
    }
    assert_eq!(
        order,
        [Stop::Tabs, Stop::Picker, Stop::AppMenu, Stop::Content]
    );
    assert_eq!(
        scans.borrow().last().map(String::as_str),
        Some("C:"),
        "the content starts at C:'s card"
    );
}

/// #233: the window opens with the focus on its drive tabs (§ 6.2's first stop), so Ctrl+Tab chooses the next tab before
/// any click: from C:'s tab, D:'s.
#[test]
fn at_launch_ctrl_tab_chooses_the_next_tab_with_no_click() {
    let (mut headless, window, _scans) = open();
    let api = window.global::<DrivesApi>();
    assert_eq!(api.get_current_index(), 1, "C:'s tab, recommended");
    headless.press_key_with(Key::Control, Key::Tab);
    headless.wait(PAST_BASE);
    assert_eq!(api.get_current_index(), 2, "D:'s tab");
}

/// The drive tabs' keys work from the whole window: Ctrl+Tab on Start's first card chooses C:'s tab.
#[test]
fn ctrl_tab_from_the_content_chooses_the_next_tab() {
    let (mut headless, window, scans) = open();
    show_start(&mut headless, &window);
    for _ in 0..TAB_LIMIT {
        headless.press_key(Key::Tab);
        headless.settle();
        if probe(&mut headless, &window, &scans) == Stop::Content {
            break;
        }
    }
    assert_eq!(
        scans.borrow().last().map(String::as_str),
        Some("C:"),
        "the focus is on C:'s card"
    );
    headless.press_key_with(Key::Control, Key::Tab);
    headless.wait(PAST_BASE);
    assert_eq!(window.global::<DrivesApi>().get_current_index(), 1);
}

/// § 6.2 gives Ctrl+Tab to the drive tabs, so the section bar leaves it to them even with the focus: from C:'s
/// Overview, it chooses D:'s tab (scanned too, so the bar stays) and the section stays Overview.
#[test]
fn ctrl_tab_from_the_section_bar_chooses_the_next_drive_tab() {
    let (mut headless, window, _scans) = open();
    let api = window.global::<DrivesApi>();
    for row in 0..2 {
        let drive = api.get_tabs().row_data(row).expect("C: and D:");
        api.get_tabs().set_row_data(
            row,
            Drive {
                state: DriveScanState::Scanned,
                ..drive
            },
        );
    }
    headless.settle();
    let (x, y) = centre(&only(&window, "Overview", AccessibleRole::Tab));
    headless.click(x, y);
    headless.settle();
    headless.press_key_with(Key::Control, Key::Tab);
    headless.wait(PAST_BASE);
    assert_eq!(api.get_current_index(), 2, "D:'s tab");
    assert_eq!(
        only(&window, "Overview", AccessibleRole::Tab).accessible_item_selected(),
        Some(true),
        "the section stays Overview"
    );
}

/// § 2.1 draws Back as an icon button, like Settings: square, its word only for screen readers and its tooltip.
#[test]
fn back_is_an_icon_button() {
    let (_headless, window, _scans) = open();
    let back = named(&window, "Back", AccessibleRole::Button);
    assert!(!back.is_empty(), "a button named «Back»");
    for button in back {
        let size = button.size();
        assert_eq!(
            size.width, size.height,
            "Back is square: no word beside its arrow"
        );
    }
}

#[test]
fn a_screen_reader_hears_the_drive_tabs_named() {
    let (_headless, window, _scans) = open();
    assert!(!named(&window, "Drives and folders", AccessibleRole::TabList).is_empty());
}

/// Both extremes, both themes, both densities.
#[test]
fn both_screens_fill_the_window_in_every_look() {
    let (mut headless, window, _scans) = open();
    check_every_look(&mut headless, &window, &[START, CALL_ON_C]);
}

/// Italian words are longer.
#[test]
fn in_italian_both_screens_fill_the_window_in_every_look() {
    let (mut headless, window, _scans) = open();
    slint::select_bundled_translation("it").expect("Italian is bundled");
    check_every_look(&mut headless, &window, &[START_IT, CALL_ON_C_IT]);
    assert_eq!(
        named(&window, "Analizza C:", AccessibleRole::Button).len(),
        1,
        "the hero in Italian"
    );
    slint::select_bundled_translation("en").expect("English is the source");
}

/// C:'s first scan: the progress view, which ends with «Stop».
const PROGRESS_ON_C: Screen = Screen {
    current: 1,
    title: "Analysis of Windows (C:)",
    last: "Stop the analysis of C:",
    shot: "progress",
};

/// What the fake walk counts at once: half of C:'s 476 GB used, so the percentage reads «50.0%».
const FILES: u64 = 1_234_567;
const FOLDERS: u64 = 4_321;
const HALF_OF_C: u64 = 238 * GIB;
/// The folders a stopped fake walk could not list.
const UNREADABLE: u64 = 3;
/// § 6.14 «Folders not readable» for them: where the drive's index can be read, and where it cannot.
const UNREADABLE_WITH_INDEX: &str = "3 folders protected by Windows weren't read, so their space is missing from the \
    totals. To count them all, scan with the drive's index: Windows will ask for your permission.";
const UNREADABLE_WITHOUT_INDEX: &str = "3 folders protected by Windows weren't read, so their space is missing from \
    the totals. Some system folders can be read only as administrator.";
/// That bar's action where the index can be read.
const SCAN_WITH_INDEX: &str = "Scan with the index";
/// How often the fake walk looks for the test's word or a stop, in real time.
const STOP_CHECK: Duration = Duration::from_millis(5);
/// The most real time a walk takes to return once told to: far more than it needs.
const RETURN_LIMIT: Duration = Duration::from_secs(10);
/// The most polls a walk's end takes to reach the window once it returned: it is sent at once, one poll takes it.
const POLL_LIMIT: usize = 20;

/// What a fake scan returns when the test says so: a fake walk fails with a `ScanError`, a fake index read with an
/// `ElevatedError`.
enum Outcome<E> {
    Done,
    Fail(E),
}

/// A summary the window saved, as the test's save records it: the drive's root and the size of the summary's root.
type Saved = (String, u64);

/// The test's side of a fake scan: its word to the scan, the scan's word that it returned, how many scans ran, and
/// the summaries the window saved (shared by the walk and the index read of one window).
struct Fake<E> {
    outcomes: Sender<Outcome<E>>,
    returned: Receiver<()>,
    runs: Arc<AtomicUsize>,
    saved: Arc<Mutex<Vec<Saved>>>,
}

type FakeWalk = Fake<ScanError>;
type FakeIndex = Fake<ElevatedError>;

impl<E> Fake<E> {
    /// Lets the running scan return `outcome`, and waits until it has.
    fn finish(&self, outcome: Outcome<E>) {
        if self.outcomes.send(outcome).is_err() {
            panic!("the scan listens");
        }
        self.returned();
    }

    /// Waits until the running scan has returned (after a stop).
    fn returned(&self) {
        self.returned
            .recv_timeout(RETURN_LIMIT)
            .expect("the scan returns");
    }

    fn runs(&self) -> usize {
        self.runs.load(Ordering::SeqCst)
    }

    fn saved(&self) -> Vec<Saved> {
        self.saved.lock().expect("the saves' record").clone()
    }
}

/// The scan's side of a fake: the test's word, the channel saying it returned, and the count of runs.
struct Heard<E> {
    outcomes: Mutex<Receiver<Outcome<E>>>,
    said: Sender<()>,
    runs: Arc<AtomicUsize>,
}

impl<E> Heard<E> {
    /// Counts a run that starts; its number, from 1.
    fn start(&self) -> u64 {
        self.runs.fetch_add(1, Ordering::SeqCst) as u64 + 1
    }

    /// Waits for the test's word; `None` once the scan is asked to stop, or the test ended with it running.
    fn wait(&self, progress: &ScanProgress) -> Option<Outcome<E>> {
        loop {
            if progress.stop_requested() {
                return None;
            }
            match self
                .outcomes
                .lock()
                .expect("one scan at a time")
                .recv_timeout(STOP_CHECK)
            {
                Ok(outcome) => return Some(outcome),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return None,
            }
        }
    }

    /// Says the scan returned; the test may have ended already, and nobody listens then.
    fn returned(&self) {
        self.said.send(()).ok();
    }
}

/// A fake scan's two sides.
fn fake<E>() -> (Heard<E>, Fake<E>) {
    let (outcomes, heard) = channel();
    let (said, returned) = channel();
    let runs = Arc::new(AtomicUsize::new(0));
    (
        Heard {
            outcomes: Mutex::new(heard),
            said,
            runs: runs.clone(),
        },
        Fake {
            outcomes,
            returned,
            runs,
            saved: Arc::default(),
        },
    )
}

/// A tree of the drive's root (`root`, «C:\») and one file of `size`, finished as a walk leaves it.
fn small_tree(root: &str, size: u64) -> Tree {
    let mut tree = empty();
    let top = add(&mut tree, root, 0, 0, true);
    add(&mut tree, "pagefile.sys", top, size, false);
    tree.finish(top);
    tree
}

/// A walk that counts `FILES`, `FOLDERS` and `HALF_OF_C` at once, then waits for the test's word or a stop: a stop
/// returns what was read, with three folders it could not list.
fn fake_walk() -> (scan::Walk, FakeWalk) {
    let (heard, fake) = fake();
    let walk: scan::Walk = Arc::new(move |root: &Path, progress: &ScanProgress| {
        // Each walk finds the file a GB larger, so a rescan gives a tree of its own.
        let walk = heard.start();
        progress.add(FILES, FOLDERS, HALF_OF_C);
        let stopped = FolderScan {
            tree: small_tree(&root.display().to_string(), walk * GIB),
            stopped: true,
            unreadable: UNREADABLE,
        };
        let result = match heard.wait(progress) {
            Some(Outcome::Done) => Ok(FolderScan {
                stopped: false,
                unreadable: 0,
                ..stopped
            }),
            Some(Outcome::Fail(error)) => Err(error),
            None => Ok(stopped),
        };
        heard.returned();
        result
    });
    (walk, fake)
}

/// The records of C:'s fake index: the fake reads half of them at once, so the percentage reads «50.0%».
const C_RECORDS: u64 = 1_000;

/// An index read that counts as the fake walk does and reads half of `C_RECORDS` at once, then waits for the test's
/// word or a stop: an index read is all or nothing, so a stop returns `Stopped`. Never a UAC prompt.
fn fake_index() -> (scan::IndexScan, FakeIndex) {
    let (heard, fake) = fake();
    let index: scan::IndexScan = Arc::new(
        move |letter: char, owner: Option<Owner>, progress: &ScanProgress| {
            heard.start();
            assert_eq!(owner, None, "off screen, no window owns a prompt");
            progress.expect_records(C_RECORDS);
            progress.read_records(C_RECORDS / 2);
            progress.add(FILES, FOLDERS, HALF_OF_C);
            let result = match heard.wait(progress) {
                Some(Outcome::Done) => Ok(small_tree(&format!("{letter}:\\"), GIB)),
                Some(Outcome::Fail(error)) => Err(error),
                None => Err(ElevatedError::Stopped),
            };
            heard.returned();
            result
        },
    );
    (index, fake)
}

/// The main window over `this_pc()` in English, its scans reading with a fake walk and a fake index read; the drive's
/// index is offered (and chosen at launch) when `index_offered`.
fn open_with(index_offered: bool) -> (Headless, MainWindow, FakeWalk, FakeIndex) {
    let mut headless = Headless::install(SMALL.0, SMALL.1).expect("the headless platform");
    let window = MainWindow::new().expect("the main window");
    slint::select_bundled_translation("en").expect("English is the source");
    let (walk, walks) = fake_walk();
    let (index, mut reads) = fake_index();
    reads.saved = walks.saved.clone();
    // Recorded, never written: a test does not touch the user's local data.
    let saved = walks.saved.clone();
    let save: scan::Save = Arc::new(move |root: &Path, summary: &Summary| {
        let size = summary.folders.first().map_or(0, |top| top.totals.size);
        saved
            .lock()
            .expect("the saves' record")
            .push((root.display().to_string(), size));
    });
    main_window::install_with(
        &window,
        scan::Engines {
            walk,
            index,
            index_offered,
            save,
        },
    );
    main_window::show_volumes(&window, &this_pc());
    window.show().expect("shown");
    headless.wait(PAST_BASE);
    (headless, window, walks, reads)
}

/// The main window over `this_pc()` in English, run from a folder the user can write: its scans walk the folders.
fn open_scanning() -> (Headless, MainWindow, FakeWalk) {
    let (headless, window, walks, _reads) = open_with(false);
    (headless, window, walks)
}

/// The main window with C:'s first scan running and its counters read once.
fn scanning_c() -> (Headless, MainWindow, FakeWalk) {
    let (mut headless, window, fake) = open_scanning();
    let (x, y) = centre(&only(&window, "Scan C:", AccessibleRole::Button));
    headless.click(x, y);
    // The fake walk counts at once, but on a loaded machine its thread may start after the first poll.
    poll_until(&mut headless, || {
        !named(&window, "50.0%", AccessibleRole::Text).is_empty()
    });
    (headless, window, fake)
}

/// C:'s row in the tabs.
fn tab_c(window: &MainWindow) -> Drive {
    window
        .global::<DrivesApi>()
        .get_tabs()
        .row_data(0)
        .expect("C:")
}

/// Polls until `done` holds, at most `POLL_LIMIT` times.
fn poll_until(headless: &mut Headless, done: impl Fn() -> bool) {
    for _ in 0..POLL_LIMIT {
        if done() {
            return;
        }
        headless.wait(scan::POLL);
    }
    assert!(done(), "it happened within {POLL_LIMIT} polls");
}

/// Whether one element of `role` is named `label`.
fn shows(window: &MainWindow, label: &str, role: AccessibleRole) -> bool {
    named(window, label, role).len() == 1
}

/// Whether a text `label` lies inside `area` (the status bar shows the percentage too).
fn text_in(window: &MainWindow, label: &str, area: &ElementHandle) -> bool {
    let (top_left, size) = (area.absolute_position(), area.size());
    named(window, label, AccessibleRole::Text)
        .iter()
        .any(|text| {
            let (x, y) = centre(text);
            (top_left.x..top_left.x + size.width).contains(&x)
                && (top_left.y..top_left.y + size.height).contains(&y)
        })
}

#[test]
fn scanning_shows_the_progress_view_with_its_percentage_and_counters() {
    let (_headless, window, _fake) = scanning_c();
    let view = only(&window, PROGRESS_ON_C.title, AccessibleRole::Groupbox);
    for figure in ["50.0%", "1,234,567", "4,321", "238 GB"] {
        assert!(text_in(&window, figure, &view), "{figure} in the view");
    }
    assert!(
        named(&window, "Analysis of C:", AccessibleRole::ProgressIndicator)
            .iter()
            .any(|bar| bar.accessible_value().as_deref() == Some("Reading folders: 238 of 476 GB")),
        "the bar says what the walk does"
    );
    assert!(
        named(&window, "Sections", AccessibleRole::TabList).is_empty(),
        "no section bar during a first scan"
    );
}

/// § 6.17: the tab shows the ring (its `scanning` state) with the percentage.
#[test]
fn the_scanning_drives_tab_shows_its_progress() {
    let (_headless, window, _fake) = scanning_c();
    let c = tab_c(&window);
    assert_eq!(c.state, DriveScanState::Scanning);
    assert!(!c.has_scan, "a first scan");
    assert!((c.progress - 0.5).abs() < 1e-6, "{}", c.progress);
    assert_eq!(c.progress_text, "50.0%");
}

/// § 6.17: the status bar lists «Analysis of C:» among the running operations.
#[test]
fn the_status_bar_lists_the_scan_among_the_operations() {
    let (_headless, window, _fake) = scanning_c();
    let operations = window.global::<OperationsApi>().get_operations();
    assert_eq!(operations.row_count(), 1);
    let scan = operations.row_data(0).expect("the scan");
    assert_eq!(scan.kind, OperationKind::Scan);
    assert_eq!(scan.subject, "C:");
    assert_eq!(scan.done, HALF_OF_C as f32);
}

#[test]
fn a_second_scan_of_the_same_drive_starts_nothing() {
    let (mut headless, window, fake) = scanning_c();
    window
        .global::<DrivesApi>()
        .invoke_scan_requested(tab_c(&window));
    headless.wait(scan::POLL);
    assert_eq!(fake.runs(), 1, "one walk of C:");
    assert_eq!(
        window
            .global::<OperationsApi>()
            .get_operations()
            .row_count(),
        1
    );
}

/// C:'s scan stopped from the progress view, and the walk's end taken by the window.
fn stopped_c() -> (Headless, MainWindow, FakeWalk) {
    let (mut headless, window, fake) = scanning_c();
    let (x, y) = centre(&only(&window, PROGRESS_ON_C.last, AccessibleRole::Button));
    headless.click(x, y);
    fake.returned();
    poll_until(&mut headless, || {
        tab_c(&window).state == DriveScanState::Stopped
    });
    (headless, window, fake)
}

/// § 2.2 «Scan stopped»: what was read stays, in Explore, under a warning info bar.
#[test]
fn stop_keeps_what_was_read_with_a_warning() {
    let (_headless, window, _fake) = stopped_c();
    assert!(
        shows(&window, "Sections", AccessibleRole::TabList),
        "the partial scan shows"
    );
    assert!(shows(
        &window,
        "Analysis of C: stopped at 50.0%: you see what was read, totals are lower than real.",
        AccessibleRole::Groupbox
    ));
    assert!(
        shows(&window, UNREADABLE_WITHOUT_INDEX, AccessibleRole::Groupbox),
        "§ 6.14 «Folders not readable»"
    );
    assert!(
        named(&window, SCAN_WITH_INDEX, AccessibleRole::Button).is_empty(),
        "run from a folder the user can write, the index is not offered"
    );
    assert_eq!(
        window
            .global::<OperationsApi>()
            .get_operations()
            .row_count(),
        0,
        "the operation left the status bar"
    );
}

/// «Resume» reads C: again while the partial scan stays on screen.
#[test]
fn resume_scans_again_keeping_the_partial_scan() {
    let (mut headless, window, fake) = stopped_c();
    let (x, y) = centre(&only(&window, "Resume", AccessibleRole::Button));
    headless.click(x, y);
    // The walk starts on a worker thread, in real time: a busy PC starts it later than one poll.
    poll_until(&mut headless, || fake.runs() == 2);
    let c = tab_c(&window);
    assert_eq!(c.state, DriveScanState::Scanning);
    assert!(c.has_scan, "the partial scan stays");
    assert!(
        named(&window, PROGRESS_ON_C.title, AccessibleRole::Groupbox).is_empty(),
        "no progress view over the partial scan"
    );
    assert!(shows(&window, "Sections", AccessibleRole::TabList));
}

/// § 2.2 «Ready»: the section bar, and when C: was scanned in the status bar.
#[test]
fn a_finished_scan_says_when_it_was_scanned() {
    let asked = Instant::now();
    let (mut headless, window, fake) = scanning_c();
    let offset = local_offset_seconds();
    let before = scan_time::local_time(scan_time::now(), offset).time_text();
    fake.finish(Outcome::Done);
    poll_until(&mut headless, || {
        tab_c(&window).state == DriveScanState::Scanned
    });
    let after = scan_time::local_time(scan_time::now(), offset).time_text();
    assert!(shows(&window, "Sections", AccessibleRole::TabList));
    // The nearest second of what the scan can have taken, never under 1.
    let most = asked.elapsed().as_secs_f64().round().max(1.0) as u64;
    assert!(
        [before, after].iter().any(|time| (1..=most).any(|seconds| {
            shows(
                &window,
                &format!("scanned today at {time} in {seconds} s"),
                AccessibleRole::Text,
            )
        })),
        "the status bar says when and how long it took"
    );
}

/// The status bar's words for a scan's duration: seconds under a minute, minutes and seconds from there, none when it
/// is not known.
#[test]
fn the_duration_is_said_in_minutes_from_a_minute() {
    let (_headless, window, _scans) = open();
    let look = window.global::<ScanLook>();
    for (took_seconds, said) in [
        (0, "scanned today at 16:10"),
        (59, "scanned today at 16:10 in 59 s"),
        (60, "scanned today at 16:10 in 1 min 0 s"),
        (95, "scanned today at 16:10 in 1 min 35 s"),
    ] {
        let view = ScanView {
            scanned: true,
            scanned_today: true,
            scanned_time: "16:10".into(),
            took_seconds,
            ..ScanView::default()
        };
        assert_eq!(look.invoke_scanned(view), said);
    }
}

/// § 2.2 «Error»: a walk that cannot start brings the call to action back under a danger info bar.
#[test]
fn a_scan_that_cannot_start_says_why() {
    let (mut headless, window, fake) = scanning_c();
    fake.finish(Outcome::Fail(ScanError::RootNotFound));
    poll_until(&mut headless, || {
        tab_c(&window).state == DriveScanState::NotScanned
    });
    assert!(shows(&window, CALL_ON_C.title, AccessibleRole::Groupbox));
    assert!(shows(
        &window,
        "C: cannot be found. Check that it is connected, then try again.",
        AccessibleRole::Groupbox
    ));
    assert!(shows(&window, "Try again", AccessibleRole::Button));
}

/// The progress view at both extremes, in both themes and densities: it fills the room and «Stop» is not cut.
#[test]
fn the_progress_view_fills_the_window_in_every_look() {
    let (mut headless, window, _fake) = scanning_c();
    check_every_look(&mut headless, &window, &[PROGRESS_ON_C]);
}

/// A closed tab keeps no scan: Z:, scanned from its tab, goes back to «+» as not scanned.
#[test]
fn a_closed_tab_drops_its_scan() {
    let (mut headless, window, fake) = open_scanning();
    let api = window.global::<DrivesApi>();
    api.invoke_drive_chosen(0);
    headless.settle();
    let z = api.get_tabs().row_data(3).expect("Z:'s tab");
    api.invoke_scan_requested(z);
    fake.finish(Outcome::Done);
    poll_until(&mut headless, || {
        api.get_tabs()
            .row_data(3)
            .is_some_and(|z| z.state == DriveScanState::Scanned)
    });

    api.invoke_close_requested(4);
    headless.settle();
    let z = api.get_picker_drives().row_data(0).expect("Z: back in «+»");
    assert_eq!(z.state, DriveScanState::NotScanned);
    assert!(!z.has_scan);
}

/// § 6.16: a drive of the «+» menu scanned from C:'s call to action gets its closable tab, and C: stays current.
#[test]
fn a_drive_of_the_picker_scanned_gets_its_closable_tab() {
    let (mut headless, window, _fake) = open_scanning();
    let (x, y) = centre(&only(&window, "Scan Z:", AccessibleRole::Button));
    headless.click(x, y);
    headless.settle();
    let api = window.global::<DrivesApi>();
    assert_eq!(names(api.get_tabs()), ["C:", "D:", "E:", "Z:"]);
    assert!(api.get_tabs().row_data(3).expect("Z:").closable);
    assert_eq!(api.get_picker_drives().row_count(), 0);
    assert_eq!(api.get_current_index(), 1, "C: stays current");
}

/// § 2.2 «Scan stopped» on a drive whose used space Windows did not give: no percentage to say where it stopped.
#[test]
fn a_stopped_scan_without_a_used_space_says_so_without_a_figure() {
    let (mut headless, window, fake) = open_scanning();
    let api = window.global::<DrivesApi>();
    api.get_tabs().set_row_data(
        0,
        Drive {
            used: 0.0,
            ..tab_c(&window)
        },
    );
    api.invoke_scan_requested(tab_c(&window));
    window
        .global::<ScanApi>()
        .invoke_stop_requested(tab_c(&window));
    fake.returned();
    poll_until(&mut headless, || {
        tab_c(&window).state == DriveScanState::Stopped
    });
    assert!(shows(
        &window,
        "Analysis of C: stopped: you see what was read, totals are lower than real.",
        AccessibleRole::Groupbox
    ));
}

/// Explore's rows in the main window.
fn explore_rows(window: &MainWindow) -> Vec<TableRow> {
    window.global::<ExploreApi>().get_rows().iter().collect()
}

/// The names in Explore's table, top to bottom.
fn explore_names(window: &MainWindow) -> Vec<String> {
    explore_rows(window)
        .iter()
        .map(|row| cell_text(row, 0))
        .collect()
}

/// The size Explore's table gives the drive's root; nothing while the table is empty.
fn root_size(window: &MainWindow) -> String {
    explore_rows(window)
        .first()
        .map(|root| cell_text(root, 1))
        .unwrap_or_default()
}

/// C:'s first scan run to its end.
fn scanned_c() -> (Headless, MainWindow, FakeWalk) {
    let (mut headless, window, fake) = scanning_c();
    fake.finish(Outcome::Done);
    poll_until(&mut headless, || {
        tab_c(&window).state == DriveScanState::Scanned
    });
    (headless, window, fake)
}

/// § 2.2: a finished first scan shows its tree in Explore, the root open on its entries.
#[test]
fn a_finished_scan_fills_explores_table() {
    let (_headless, window, _fake) = scanned_c();
    assert_eq!(explore_names(&window), [c_root().as_str(), "pagefile.sys"]);
}

/// A fake drive's root as the app names it: the drive's name and this OS's separator (`drives.rs`).
fn root_of(drive: &str) -> String {
    format!("{drive}{MAIN_SEPARATOR}")
}

/// Where C:'s walk starts.
fn c_root() -> String {
    root_of("C:")
}

/// § 4.8: a drive read to its end leaves its summary, once, saved on the worker after the window has the tree.
#[test]
fn a_finished_scan_saves_the_drives_summary() {
    let (mut headless, _window, fake) = scanned_c();
    poll_until(&mut headless, || !fake.saved().is_empty());
    assert_eq!(fake.saved(), [(c_root(), GIB)], "the first walk's 1 GB");
}

/// § 4.8: a stopped walk is not the drive and leaves no summary; the walk resumed to its end does.
#[test]
fn a_stopped_scan_saves_no_summary() {
    let (mut headless, window, fake) = stopped_c();
    let (x, y) = centre(&only(&window, "Resume", AccessibleRole::Button));
    headless.click(x, y);
    fake.finish(Outcome::Done);
    poll_until(&mut headless, || !fake.saved().is_empty());
    assert_eq!(
        fake.saved(),
        [(c_root(), 2 * GIB)],
        "only the second walk's 2 GB"
    );
}

/// A rescan of the current drive replaces Explore's rows with the new tree's (the fake walk finds 1 GB more).
#[test]
fn a_rescan_replaces_explores_rows() {
    let (mut headless, window, fake) = scanned_c();
    let first = root_size(&window);
    window
        .global::<DrivesApi>()
        .invoke_scan_requested(tab_c(&window));
    fake.finish(Outcome::Done);
    poll_until(&mut headless, || root_size(&window) != first);
    assert_eq!(explore_names(&window), [c_root().as_str(), "pagefile.sys"]);
}

/// § 2.1: switching between two scanned tabs shows each drive's tree, and C: comes back with its selection.
#[test]
fn a_tab_switch_shows_each_drives_tree_and_keeps_its_selection() {
    let (mut headless, window, fake) = scanned_c();
    window
        .global::<ExploreApi>()
        .invoke_select(1, TableGesture::Only);
    let api = window.global::<DrivesApi>();
    let d = api.get_tabs().row_data(1).expect("D:");
    api.invoke_scan_requested(d);
    fake.finish(Outcome::Done);
    poll_until(&mut headless, || {
        api.get_tabs()
            .row_data(1)
            .is_some_and(|d| d.state == DriveScanState::Scanned)
    });

    api.set_current_index(2);
    headless.wait(PAST_BASE);
    assert_eq!(
        explore_names(&window),
        [root_of("D:").as_str(), "pagefile.sys"]
    );
    api.set_current_index(1);
    headless.wait(PAST_BASE);
    assert_eq!(explore_names(&window), [c_root().as_str(), "pagefile.sys"]);
    assert!(
        explore_rows(&window)[1].selected,
        "pagefile.sys still selected"
    );
}

/// The main window run from a protected folder, the drive's index chosen, with C:'s index being read and its counters
/// read once.
fn reading_c_index() -> (Headless, MainWindow, FakeWalk, FakeIndex) {
    let (mut headless, window, walks, reads) = open_with(true);
    let (x, y) = centre(&only(&window, "Scan C:", AccessibleRole::Button));
    headless.click(x, y);
    poll_until(&mut headless, || {
        !named(&window, "50.0%", AccessibleRole::Text).is_empty()
    });
    (headless, window, walks, reads)
}

/// What C:'s scans say now.
fn notice_on_c(window: &MainWindow) -> ScanNotice {
    let api = window.global::<ScanApi>();
    api.invoke_view(tab_c(window), api.get_tick()).notice
}

/// § 2.2, § 6.7: in the drive's-index mode «Scan C:» (NTFS) reads its index, not its folders; the progress view says
/// so, with the share of the index read as the percentage.
#[test]
fn scan_reads_an_ntfs_drives_index_in_the_index_mode() {
    let (_headless, window, walks, reads) = reading_c_index();
    assert_eq!(
        (reads.runs(), walks.runs()),
        (1, 0),
        "the index, not the folders"
    );
    assert!(
        named(&window, "Analysis of C:", AccessibleRole::ProgressIndicator)
            .iter()
            .any(|bar| bar.accessible_value().as_deref()
                == Some("Reading the drive's index: 238 of 476 GB")),
        "the bar says the index is read, half of it"
    );
}

/// An index read that ends shows its tree in Explore, as a walk does.
#[test]
fn a_finished_index_read_fills_explores_table() {
    let (mut headless, window, _walks, reads) = reading_c_index();
    reads.finish(Outcome::Done);
    poll_until(&mut headless, || {
        tab_c(&window).state == DriveScanState::Scanned
    });
    assert_eq!(explore_names(&window), [c_root().as_str(), "pagefile.sys"]);
}

/// § 2.2, § 6.17: an index read is all or nothing; stopped, it leaves no notice and the call to action comes back.
#[test]
fn a_stopped_index_read_says_nothing_and_keeps_what_was_there() {
    let (mut headless, window, _walks, reads) = reading_c_index();
    let (x, y) = centre(&only(&window, PROGRESS_ON_C.last, AccessibleRole::Button));
    headless.click(x, y);
    reads.returned();
    poll_until(&mut headless, || {
        tab_c(&window).state == DriveScanState::NotScanned
    });
    assert_eq!(notice_on_c(&window), ScanNotice::None);
    assert!(shows(&window, CALL_ON_C.title, AccessibleRole::Groupbox));
}

/// § 6.14 «Permission refused»: a warning with «Try again» and «Scan folder by folder», which walks C: this once.
#[test]
fn a_declined_prompt_offers_to_scan_folder_by_folder() {
    let (mut headless, window, walks, reads) = reading_c_index();
    reads.finish(Outcome::Fail(ElevatedError::Declined));
    poll_until(&mut headless, || {
        tab_c(&window).state == DriveScanState::NotScanned
    });
    assert!(shows(
        &window,
        "You did not give permission: the drive's index can't be read.",
        AccessibleRole::Groupbox
    ));
    assert!(shows(&window, "Try again", AccessibleRole::Button));
    let (x, y) = centre(&only(
        &window,
        "Scan folder by folder",
        AccessibleRole::Button,
    ));
    headless.click(x, y);
    poll_until(&mut headless, || walks.runs() == 1);
    assert_eq!(reads.runs(), 1, "no second prompt");
    assert_eq!(
        window.global::<ScanApi>().get_mode(),
        ScanMode::Index,
        "the mode stays"
    );
}

/// Card #250: a missing scanner is a damaged installation; its one action walks the folders.
#[test]
fn a_missing_scanner_says_the_installation_is_damaged() {
    let (mut headless, window, walks, reads) = reading_c_index();
    reads.finish(Outcome::Fail(ElevatedError::ScannerMissing));
    poll_until(&mut headless, || {
        notice_on_c(&window) == ScanNotice::ScannerMissing
    });
    let (x, y) = centre(&only(
        &window,
        "Scan folder by folder",
        AccessibleRole::Button,
    ));
    headless.click(x, y);
    poll_until(&mut headless, || walks.runs() == 1);
}

/// Card #250: a drive that turns out not NTFS is walked at once, with no message.
#[test]
fn a_drive_that_is_not_ntfs_after_all_is_walked() {
    let (mut headless, window, walks, reads) = reading_c_index();
    reads.finish(Outcome::Fail(ElevatedError::NotNtfs));
    poll_until(&mut headless, || walks.runs() == 1);
    walks.finish(Outcome::Done);
    poll_until(&mut headless, || {
        tab_c(&window).state == DriveScanState::Scanned
    });
    assert_eq!(notice_on_c(&window), ScanNotice::None);
}

/// § 6.16: an exFAT drive has no index to read: in the drive's-index mode it is walked, with no prompt.
#[test]
fn an_exfat_drive_is_walked_in_the_index_mode() {
    let (mut headless, window, walks, reads) = open_with(true);
    let api = window.global::<DrivesApi>();
    let e = api.get_tabs().row_data(2).expect("E:");
    api.invoke_scan_requested(e);
    poll_until(&mut headless, || walks.runs() == 1);
    assert_eq!(reads.runs(), 0, "no index read, no prompt");
}

/// The drive's index offered but folder by folder chosen: C:'s walk stopped, with folders it could not list.
fn stopped_c_walk_with_index_offered() -> (Headless, MainWindow, FakeWalk, FakeIndex) {
    let (mut headless, window, walks, reads) = open_with(true);
    window.global::<ScanApi>().set_mode(ScanMode::Folders);
    let (x, y) = centre(&only(&window, "Scan C:", AccessibleRole::Button));
    headless.click(x, y);
    poll_until(&mut headless, || {
        !named(&window, "50.0%", AccessibleRole::Text).is_empty()
    });
    let (x, y) = centre(&only(&window, PROGRESS_ON_C.last, AccessibleRole::Button));
    headless.click(x, y);
    walks.returned();
    poll_until(&mut headless, || {
        tab_c(&window).state == DriveScanState::Stopped
    });
    (headless, window, walks, reads)
}

/// § 6.14 «Folders not readable», where C:'s index can be read: the bar says how to count them all.
#[test]
fn the_unreadable_folders_bar_says_how_to_count_them_where_the_index_can_be_read() {
    let (_headless, window, _walks, _reads) = stopped_c_walk_with_index_offered();
    assert!(shows(
        &window,
        UNREADABLE_WITH_INDEX,
        AccessibleRole::Groupbox
    ));
}

/// Its «Scan with the index» turns the drive's-index mode on and reads C:'s index (a fake: never a real prompt).
#[test]
fn scan_with_the_index_reads_the_drives_index() {
    let (mut headless, window, walks, reads) = stopped_c_walk_with_index_offered();
    press_button(&mut headless, &window, SCAN_WITH_INDEX);
    poll_until(&mut headless, || reads.runs() == 1);
    assert_eq!(
        window.global::<ScanApi>().get_mode(),
        ScanMode::Index,
        "the drive's-index mode is on"
    );
    assert_eq!(walks.runs(), 1, "no second walk");
}

/// § 6.7: run from a folder the user can write, the drive's index is not offered: «Scan C:» walks its folders.
#[test]
fn without_a_protected_folder_the_folders_are_walked() {
    let (_headless, window, fake) = scanning_c();
    assert_eq!(fake.runs(), 1);
    assert!(!window.global::<ScanApi>().get_index_offered());
}

/// § 6.7: «Change» opens the three modes in place with the one chosen checked; «Folder by folder» chosen, the line says
/// so and the next «Scan C:» walks its folders.
#[test]
fn change_shows_the_modes_and_the_one_chosen_applies_to_the_next_scan() {
    let (mut headless, window, walks, reads) = open_with(true);
    // Room for the three cards under the call to action, so the test clicks them without scrolling.
    headless.resize(LARGE.0, LARGE.1);
    press_button(&mut headless, &window, "Change the scan mode");
    let index = only(
        &window,
        "Drive's index, asks each time",
        AccessibleRole::RadioButton,
    );
    assert_eq!(index.accessible_checked(), Some(true), "chosen at launch");
    let (x, y) = centre(&only(
        &window,
        "Folder by folder",
        AccessibleRole::RadioButton,
    ));
    headless.click(x, y);
    headless.settle();
    assert_eq!(window.global::<ScanApi>().get_mode(), ScanMode::Folders);
    assert!(shows(
        &window,
        "DiskDome reads folder by folder: no permission needed",
        AccessibleRole::Text
    ));
    press_button(&mut headless, &window, "Scan C:");
    poll_until(&mut headless, || walks.runs() == 1);
    assert_eq!(reads.runs(), 0, "no prompt");
}

/// § 6.7, card #250: run from a folder the user can write, the drive's index cannot be chosen (its card says why) and
/// the service is not built yet; folder by folder is chosen.
#[test]
fn without_a_protected_folder_the_index_cannot_be_chosen() {
    let (mut headless, window, _walks, _reads) = open_with(false);
    press_button(&mut headless, &window, "Change the scan mode");
    for mode in ["Drive's index, asks each time", "Drive's index, never asks"] {
        let card = only(&window, mode, AccessibleRole::RadioButton);
        assert_eq!(card.accessible_enabled(), Some(false), "{mode}");
    }
    let folders = only(&window, "Folder by folder", AccessibleRole::RadioButton);
    assert_eq!(folders.accessible_checked(), Some(true));
}

/// § 6.13 «Close tab» and card #254: closing a tab whose scan runs stops that scan; what it returns is dropped, so the
/// drive goes back to «+» not scanned, with no tree, no operation and no notice.
#[test]
fn closing_a_tab_stops_its_scan_and_drops_what_it_read() {
    let (mut headless, window, fake) = open_scanning();
    let api = window.global::<DrivesApi>();
    api.invoke_drive_chosen(0);
    headless.settle();
    let z = api.get_tabs().row_data(3).expect("Z:'s tab");
    api.invoke_scan_requested(z);
    headless.wait(scan::POLL);

    api.invoke_close_requested(4);
    // The fake walk returns only on a stop or the test's word: returning proves the stop.
    fake.returned();
    let operations = window.global::<OperationsApi>().get_operations();
    poll_until(&mut headless, || operations.row_count() == 0);
    let z = api.get_picker_drives().row_data(0).expect("Z: back in «+»");
    assert_eq!(z.state, DriveScanState::NotScanned);
    assert!(!z.has_scan);
    let scans = window.global::<ScanApi>();
    let view = scans.invoke_view(z, scans.get_tick());
    assert!(!view.scanned, "the stopped walk's tree is dropped");
    assert_eq!(view.notice, ScanNotice::None);
}

/// No content is cut at the smallest window: with the three scan modes opened under the call to action, «Scan a
/// folder…» falls below the status bar and the wheel brings it into view.
#[test]
fn the_call_to_action_scrolls_when_the_modes_do_not_fit() {
    let (mut headless, window, _walks, _reads) = open_with(true);
    let (x, y) = centre(&only(
        &window,
        "Change the scan mode",
        AccessibleRole::Button,
    ));
    press_button(&mut headless, &window, "Change the scan mode");
    // Slint leaves an element clipped out of its scroll area out of the accessibility tree: out of view, it is not
    // found at all.
    assert!(
        named(&window, CALL_ON_C.last, AccessibleRole::Button).is_empty(),
        "the opened modes push it out of view"
    );
    // A wheel turn of a whole window reaches the end of the content, whatever the hidden height.
    headless.wheel(x, y, -(SMALL.1 as f32));
    headless.settle();
    let last = only(&window, CALL_ON_C.last, AccessibleRole::Button);
    let status_bar = SMALL.1 as f32 - window.global::<Size>().get_statusbar();
    assert!(
        last.absolute_position().y + last.size().height <= status_bar,
        "scrolled into view, above the status bar"
    );
}

/// The window menu's items (`docs/decisions.md`, 2026-11-25), each enabled or not in a restored and in a maximised
/// window: Windows disables Restore and Maximize where they would do nothing, and Move and Size while maximised.
const WINDOW_MENU: [(&str, bool, bool); 6] = [
    ("Restore", false, true),
    ("Move", true, false),
    ("Size", true, false),
    ("Minimize", true, true),
    ("Maximize", true, false),
    ("Close", true, true),
];

/// The window menu is open, every item enabled as Windows would in a window `maximized` or not.
fn check_window_menu(window: &MainWindow, maximized: bool) {
    for (label, when_restored, when_maximized) in WINDOW_MENU {
        let enabled = if maximized {
            when_maximized
        } else {
            when_restored
        };
        assert_eq!(
            only(window, label, AccessibleRole::ListItem).accessible_enabled(),
            Some(enabled),
            "«{label}», maximised: {maximized}"
        );
    }
}

/// Where the window menu's first item is.
fn window_menu_top(window: &MainWindow) -> (f32, f32) {
    let at = only(window, "Restore", AccessibleRole::ListItem).absolute_position();
    (at.x, at.y)
}

/// The window's own title bar asks for the window menu (`src/title_bar.rs` hands Windows' events to
/// `on_title_bar_event`), and the menu has opened.
fn ask_window_menu(headless: &mut Headless, window: &MainWindow, place: MenuPlace) {
    assert!(
        named(window, "Move", AccessibleRole::ListItem).is_empty(),
        "no window menu before Windows asks"
    );
    main_window::on_title_bar_event(window, Event::WindowMenu(place));
    headless.wait(PAST_BASE);
}

#[test]
fn alt_space_opens_the_window_menu_under_the_app_mark() {
    let (mut headless, window, _scans) = open();
    ask_window_menu(&mut headless, &window, MenuPlace::Mark);
    check_window_menu(&window, false);
    let (_, top) = window_menu_top(&window);
    assert!(
        top >= window.global::<Size>().get_titlebar(),
        "under the title bar, as Windows opens its own under the window's icon"
    );
}

#[test]
fn a_right_click_on_the_title_bar_opens_the_window_menu_at_the_pointer() {
    let (mut headless, window, _scans) = open();
    // The headless window's scale is 1: physical pixels are logical ones.
    let (x, y) = (400, 16);
    ask_window_menu(&mut headless, &window, MenuPlace::Pointer { x, y });
    check_window_menu(&window, false);
    let (left, top) = window_menu_top(&window);
    assert!(
        left >= x as f32 && top >= y as f32,
        "the menu opens at the pointer: its first item at ({left}, {top})"
    );
}

#[test]
fn maximised_the_window_menu_offers_restore_minimize_and_close() {
    let (mut headless, window, _scans) = open();
    main_window::on_title_bar_event(&window, Event::Maximized(true));
    headless.settle();
    ask_window_menu(&mut headless, &window, MenuPlace::Mark);
    check_window_menu(&window, true);
}

#[test]
fn the_window_menus_close_closes_the_window() {
    let (mut headless, window, _scans) = open();
    ask_window_menu(&mut headless, &window, MenuPlace::Mark);
    assert!(window.window().is_visible());
    let (x, y) = centre(&only(&window, "Close", AccessibleRole::ListItem));
    headless.click(x, y);
    // The choice reaches the window after the menu's fade.
    headless.wait(PAST_BASE);
    assert!(!window.window().is_visible(), "«Close» closes the window");
}
