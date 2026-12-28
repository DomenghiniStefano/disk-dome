//! The search and the written filters (`crates/ui/ui/screens/filters-api.slint`, `src/filters.rs`, `docs/screens.md`
//! § 6.6, § 6.1) in the main window over fake drives (`support/scan.rs`): Ctrl+F, a name searched keeps what matches and
//! its folders faint, a complete filter becomes a chip and the bar names it, a mistake blocks nothing, the counts follow
//! what passes, the last search wins, each tab keeps its own and Back brings it back, a hidden selection has its badge
//! and one notice, the suggestions offer the drive's values, the recent searches are kept, and nothing passing shows the
//! empty state. The recent searches stay in the window's settings: the tests save no file.

#![cfg(feature = "kit")]

mod support;

use diskdome_ui::commands::{self, Command};
use diskdome_ui::generated::{
    CommandReason, DrivesApi, ExploreApi, FileTypesApi, FilterProblem, FiltersApi, MainWindow,
    NavApi, NoticeApi, NoticeWhat, Section, TableGesture, TableRowState,
};
use diskdome_ui::settings;
use dome_ui_headless::Headless;
use dome_ui_headless::access::named;
use dome_ui_headless::waits::PAST_BASE;
use i_slint_backend_testing::AccessibleRole;
use slint::platform::Key;
use slint::{ComponentHandle, Model};
use support::scan::{PAGEFILE_ROW, open_main, scan_to_the_end, wait_until};
use support::table::cell_text;

/// The tab index of C: and D: in the drive tabs (Start is the first).
const C_TAB: i32 = 1;
const D_TAB: i32 = 2;

/// C: scanned to its end, shown in Explore.
fn explore_c() -> (Headless, MainWindow) {
    let (mut headless, window, _walks) = open_main();
    scan_to_the_end(&mut headless, &window, 0);
    window.global::<NavApi>().invoke_go(Section::Explore);
    headless.wait(PAST_BASE);
    (headless, window)
}

/// `text` written in the search field and searched (Enter), and its count waited for.
fn search(headless: &mut Headless, window: &MainWindow, text: &str) {
    let api = window.global::<FiltersApi>();
    api.set_text(text.into());
    api.invoke_search_requested(text.into());
    counted(headless, window);
}

/// Waits until no count runs.
fn counted(headless: &mut Headless, window: &MainWindow) {
    let api = window.global::<FiltersApi>();
    wait_until(headless, || !api.get_busy());
    headless.wait(PAST_BASE);
}

/// The names of Explore's rows, from the top.
fn names(window: &MainWindow) -> Vec<String> {
    window
        .global::<ExploreApi>()
        .get_rows()
        .iter()
        .map(|row| cell_text(&row, 0))
        .collect()
}

/// The state of Explore's row named `name`.
fn state_of(window: &MainWindow, name: &str) -> TableRowState {
    window
        .global::<ExploreApi>()
        .get_rows()
        .iter()
        .find(|row| cell_text(row, 0) == name)
        .map(|row| row.state)
        .expect("the row is shown")
}

fn chips(window: &MainWindow) -> Vec<String> {
    window
        .global::<FiltersApi>()
        .get_chips()
        .iter()
        .map(|chip| chip.text.to_string())
        .collect()
}

fn recent(window: &MainWindow) -> Vec<String> {
    window
        .global::<FiltersApi>()
        .get_recent()
        .iter()
        .map(|written| written.to_string())
        .collect()
}

/// § 6.2, § 6.13: Ctrl+F waits for a scan, then asks the search field for the focus.
#[test]
fn ctrl_f_waits_for_a_scan_then_asks_the_field_for_the_focus() {
    let (mut headless, window, _walks) = open_main();
    assert_eq!(
        commands::state(&window, Command::Search).reason,
        CommandReason::ScanFirst
    );
    scan_to_the_end(&mut headless, &window, 0);
    let api = window.global::<FiltersApi>();
    let asked = api.get_focus_asked();
    headless.chord(&[Key::Control], "f");
    headless.settle();
    assert_eq!(api.get_focus_asked(), asked + 1);
}

/// § 6.6: a name searched opens what matches, its folders on the way faint; the rest goes.
#[test]
fn a_search_keeps_what_matches_and_its_folders_faint() {
    let (mut headless, window) = explore_c();
    search(&mut headless, &window, "photo");
    let shown = names(&window);
    assert!(shown.contains(&"photo.jpg".to_owned()), "{shown:?}");
    assert!(!shown.contains(&"pagefile.sys".to_owned()), "{shown:?}");
    assert_eq!(state_of(&window, "Users"), TableRowState::Ancestor);
    assert_eq!(state_of(&window, "photo.jpg"), TableRowState::Normal);
    assert!(window.global::<FiltersApi>().get_only_search());
}

/// § 6.6: Space or Enter after a complete filter makes it a chip, which the bar names.
#[test]
fn a_complete_filter_becomes_a_chip_and_the_bar_names_it() {
    let (mut headless, window) = explore_c();
    let api = window.global::<FiltersApi>();
    api.set_text("ext:sys".into());
    assert!(api.invoke_chip_requested("ext:sys".into()));
    counted(&mut headless, &window);
    assert_eq!(chips(&window), ["ext:sys"]);
    assert_eq!(api.get_text(), "");
    let bar: Vec<String> = api
        .get_bar_chips()
        .iter()
        .map(|chip| chip.text.to_string())
        .collect();
    assert_eq!(bar, ["Extension: sys"]);
    let shown = names(&window);
    assert!(shown.contains(&"pagefile.sys".to_owned()), "{shown:?}");
    assert!(!shown.contains(&"Users".to_owned()), "{shown:?}");
}

/// § 6.6: a name stays text: Space after it makes no chip.
#[test]
fn a_name_is_no_chip() {
    let (_headless, window) = explore_c();
    let api = window.global::<FiltersApi>();
    api.set_text("photo".into());
    assert!(!api.invoke_chip_requested("photo".into()));
    assert!(chips(&window).is_empty());
}

/// § 6.6: Backspace in an empty field removes the last chip, and everything shows again.
#[test]
fn removing_the_last_chip_shows_everything_again() {
    let (mut headless, window) = explore_c();
    let api = window.global::<FiltersApi>();
    let before = names(&window);
    api.set_text("ext:sys".into());
    api.invoke_chip_requested("ext:sys".into());
    counted(&mut headless, &window);
    api.invoke_chip_removed(0);
    counted(&mut headless, &window);
    assert!(chips(&window).is_empty());
    assert!(!api.get_filtering());
    assert_eq!(names(&window), before);
}

/// § 6.6: a mistake shows its bubble and blocks nothing: the rest of the search still applies.
#[test]
fn a_mistake_blocks_nothing() {
    let (mut headless, window) = explore_c();
    search(&mut headless, &window, "siz:>1GB photo");
    let api = window.global::<FiltersApi>();
    assert_eq!(api.get_problem(), FilterProblem::UnknownKeyLike);
    assert_eq!(api.get_problem_word(), "siz:");
    assert_eq!(api.get_problem_hint(), "size");
    assert!(api.get_filtering());
    assert_eq!(api.get_passed_files(), 1);
}

/// § 6.6, § 4.10: the status bar's counts and the side panel follow what passes.
#[test]
fn the_counts_follow_what_passes() {
    let (mut headless, window) = explore_c();
    let types = window.global::<FileTypesApi>();
    let all_types = types.get_rows().row_count();
    search(&mut headless, &window, "ext:sys");
    let api = window.global::<FiltersApi>();
    assert_eq!(api.get_passed_files(), 1);
    assert_eq!(api.get_passed_files_text(), "1");
    assert_eq!(api.get_all_files_text(), "2");
    assert!(
        types.get_rows().row_count() < all_types,
        "the panel lists the types that pass"
    );
}

/// The count of a search typed over is dropped: the last search wins.
#[test]
fn the_last_search_wins() {
    let (mut headless, window) = explore_c();
    let api = window.global::<FiltersApi>();
    api.set_text("photo".into());
    api.invoke_search_requested("photo".into());
    search(&mut headless, &window, "pagefile");
    let shown = names(&window);
    assert!(shown.contains(&"pagefile.sys".to_owned()), "{shown:?}");
    assert!(!shown.contains(&"photo.jpg".to_owned()), "{shown:?}");
}

/// § 6.6, Per tab: each drive's tab keeps its own search.
#[test]
fn each_tab_keeps_its_own_search() {
    let (mut headless, window) = explore_c();
    scan_to_the_end(&mut headless, &window, 1);
    search(&mut headless, &window, "photo");
    let drives = window.global::<DrivesApi>();
    let api = window.global::<FiltersApi>();
    drives.set_current_index(D_TAB);
    headless.wait(PAST_BASE);
    assert_eq!(api.get_text(), "");
    assert!(!api.get_filtering());
    drives.set_current_index(C_TAB);
    headless.wait(PAST_BASE);
    assert_eq!(api.get_text(), "photo");
    assert!(api.get_filtering());
}

/// § 6.11: Back brings back the search the section was left with.
#[test]
fn back_brings_the_search_back() {
    let (mut headless, window) = explore_c();
    search(&mut headless, &window, "photo");
    let nav = window.global::<NavApi>();
    nav.invoke_go(Section::Overview);
    search(&mut headless, &window, "");
    assert!(!window.global::<FiltersApi>().get_filtering());
    nav.invoke_back();
    counted(&mut headless, &window);
    let api = window.global::<FiltersApi>();
    assert_eq!(api.get_text(), "photo");
    assert!(api.get_filtering());
}

/// § 6.1: a selected item the search hides stays selected: the badge counts it, one notice says so, once.
#[test]
fn a_hidden_selection_shows_its_badge_and_one_notice() {
    let (mut headless, window) = explore_c();
    window
        .global::<ExploreApi>()
        .invoke_select(PAGEFILE_ROW, TableGesture::Only);
    headless.settle();
    let notices = window.global::<NoticeApi>();
    let raised = notices.get_raised();
    search(&mut headless, &window, "photo");
    let api = window.global::<FiltersApi>();
    assert_eq!(api.get_hidden(), 1);
    assert_eq!(notices.get_raised(), raised + 1);
    let notice = notices.get_notice();
    assert_eq!(notice.what, NoticeWhat::HiddenBySearch);
    assert_eq!(notice.name, "pagefile.sys");
    search(&mut headless, &window, "phot");
    assert_eq!(api.get_hidden(), 1);
    assert_eq!(notices.get_raised(), raised + 1, "told once");
}

/// § 6.6, Suggestions: after `ext:` the list offers the drive's extensions, largest first.
#[test]
fn suggestions_offer_the_drives_values() {
    let (_headless, window) = explore_c();
    let api = window.global::<FiltersApi>();
    api.set_text("ext:".into());
    api.invoke_typed("ext:".into());
    let offered: Vec<String> = api
        .get_suggestions()
        .iter()
        .map(|entry| entry.label.to_string())
        .collect();
    assert_eq!(offered, ["jpg", "sys"]);
}

/// § 6.6, Suggestions: a value chosen makes its filter whole, a chip.
#[test]
fn a_value_chosen_becomes_a_chip() {
    let (mut headless, window) = explore_c();
    let api = window.global::<FiltersApi>();
    api.set_text("ext:".into());
    api.invoke_typed("ext:".into());
    api.invoke_suggestion_chosen(1);
    counted(&mut headless, &window);
    assert_eq!(chips(&window), ["ext:sys"]);
    assert_eq!(api.get_passed_files(), 1);
}

/// § 6.6, Recent searches: a search left joins them, newest first, once; they live in the settings.
#[test]
fn recent_searches_are_kept_newest_first() {
    let (mut headless, window) = explore_c();
    let api = window.global::<FiltersApi>();
    for text in ["photo", "ext:sys", "photo"] {
        search(&mut headless, &window, text);
        api.invoke_search_left();
    }
    assert_eq!(recent(&window), ["photo", "ext:sys"]);
    assert_eq!(
        settings::current(&window).recent_searches,
        ["photo", "ext:sys"]
    );
    api.invoke_recent_removed(0);
    assert_eq!(recent(&window), ["ext:sys"]);
}

/// § 6.6: nothing passing shows «No matches» in the content's place.
#[test]
fn nothing_passing_shows_the_empty_state() {
    let (mut headless, window) = explore_c();
    search(&mut headless, &window, "nowhere");
    assert_eq!(window.global::<FiltersApi>().get_passed_files(), 0);
    assert_eq!(
        named(&window, "No matches", AccessibleRole::Groupbox).len(),
        1
    );
}
