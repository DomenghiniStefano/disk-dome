//! The Filters panel and the saved filters (`crates/ui/ui/screens/filter-panel.slint`, `src/filter_panel.rs`,
//! `src/saved_filters.rs`, `docs/screens.md` § 6.6) in the main window over the fake C: (`support/scan.rs`: `photo.jpg`
//! of 2 GiB, `pagefile.sys` of 1 GiB): a change applies at once, one choice is enough within a group and every group
//! must hold, the panel, the chips and the written text say one filter, Ctrl+Shift+F opens and closes it, a chip of the
//! bar opens its group, the ready filters come once, and a saved filter is saved, chosen, renamed and deleted with
//! «Undo». The settings stay in the window: the tests save no file.

#![cfg(feature = "kit")]

mod support;

use diskdome_ui::commands::{self, Command};
use diskdome_ui::generated::{
    ExploreApi, FilterGroup, FilterPanelApi, FiltersApi, MainWindow, NavApi, NoticeApi, NoticeWhat,
    Section, TableTreeAction,
};
use dome_ui_headless::Headless;
use dome_ui_headless::waits::PAST_BASE;
use slint::platform::Key;
use slint::{ComponentHandle, Model};
use support::scan::{USERS_ROW, open_main, scan_to_the_end, wait_until};
use support::table::cell_text;

/// The categories' places in the panel (`FileCategory::ALL`).
const IMAGE: i32 = 1;
const SYSTEM: i32 = 10;
/// The size choices' places: Any, ≥ 100 MB, ≥ 1 GB.
const ANY: i32 = 0;
const OVER_1_GB: i32 = 2;
/// How many filters come ready (§ 6.6 «Saved filters»).
const READY: usize = 3;

/// C: scanned to its end and shown in Explore, Users open. A filter opens no folder (§ 6.6 «What changes»: nothing
/// moves; only a search opens the folders on its way), so `photo.jpg` is a row only once Users is open.
fn panel_on_c() -> (Headless, MainWindow) {
    let (mut headless, window, _walks) = open_main();
    scan_to_the_end(&mut headless, &window, 0);
    window.global::<NavApi>().invoke_go(Section::Explore);
    window
        .global::<ExploreApi>()
        .invoke_tree_requested(USERS_ROW, TableTreeAction::Expand);
    headless.wait(PAST_BASE);
    (headless, window)
}

/// Waits for the count the last change asked for.
fn applied(headless: &mut Headless, window: &MainWindow) {
    let api = window.global::<FiltersApi>();
    wait_until(headless, || !api.get_busy());
    headless.wait(PAST_BASE);
}

/// The tab's chips, as written.
fn written(window: &MainWindow) -> Vec<String> {
    let chips = window.global::<FiltersApi>().get_chips();
    chips.iter().map(|chip| chip.text.to_string()).collect()
}

/// Whether Explore lists a row named `name`.
fn listed(window: &MainWindow, name: &str) -> bool {
    let rows = window.global::<ExploreApi>().get_rows();
    rows.iter().any(|row| cell_text(&row, 0) == name)
}

fn saved(window: &MainWindow) -> Vec<String> {
    let names = window.global::<FilterPanelApi>().get_saved();
    names.iter().map(|name| name.to_string()).collect()
}

/// § 6.6: a category chosen in the panel applies at once, as its chip.
#[test]
fn a_change_in_the_panel_applies_at_once() {
    let (mut headless, window) = panel_on_c();
    let api = window.global::<FilterPanelApi>();
    api.invoke_category_toggled(IMAGE, true);
    applied(&mut headless, &window);
    assert_eq!(written(&window), ["type:image"]);
    assert!(listed(&window, "photo.jpg"));
    assert!(!listed(&window, "pagefile.sys"));
    assert!(
        api.get_categories()
            .row_data(1)
            .is_some_and(|chip| chip.checked)
    );
}

/// § 6.6 Rules: Images or System is enough within Type; ≥ 1 GB must hold too.
#[test]
fn one_choice_is_enough_within_a_group_and_every_group_must_hold() {
    let (mut headless, window) = panel_on_c();
    let api = window.global::<FilterPanelApi>();
    api.invoke_category_toggled(IMAGE, true);
    api.invoke_category_toggled(SYSTEM, true);
    applied(&mut headless, &window);
    assert_eq!(written(&window), ["type:image,system"]);
    assert!(listed(&window, "photo.jpg") && listed(&window, "pagefile.sys"));
    api.invoke_size_chosen(OVER_1_GB);
    applied(&mut headless, &window);
    assert_eq!(written(&window), ["type:image,system", "size:>1GB"]);
    assert!(listed(&window, "photo.jpg"));
    assert!(!listed(&window, "pagefile.sys"), "1 GiB is not over 1 GB");
}

/// § 6.6: a filter written in the field shows in the panel, and the panel's change rewrites the chip.
#[test]
fn the_panel_the_chips_and_the_written_text_agree() {
    let (mut headless, window) = panel_on_c();
    let filters = window.global::<FiltersApi>();
    filters.set_text("size:>1GB".into());
    assert!(filters.invoke_chip_requested("size:>1GB".into()));
    applied(&mut headless, &window);
    let api = window.global::<FilterPanelApi>();
    assert_eq!(api.get_size_index(), OVER_1_GB);
    assert_eq!(api.get_size_from(), "1GB");
    assert!(api.invoke_size_typed("500 MB".into(), "4 GB".into()));
    applied(&mut headless, &window);
    assert_eq!(written(&window), ["size:500MB..4GB"]);
    assert_eq!(api.get_size_index(), -1, "a span of the fields");
    assert!(!api.invoke_size_typed("big".into(), String::new().into()));
    api.invoke_size_chosen(ANY);
    applied(&mut headless, &window);
    assert!(written(&window).is_empty());
}

/// § 6.6 Keyboard, § 6.13: Ctrl+Shift+F waits for a scan, then opens and closes the panel; inside it, the panel hears
/// the same keys.
#[test]
fn ctrl_shift_f_opens_and_closes_the_panel() {
    let (mut headless, window) = panel_on_c();
    assert!(commands::state(&window, Command::Filters).enabled);
    let api = window.global::<FilterPanelApi>();
    let asked = api.get_toggle_asked();
    headless.chord(&[Key::Control, Key::Shift], "F");
    headless.settle();
    assert_eq!(api.get_toggle_asked(), asked + 1);
    assert!(api.invoke_toggles("F".into(), true, false, true, false));
    assert!(!api.invoke_toggles("F".into(), true, false, false, false));
}

/// § 6.6 Filter bar: a click on a chip opens the panel at its group.
#[test]
fn a_chip_of_the_bar_opens_its_group() {
    let (mut headless, window) = panel_on_c();
    let api = window.global::<FilterPanelApi>();
    api.invoke_category_toggled(IMAGE, true);
    api.invoke_size_chosen(OVER_1_GB);
    applied(&mut headless, &window);
    let asked = api.get_open_asked();
    api.invoke_bar_chip_clicked(1);
    assert_eq!(api.get_open_group(), FilterGroup::Size);
    assert_eq!(api.get_open_asked(), asked + 1);
}

/// § 6.6 Keyboard: the panel opened at Attributes puts the keys on the first row, so → chooses «Only» there. The chip
/// is on System (the second row), so the keys on another row would change another chip.
#[test]
fn an_attribute_chip_opens_the_panel_on_the_first_row() {
    let (mut headless, window) = panel_on_c();
    let filters = window.global::<FiltersApi>();
    filters.set_text("attr:system".into());
    assert!(filters.invoke_chip_requested("attr:system".into()));
    applied(&mut headless, &window);
    window.global::<FilterPanelApi>().invoke_bar_chip_clicked(0);
    headless.wait(PAST_BASE);
    headless.key(Key::RightArrow);
    applied(&mut headless, &window);
    let chips = written(&window);
    assert!(chips.contains(&"attr:hidden".to_string()), "{chips:?}");
    assert!(chips.contains(&"attr:system".to_string()), "{chips:?}");
}

/// § 6.6 Saved filters: three come ready, and one chosen replaces the active filters and is marked.
#[test]
fn a_ready_filter_chosen_replaces_the_filters() {
    let (mut headless, window) = panel_on_c();
    assert_eq!(
        saved(&window),
        ["Large files", "Large and old", "Videos and photos"]
    );
    let api = window.global::<FilterPanelApi>();
    api.invoke_category_toggled(SYSTEM, true);
    applied(&mut headless, &window);
    api.invoke_saved_chosen(0);
    applied(&mut headless, &window);
    assert_eq!(written(&window), ["size:>1GB"]);
    assert_eq!(api.get_saved_active(), 0);
}

/// § 6.6 Saved filters: the active filters saved under a name, renamed, then deleted, and «Undo» puts it back.
#[test]
fn a_saved_filter_is_saved_renamed_and_deleted_with_undo() {
    let (mut headless, window) = panel_on_c();
    let api = window.global::<FilterPanelApi>();
    api.invoke_category_toggled(IMAGE, true);
    applied(&mut headless, &window);
    api.invoke_save_requested("Pictures".into());
    assert_eq!(saved(&window).len(), READY + 1);
    assert_eq!(api.get_saved_active(), 3);
    api.invoke_saved_renamed(3, "Photos".into());
    assert_eq!(saved(&window)[3], "Photos");
    api.invoke_saved_removed(3);
    assert_eq!(saved(&window).len(), READY);
    let notices = window.global::<NoticeApi>();
    let notice = notices.get_notice();
    assert_eq!(notice.what, NoticeWhat::SavedFilterDeleted);
    assert_eq!(notice.name, "Photos");
    notices.invoke_acted(notice);
    assert_eq!(saved(&window)[3], "Photos");
    assert_eq!(api.get_saved_active(), 3);
}

/// § 6.6 Owner: a walk keeps no owner, so the group says it is not available.
#[test]
fn a_walk_has_no_owners_to_choose() {
    let (_headless, window) = panel_on_c();
    let api = window.global::<FilterPanelApi>();
    assert!(!api.get_owners_known());
    assert_eq!(api.get_owners().row_count(), 1, "«All owners» alone");
}
