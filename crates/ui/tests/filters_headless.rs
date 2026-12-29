//! The search and the written filters (`crates/ui/ui/screens/filters-api.slint`, `src/filters.rs`, `docs/screens.md`
//! § 6.6, § 6.1) in the main window over fake drives (`support/scan.rs`): Ctrl+F, a name searched keeps what matches and
//! its folders faint, a complete filter becomes a chip and the bar names it, a mistake blocks nothing, the counts follow
//! what passes, the last search wins, the field keeps what is typed while a count ends and takes Rust's text where Rust
//! changes it, each tab keeps its own and Back brings it back with its options, a search ended puts the folders back, no
//! search keeps a replaced scan alive or reads an edited tree's old totals, a hidden selection has its badge and one
//! notice, the suggestions offer the drive's values, the recent searches are kept, and nothing passing shows the empty
//! state; on Explore's test window, «File ages» stays under a filter. The recent searches stay in the window's settings:
//! the tests save no file.

#![cfg(feature = "kit")]

mod support;

use std::sync::{Arc, RwLock};

use diskdome_core::{Filter, FilteredTotals, SharedTree};
use diskdome_treemap::Colouring;
use diskdome_ui::commands::{self, Command};
use diskdome_ui::design_system;
use diskdome_ui::explore::{self, Filtered, install_on, set_filter_on, show_on};
use diskdome_ui::explore_map::set_colouring_on;
use diskdome_ui::explore_tree::RowFilter;
use diskdome_ui::file_list::POLL;
use diskdome_ui::filters;
use diskdome_ui::generated::{
    CommandReason, DriveScanState, DrivesApi, ExploreApi, FileTypesApi, FilterPanelApi,
    FilterProblem, FiltersApi, KitExploreHarness, MainWindow, NavApi, NoticeApi, NoticeWhat,
    Section, TableGesture, TableRowState,
};
use diskdome_ui::settings;
use dome_ui_headless::Headless;
use dome_ui_headless::access::named;
use dome_ui_headless::waits::PAST_BASE;
use i_slint_backend_testing::AccessibleRole;
use slint::platform::Key;
use slint::{ComponentHandle, Model};
use support::scan::{
    PAGEFILE_ROW, Walks, open_main, scan_to_the_end, tab, wait_on_workers, wait_until,
};
use support::table::{HEIGHT, WIDTH, cell_text};
use support::tree::{add, empty};

/// The tab index of C: and D: in the drive tabs (Start is the first).
const C_TAB: i32 = 1;
const D_TAB: i32 = 2;

/// C: scanned to its end, shown in Explore.
fn explore_c() -> (Headless, MainWindow) {
    let (headless, window, _walks) = explore_c_gated();
    (headless, window)
}

/// [`explore_c`], and the gate of the walks.
fn explore_c_gated() -> (Headless, MainWindow, Arc<Walks>) {
    let (mut headless, window, walks) = open_main();
    scan_to_the_end(&mut headless, &window, 0);
    window.global::<NavApi>().invoke_go(Section::Explore);
    headless.wait(PAST_BASE);
    (headless, window, walks)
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

/// § 6.6, § 2.1: the status bar's counts and the side panel follow what passes.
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

/// The count of a search typed over is dropped: the last search wins. The second search waits for the first count to
/// end (one runs per drive), so the first one always comes back first: without its ticket it would show «photo» and
/// end the wait, so the rows are read the moment it ends.
#[test]
fn the_last_search_wins() {
    let (mut headless, window) = explore_c();
    let api = window.global::<FiltersApi>();
    for text in ["photo", "pagefile"] {
        api.set_text(text.into());
        api.invoke_search_requested(text.into());
    }
    wait_until(&mut headless, || !api.get_busy());
    let shown = names(&window);
    assert!(shown.contains(&"pagefile.sys".to_owned()), "{shown:?}");
    assert!(!shown.contains(&"photo.jpg".to_owned()), "{shown:?}");
}

/// A search cleared before its count comes back drops that count: the rows stay the whole tree.
#[test]
fn a_count_that_comes_back_after_its_search_was_cleared_is_dropped() {
    let (mut headless, window) = explore_c();
    let api = window.global::<FiltersApi>();
    api.set_text("photo".into());
    api.invoke_search_requested("photo".into());
    api.set_text("".into());
    api.invoke_search_requested("".into());
    // The worker still runs: wait for it to end, then frames for the poll to take its count.
    let drive = api.get_drive().to_string();
    wait_until(&mut headless, || !filters::counting(&drive));
    headless.wait(PAST_BASE);
    assert!(!api.get_filtering());
    let shown = names(&window);
    assert!(shown.contains(&"pagefile.sys".to_owned()), "{shown:?}");
}

/// A count that ends while the user deletes leaves the field as typed: the text searched is not written back.
#[test]
fn a_count_ending_while_the_user_deletes_does_not_put_the_text_back() {
    let (mut headless, window) = explore_c();
    let api = window.global::<FiltersApi>();
    headless.chord(&[Key::Control], "f");
    headless.settle();
    headless.type_keys("abc");
    // Enter searches at once; the clock stands still until the deletion is done, so the poll takes nothing before.
    headless.key(Key::Return);
    assert!(api.get_busy(), "the count of «abc» is running");
    headless.key(Key::Backspace);
    headless.key(Key::Backspace);
    let drive = api.get_drive().to_string();
    wait_on_workers(|| filters::count_ended(&drive));
    // One poll, short of the typing's rest: the count comes in before «a» is searched.
    headless.wait(POLL);
    assert!(!filters::counting(&drive), "the count came in");
    assert_eq!(api.get_text(), "a");
}

/// Esc or the field's `x` with a chip: the chips' removal does not write the text searched back into the field.
#[test]
fn dropping_the_chips_of_an_emptied_field_leaves_it_empty() {
    let (mut headless, window) = explore_c();
    let api = window.global::<FiltersApi>();
    api.set_text("ext:jpg".into());
    api.invoke_chip_requested("ext:jpg".into());
    search(&mut headless, &window, "photo");
    api.set_text("".into());
    api.invoke_chips_cleared();
    assert_eq!(api.get_text(), "");
}

/// § 6.6: a chip clicked goes back into the field's text, to be changed.
#[test]
fn a_chip_clicked_goes_back_into_the_field() {
    let (mut headless, window) = explore_c();
    let api = window.global::<FiltersApi>();
    api.set_text("ext:jpg".into());
    api.invoke_chip_requested("ext:jpg".into());
    search(&mut headless, &window, "photo");
    api.invoke_chip_clicked(0);
    assert_eq!(api.get_text(), "ext:jpg photo");
    assert!(chips(&window).is_empty());
}

/// § 6.6: «Clear filters» takes the filters written in the text out of the field; the name stays.
#[test]
fn clearing_the_filters_leaves_the_name_in_the_field() {
    let (mut headless, window) = explore_c();
    search(&mut headless, &window, "ext:jpg photo");
    let api = window.global::<FiltersApi>();
    api.invoke_filters_cleared();
    assert_eq!(api.get_text(), "photo");
}

/// § 6.6, Saved filters: one chosen replaces the filters, those written in the text too; the name stays.
#[test]
fn a_saved_filter_chosen_leaves_the_name_in_the_field() {
    let (mut headless, window) = explore_c();
    search(&mut headless, &window, "ext:jpg photo");
    window.global::<FilterPanelApi>().invoke_saved_chosen(0);
    assert_eq!(window.global::<FiltersApi>().get_text(), "photo");
}

/// § 6.6, Recent searches: one chosen puts its filters in chips and leaves its name alone in the field.
#[test]
fn a_recent_search_chosen_splits_into_chips_and_text() {
    let (mut headless, window) = explore_c();
    let api = window.global::<FiltersApi>();
    search(&mut headless, &window, "ext:jpg photo");
    api.invoke_search_left();
    search(&mut headless, &window, "");
    // As the field does: it holds the recent search whole, then tells Rust.
    api.set_text("ext:jpg photo".into());
    api.invoke_recent_chosen(0);
    assert_eq!(api.get_text(), "photo");
    assert_eq!(chips(&window), ["ext:jpg"]);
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

/// § 6.11: Back brings back the search's options with its text: «Photo» with Match case matches nothing.
#[test]
fn back_brings_the_search_options_back() {
    let (mut headless, window) = explore_c();
    let api = window.global::<FiltersApi>();
    api.set_match_case(true);
    search(&mut headless, &window, "Photo");
    let nav = window.global::<NavApi>();
    nav.invoke_go(Section::Overview);
    api.set_match_case(false);
    search(&mut headless, &window, "");
    nav.invoke_back();
    counted(&mut headless, &window);
    assert!(api.get_match_case());
    assert_eq!(api.get_passed_files(), 0, "the case still counts");
}

/// § 6.6: a search opens every folder on its way; once it ends, the folders are as they were before it.
#[test]
fn a_search_ended_puts_the_folders_back_as_they_were() {
    let (mut headless, window) = explore_c();
    let before = names(&window);
    search(&mut headless, &window, "photo");
    assert!(
        names(&window).contains(&"photo.jpg".to_owned()),
        "the search opened Users"
    );
    search(&mut headless, &window, "");
    assert_eq!(names(&window), before, "Users closed again");
}

/// A search keeps no tree alive: the scan it counted leaves memory when the drive is scanned again, even while another
/// tab is shown (Explore lets it go then, not when its tab comes back).
#[test]
fn a_search_lets_a_replaced_scan_go() {
    let (mut headless, window, walks) = explore_c_gated();
    search(&mut headless, &window, "photo");
    let drive = window.global::<FiltersApi>().get_drive().to_string();
    let old = explore::with_scan(&drive, |tree, _| Arc::downgrade(tree)).expect("the scan");
    walks.hold();
    let drives = window.global::<DrivesApi>();
    drives.invoke_scan_requested(tab(&window, 0));
    drives.set_current_index(D_TAB);
    headless.wait(PAST_BASE);
    walks.open();
    wait_until(&mut headless, || {
        tab(&window, 0).state == DriveScanState::Scanned
    });
    assert!(old.upgrade().is_none(), "the replaced tree is freed");
}

/// Rule 3: once the tree a search counted is edited, its old totals are read no more while it is counted again.
#[test]
fn an_edit_drops_the_old_totals_at_once() {
    let (mut headless, window) = explore_c();
    window
        .global::<ExploreApi>()
        .invoke_select(PAGEFILE_ROW, TableGesture::Only);
    headless.settle();
    search(&mut headless, &window, "photo");
    let drive = window.global::<FiltersApi>().get_drive().to_string();
    let pagefile = explore::selection(&drive);
    assert_eq!(filters::hidden_selected(&drive, &pagefile), pagefile);
    let tree = explore::with_scan(&drive, |tree, _| tree.clone()).expect("the scan");
    tree.write()
        .expect("the tree")
        .rename(pagefile[0], "pagefile.old");
    explore::refresh(&window, &drive);
    assert!(filters::totals(&drive).is_none(), "being counted again");
    assert!(filters::hidden_selected(&drive, &pagefile).is_empty());
    counted(&mut headless, &window);
    assert_eq!(
        filters::hidden_selected(&drive, &pagefile),
        pagefile,
        "counted on the edited tree"
    );
}

/// § 4.5: under a filter the side panel still lists «File ages» while the map is coloured by age.
#[test]
fn a_filter_keeps_the_file_ages_of_a_map_coloured_by_age() {
    let tree = dated_scan();
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitExploreHarness::new().expect("the harness compiles");
    slint::select_bundled_translation("en").expect("a bundled language");
    design_system::install(&harness);
    install_on(&harness);
    show_on(&harness, DATED_DRIVE, tree.clone(), None);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    set_colouring_on(&harness, Colouring::Age { now: 0 });
    headless.settle();
    let ages = || harness.global::<FileTypesApi>().get_ages();
    assert!(ages(), "«File ages» before the filter");
    let kept = {
        let read = tree.read().expect("the tree");
        let mut totals = FilteredTotals::default();
        totals.compute(&read, &small_files());
        Filtered {
            stats: totals.stats(&read),
            rows: Arc::new(RowFilter::new(&read, Arc::new(totals))),
            search: false,
        }
    };
    set_filter_on(&harness, DATED_DRIVE, Some(kept));
    headless.settle();
    assert!(ages(), "«File ages» under the filter");
}

/// The drive `dated_scan` is shown as.
const DATED_DRIVE: &str = "C:";
/// When `a.txt` was last modified, Unix seconds (2023-11-14): the scan has a date, so «Colours: Age» applies.
const MODIFIED: u32 = 1_700_000_000;
/// Smaller than `a.txt`, larger than `b.txt`.
const SMALL: u64 = 3_000_000;

/// `C:\` holding `a.txt` (6 MB, modified at `MODIFIED`) and `b.txt` (2 MB).
fn dated_scan() -> SharedTree {
    let mut tree = empty();
    let root = add(&mut tree, "C:\\", 0, 0, true);
    let a = add(&mut tree, "a.txt", root, 6_000_000, false);
    tree.mtime[a as usize] = MODIFIED;
    add(&mut tree, "b.txt", root, 2_000_000, false);
    tree.finish(root);
    Arc::new(RwLock::new(tree))
}

/// The files up to `SMALL`: `b.txt`.
fn small_files() -> Filter {
    Filter {
        size: 0..=SMALL,
        ..Filter::default()
    }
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
    assert_eq!(api.get_text(), "");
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
