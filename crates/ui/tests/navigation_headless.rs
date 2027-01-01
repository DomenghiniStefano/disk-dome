//! Sections and Back (`crates/ui/ui/screens/nav-api.slint`, `src/navigation.rs`, `docs/screens.md` § 6.11, § 6.2) in
//! the main window over fake drives (`support/scan.rs`): Ctrl+1…6 choose each section and the section bar follows; a
//! drive's scan opens Overview, a folder's Explore; Back and Forward (Alt+← / →) return to the section, the selection and
//! the zoom left, also with the focus on the section bar or the toolbar, whose arrows leave Alt alone; the toolbar's
//! Back is disabled with nowhere to go back to; the section bar's summary opens Statistics; a new scan starts a new
//! history; the toolbar scans again and stops; Ctrl+Alt+L / T show the File list and the Tree, once a drive is scanned.

#![cfg(feature = "kit")]

mod support;

use diskdome_ui::commands::{self, Command};
use diskdome_ui::generated::{
    CommandReason, Drive, DriveKind, DriveScanState, DrivesApi, ExploreApi, MainWindow, NavApi,
    Section, TableGesture, TableKind,
};
use diskdome_ui::table_cells::size_text;
use dome_ui_headless::Headless;
use dome_ui_headless::access::{named, only, press_button};
use dome_ui_headless::waits::PAST_BASE;
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::platform::{Key, PointerEventButton};
use slint::{ComponentHandle, Model};
use support::scan::{
    CAPACITY, FREE, PAGEFILE_ROW, ROOT_ROW, USERS_ROW, open_main, root_of, scan_to_the_end, tab,
    wait_until,
};
use support::table::cell_text;

/// The sections in the bar's order, which is Ctrl+1…6's, by their names.
const SECTIONS: [(&str, Section); 6] = [
    ("Overview", Section::Overview),
    ("Explore", Section::Explore),
    ("Clean-up", Section::Cleanup),
    ("Timeline", Section::Timeline),
    ("Statistics", Section::Statistics),
    ("Activity", Section::Activity),
];

/// C: scanned to its end: its tab shows Overview.
fn scanned_c() -> (Headless, MainWindow) {
    let (mut headless, window, _walks) = open_main();
    scan_to_the_end(&mut headless, &window, 0);
    (headless, window)
}

fn section(window: &MainWindow) -> Section {
    window.global::<NavApi>().get_section()
}

/// Ctrl and a digit.
fn ctrl(headless: &mut Headless, digit: &str) {
    headless.chord(&[Key::Control], digit);
    headless.settle();
}

/// Alt+← (`forward` false) or Alt+→.
fn alt_arrow(headless: &mut Headless, forward: bool) {
    let arrow = if forward {
        Key::RightArrow
    } else {
        Key::LeftArrow
    };
    headless.press_key_with(Key::Alt, arrow);
    headless.settle();
}

fn row_selected(window: &MainWindow, row: i32) -> bool {
    window
        .global::<ExploreApi>()
        .get_rows()
        .row_data(usize::try_from(row).expect("a row"))
        .is_some_and(|row| row.selected)
}

/// The map's breadcrumb, from the drive down to its zoom.
fn trail(window: &MainWindow) -> Vec<String> {
    window
        .global::<ExploreApi>()
        .get_trail()
        .iter()
        .map(|item| item.text.to_string())
        .collect()
}

/// The toolbar's Back.
fn back_button(window: &MainWindow) -> ElementHandle {
    named(window, "Back", AccessibleRole::Button)
        .into_iter()
        .next()
        .expect("the toolbar's Back")
}

#[test]
fn ctrl_1_to_6_choose_each_section_and_the_bar_follows() {
    let (mut headless, window) = scanned_c();
    for (digit, (name, wanted)) in ["1", "2", "3", "4", "5", "6"].into_iter().zip(SECTIONS) {
        ctrl(&mut headless, digit);
        assert_eq!(section(&window), wanted, "Ctrl+{digit}");
        assert_eq!(
            only(&window, name, AccessibleRole::Tab).accessible_item_selected(),
            Some(true),
            "{name} is the bar's current tab"
        );
    }
}

/// § 6.2: Ctrl+Alt+L opens Explore on the File list, every file largest first; Ctrl+Alt+T brings back the Tree.
#[test]
fn ctrl_alt_l_shows_the_file_list_and_ctrl_alt_t_the_tree() {
    let (mut headless, window) = scanned_c();
    let api = window.global::<ExploreApi>();
    headless.chord(&[Key::Control, Key::Alt], "l");
    headless.settle();
    assert_eq!(section(&window), Section::Explore);
    assert_eq!(api.get_table_kind(), TableKind::List);
    wait_until(&mut headless, || {
        !api.get_list_busy() && api.get_list_rows().row_count() > 0
    });
    let names: Vec<String> = api
        .get_list_rows()
        .iter()
        .map(|row| cell_text(&row, 0))
        .collect();
    assert_eq!(names, ["photo.jpg", "pagefile.sys"]);
    headless.chord(&[Key::Control, Key::Alt], "t");
    headless.settle();
    assert_eq!(api.get_table_kind(), TableKind::Tree);
}

/// § 6.13: before a scan Ctrl+Alt+T / L wait for one, as the sections do.
#[test]
fn the_table_kinds_wait_for_a_scan() {
    let (_headless, window, _walks) = open_main();
    for kind in [TableKind::Tree, TableKind::List] {
        assert_eq!(
            commands::state(&window, Command::TableKind(kind)).reason,
            CommandReason::ScanFirst,
            "{kind:?}"
        );
    }
}

/// § 6.11: Overview after a drive's scan, Explore after a folder's.
#[test]
fn a_drives_scan_opens_overview_and_a_folders_opens_explore() {
    let (mut headless, window, _walks) = open_main();
    scan_to_the_end(&mut headless, &window, 0);
    assert_eq!(section(&window), Section::Overview);

    let api = window.global::<DrivesApi>();
    api.get_tabs().set_row_data(
        1,
        Drive {
            kind: DriveKind::Folder,
            ..tab(&window, 1)
        },
    );
    scan_to_the_end(&mut headless, &window, 1);
    assert_eq!(
        section(&window),
        Section::Overview,
        "C:'s tab stays as it was"
    );
    api.set_current_index(2);
    headless.wait(PAST_BASE);
    assert_eq!(section(&window), Section::Explore, "the folder's tab");
}

/// § 6.11: Back returns to the section and the selection left, Forward to where Back came from.
#[test]
fn back_and_forward_return_to_the_section_and_the_selection() {
    let (mut headless, window) = scanned_c();
    let explore = window.global::<ExploreApi>();
    ctrl(&mut headless, "2");
    explore.invoke_select(PAGEFILE_ROW, TableGesture::Only);
    ctrl(&mut headless, "1");
    explore.invoke_select(ROOT_ROW, TableGesture::Clear);
    assert!(!row_selected(&window, PAGEFILE_ROW));

    alt_arrow(&mut headless, false);
    assert_eq!(section(&window), Section::Explore);
    assert!(
        row_selected(&window, PAGEFILE_ROW),
        "the selection left comes back"
    );

    alt_arrow(&mut headless, true);
    assert_eq!(section(&window), Section::Overview);
    assert!(
        !row_selected(&window, PAGEFILE_ROW),
        "as Back found it, cleared"
    );
}

/// § 6.11: Back returns to the map's zoom left.
#[test]
fn back_returns_to_the_zoom() {
    let (mut headless, window) = scanned_c();
    let explore = window.global::<ExploreApi>();
    ctrl(&mut headless, "2");
    explore.invoke_select(USERS_ROW, TableGesture::Only);
    explore.invoke_map_zoomed_in();
    headless.settle();
    assert_eq!(trail(&window), [root_of("C:").as_str(), "Users"]);
    ctrl(&mut headless, "1");
    explore.invoke_trail_activated(0);
    assert_eq!(trail(&window), [root_of("C:")]);

    alt_arrow(&mut headless, false);
    assert_eq!(section(&window), Section::Explore);
    assert_eq!(
        trail(&window),
        [root_of("C:").as_str(), "Users"],
        "zoomed into Users again"
    );
}

/// The section bar's arrows leave Alt+← to the window: Back, not the tab before.
#[test]
fn alt_left_goes_back_with_the_focus_on_the_section_bar() {
    let (mut headless, window) = scanned_c();
    ctrl(&mut headless, "5");
    only(&window, "Statistics", AccessibleRole::Tab).mock_single_click(PointerEventButton::Left);
    headless.settle();

    alt_arrow(&mut headless, false);
    assert_eq!(
        section(&window),
        Section::Overview,
        "Back, not Timeline, the tab before"
    );
    assert_eq!(
        window.global::<DrivesApi>().get_current_index(),
        1,
        "nor the drive tab before C:'s"
    );
    assert!(window.global::<NavApi>().get_can_forward());
}

/// The toolbar's arrows leave Alt+← to the window too: with the focus on Back, Alt+← goes back again.
#[test]
fn alt_left_goes_back_with_the_focus_in_the_toolbar() {
    let (mut headless, window) = scanned_c();
    ctrl(&mut headless, "5");
    ctrl(&mut headless, "3");
    back_button(&window).mock_single_click(PointerEventButton::Left);
    headless.settle();
    assert_eq!(section(&window), Section::Statistics, "the toolbar's Back");

    alt_arrow(&mut headless, false);
    assert_eq!(section(&window), Section::Overview);
}

/// § 6.13: Back is disabled with no history.
#[test]
fn back_is_disabled_until_there_is_somewhere_to_go_back_to() {
    let (mut headless, window) = scanned_c();
    assert_eq!(back_button(&window).accessible_enabled(), Some(false));
    ctrl(&mut headless, "2");
    assert_eq!(back_button(&window).accessible_enabled(), Some(true));
}

/// § 6.11: the summary «60 GB used · 40 GB free» is a button to Statistics.
#[test]
fn the_summary_opens_statistics() {
    let (mut headless, window) = scanned_c();
    let text = format!(
        "{} used · {} free",
        size_text((CAPACITY - FREE) as f64),
        size_text(FREE as f64)
    );
    press_button(&mut headless, &window, &text);
    assert_eq!(section(&window), Section::Statistics);
}

/// A new scan's tree has other entries: its tab opens on Overview with nothing to go back to.
#[test]
fn a_new_scan_starts_a_new_history() {
    let (mut headless, window) = scanned_c();
    ctrl(&mut headless, "2");
    assert!(window.global::<NavApi>().get_can_back());
    scan_to_the_end(&mut headless, &window, 0);
    assert_eq!(section(&window), Section::Overview);
    assert!(!window.global::<NavApi>().get_can_back());
}

/// The toolbar's button standing beside Back named `name`.
fn tool_button(window: &MainWindow, name: &str) -> Option<ElementHandle> {
    let row = back_button(window).absolute_position().y;
    named(window, name, AccessibleRole::Button)
        .into_iter()
        .find(|button| button.absolute_position().y == row)
}

/// § 6.11: «Scan again» in the toolbar once the drive is scanned, «Stop» while it is scanned again.
#[test]
fn the_toolbar_scans_again_and_stops() {
    let (mut headless, window, walks) = open_main();
    assert!(
        tool_button(&window, "Scan again").is_none(),
        "not before the first scan"
    );
    scan_to_the_end(&mut headless, &window, 0);

    walks.hold();
    tool_button(&window, "Scan again")
        .expect("Scan again")
        .mock_single_click(PointerEventButton::Left);
    wait_until(&mut headless, || {
        tab(&window, 0).state == DriveScanState::Scanning
    });
    headless.settle();
    assert!(tool_button(&window, "Scan again").is_none());

    tool_button(&window, "Stop")
        .expect("Stop while scanning again")
        .mock_single_click(PointerEventButton::Left);
    wait_until(&mut headless, || {
        tab(&window, 0).state != DriveScanState::Scanning
    });
    headless.settle();
    assert!(tool_button(&window, "Stop").is_none());
    assert!(tool_button(&window, "Scan again").is_some());
    walks.open();
}

/// The names on the drive tabs, in order.
fn tab_names(window: &MainWindow) -> Vec<String> {
    let tabs = window.global::<DrivesApi>().get_tabs();
    tabs.iter().map(|tab| tab.name.to_string()).collect()
}

/// #340 (UAT steps 1–3), § 6.2: two folder tabs opened and closed by their «×», the Ctrl+Shift+T key reopens the last
/// closed first, walked again to its end, then the one closed before it.
#[test]
fn ctrl_shift_t_reopens_the_closed_tabs_last_first_with_their_content() {
    let (mut headless, window, walks) = open_main();
    for folder in [r"D:\a", r"D:\b"] {
        diskdome_ui::drives::open_folder(&window, std::path::Path::new(folder));
    }
    wait_until(&mut headless, || walks.walked().len() == 2);
    let api = window.global::<DrivesApi>();
    api.invoke_close_requested(4);
    api.invoke_close_requested(3);
    headless.settle();
    assert_eq!(tab_names(&window), ["C:", "D:"], "b closed, then a");

    headless.chord(&[Key::Control, Key::Shift], "T");
    wait_until(&mut headless, || {
        tab_names(&window).len() == 3 && tab(&window, 2).state == DriveScanState::Scanned
    });
    assert_eq!(
        tab_names(&window),
        ["C:", "D:", "a"],
        "the last closed first"
    );
    assert_eq!(walks.walked().len(), 3, "walked again");
    headless.chord(&[Key::Control, Key::Shift], "T");
    headless.settle();
    assert_eq!(tab_names(&window), ["C:", "D:", "a", "b"]);
}
