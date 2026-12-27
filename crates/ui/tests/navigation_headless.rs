//! Sections and Back (`crates/ui/ui/screens/nav-api.slint`, `src/navigation.rs`, `docs/screens.md` § 6.11, § 6.2) in
//! the main window over fake drives (`support/scan.rs`): Ctrl+1…6 choose each section and the section bar follows; a
//! drive's scan opens Overview, a folder's Explore; Back and Forward (Alt+← / →) return to the section, the selection and
//! the zoom left, also with the focus on the section bar or the toolbar, whose arrows leave Alt alone; the toolbar's
//! Back is disabled with nowhere to go back to; the section bar's summary opens Statistics; a new scan starts a new
//! history; the toolbar scans again and stops.

#![cfg(feature = "kit")]

mod support;

use diskdome_ui::generated::{
    Drive, DriveKind, DriveScanState, DrivesApi, ExploreApi, MainWindow, NavApi, Section,
    TableGesture,
};
use diskdome_ui::table_cells::size_text;
use dome_ui_headless::Headless;
use dome_ui_headless::access::{named, only};
use dome_ui_headless::waits::PAST_BASE;
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::platform::Key;
use slint::{ComponentHandle, Model};
use support::scan::{
    CAPACITY, FREE, PAGEFILE_ROW, ROOT_ROW, USERS_ROW, open_main, scan_to_the_end, tab, wait_until,
};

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

fn middle(element: &ElementHandle) -> (f32, f32) {
    let (at, size) = (element.absolute_position(), element.size());
    (at.x + size.width / 2.0, at.y + size.height / 2.0)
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
    assert_eq!(trail(&window), ["C:\\", "Users"]);
    ctrl(&mut headless, "1");
    explore.invoke_trail_activated(0);
    assert_eq!(trail(&window), ["C:\\"]);

    alt_arrow(&mut headless, false);
    assert_eq!(section(&window), Section::Explore);
    assert_eq!(trail(&window), ["C:\\", "Users"], "zoomed into Users again");
}

/// The section bar's arrows leave Alt+← to the window: Back, not the tab before.
#[test]
fn alt_left_goes_back_with_the_focus_on_the_section_bar() {
    let (mut headless, window) = scanned_c();
    ctrl(&mut headless, "5");
    let (x, y) = middle(&only(&window, "Statistics", AccessibleRole::Tab));
    headless.click(x, y);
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
    let (x, y) = middle(&back_button(&window));
    headless.click(x, y);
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
    let (x, y) = middle(&only(&window, &text, AccessibleRole::Button));
    headless.click(x, y);
    headless.settle();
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
    let (x, y) = middle(&tool_button(&window, "Scan again").expect("Scan again"));
    headless.click(x, y);
    wait_until(&mut headless, || {
        tab(&window, 0).state == DriveScanState::Scanning
    });
    headless.settle();
    assert!(tool_button(&window, "Scan again").is_none());

    let (x, y) = middle(&tool_button(&window, "Stop").expect("Stop while scanning again"));
    headless.click(x, y);
    wait_until(&mut headless, || {
        tab(&window, 0).state != DriveScanState::Scanning
    });
    headless.settle();
    assert!(tool_button(&window, "Stop").is_none());
    assert!(tool_button(&window, "Scan again").is_some());
    walks.open();
}
