//! The map's options off screen (`crates/ui/ui/screens/map-options.slint`, `src/explore_map.rs`, `docs/screens.md`
//! § 4.4 options menu): a shape chosen keeps the zoom; Rings and Layers, and a tab that is not a drive, disable «Free
//! space» with their reason; «Names» from None to All; the style and the options from the settings, and a choice kept
//! there; «Colours: Age» turning the side panel into «File ages» (§ 4.5), and shown as «File type» on a scan with no
//! date; the controls following what Rust writes after a click; «Change in Settings» closing the popup for Settings ›
//! Appearance. On Explore's test window over a small scan, and on the
//! main window for the settings (nothing saved to a file).

#![cfg(feature = "kit")]

mod support;

use std::sync::{Arc, RwLock};

use diskdome_core::{AGES, SharedTree};
use diskdome_treemap::{Colouring, MapStyle, Shape};
use diskdome_ui::design_system;
use diskdome_ui::explore::{self, install_on, show_on, zoom_to_on};
use diskdome_ui::explore_map::{
    self, DriveSpace, set_colouring_on, set_names_on, set_shape_on, use_free_space,
};
use diskdome_ui::generated::{
    Data, ExploreApi, FileTypesApi, KitExploreHarness, MainWindow, MapColouring, MapNamesChoice,
    MapShape, MapStyle as UiStyle, SettingsApi, SettingsSection,
};
use diskdome_ui::settings::{self, Settings};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{description, only, press_button};
use dome_ui_headless::waits::PAST_BASE;
use i_slint_backend_testing::{AccessibleRole, ElementHandle, ElementQuery};
use slint::{ComponentHandle, Model};
use support::table::{HEIGHT, WIDTH};
use support::tree::{add, empty};

/// The drive's figures a test gives the map (it is then on a drive): 4 MB free of 20 MB, while the scan holds 11 MB.
const SPACE: DriveSpace = DriveSpace {
    free: 4_000_000,
    capacity: 20_000_000,
};
/// When `a.txt` was last modified, Unix seconds (2023-11-14): the scan has a date, so «Colours: Age» can be chosen.
const MODIFIED: u32 = 1_700_000_000;

/// `C:\` holding `Users` (`a.txt` 6 MB, modified at `modified`, 0 for no date; `b.txt` 2 MB) and `notes.txt` (3 MB):
/// Users' entry is returned.
fn scan(modified: u32) -> (SharedTree, u32) {
    let mut tree = empty();
    let root = add(&mut tree, "C:\\", 0, 0, true);
    let users = add(&mut tree, "Users", root, 0, true);
    let a = add(&mut tree, "a.txt", users, 6_000_000, false);
    tree.mtime[a as usize] = modified;
    add(&mut tree, "b.txt", users, 2_000_000, false);
    add(&mut tree, "notes.txt", root, 3_000_000, false);
    tree.finish(root);
    (Arc::new(RwLock::new(tree)), users)
}

/// Explore's test window showing `scan(MODIFIED)` as C:, its map measured and drawn.
fn explore_window() -> (Headless, KitExploreHarness, u32) {
    explore_window_of(scan(MODIFIED))
}

/// Explore's test window showing `(tree, users)` as C:, its map measured and drawn.
fn explore_window_of((tree, users): (SharedTree, u32)) -> (Headless, KitExploreHarness, u32) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitExploreHarness::new().expect("the harness compiles");
    slint::select_bundled_translation("en").expect("a bundled language");
    design_system::install(&harness);
    install_on(&harness);
    show_on(&harness, "C:", tree, None);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness, users)
}

/// A click on the header's «⋯», and its popup risen into place.
fn open_options(headless: &mut Headless, harness: &KitExploreHarness) {
    press_button(headless, harness, "Map options");
    headless.wait(PAST_BASE);
    headless.settle();
}

/// The segments of the options' control named `control` («Shape», «Colours», «Names»), in their order.
fn segments(harness: &KitExploreHarness, control: &str) -> Vec<ElementHandle> {
    ElementQuery::from_root(harness)
        .match_accessible_role(AccessibleRole::RadioGroup)
        .match_accessible_label(control)
        .find_first()
        .expect("the options are open")
        .query_descendants()
        .match_accessible_role(AccessibleRole::RadioButton)
        .find_all()
}

/// The name of the segment `control` shows as chosen.
fn chosen(harness: &KitExploreHarness, control: &str) -> Option<String> {
    segments(harness, control)
        .into_iter()
        .find(|segment| segment.accessible_checked() == Some(true))
        .and_then(|segment| segment.accessible_label())
        .map(|label| label.to_string())
}

/// Whether the «Free space» box shows as ticked.
fn free_space_ticked(harness: &KitExploreHarness) -> Option<bool> {
    only(harness, "Free space", AccessibleRole::Checkbox).accessible_checked()
}

/// The «Free space» check box: whether it can be ticked, and what its tooltip says.
fn free_space_box(harness: &KitExploreHarness) -> (Option<bool>, String) {
    let found = only(harness, "Free space", AccessibleRole::Checkbox);
    (
        found.accessible_enabled(),
        description(harness, "Free space", AccessibleRole::Checkbox),
    )
}

/// § 4.4: a shape chosen draws the same zoom root, its breadcrumb unchanged.
#[test]
fn a_shape_chosen_keeps_the_zoom() {
    let (mut headless, harness, users) = explore_window();
    zoom_to_on(&harness, "C:", users);
    headless.settle();
    let trail = |harness: &KitExploreHarness| -> Vec<String> {
        let api = harness.global::<ExploreApi>();
        api.get_trail()
            .iter()
            .map(|item| item.text.to_string())
            .collect()
    };
    assert_eq!(trail(&harness), ["C:\\", "Users"]);
    for shape in [Shape::Rings, Shape::Layers, Shape::Rectangles] {
        set_shape_on(&harness, shape);
        headless.settle();
        assert_eq!(trail(&harness), ["C:\\", "Users"], "{shape:?}");
    }
    assert_eq!(
        harness.global::<ExploreApi>().get_map_shape(),
        MapShape::Rectangles
    );
}

/// § 4.4 «Free space · 4 MB · 20.0% of the drive»: the share is of the drive's capacity, not of the data scanned and the
/// free space together (4 of 15 MB would say 26.7%).
#[test]
fn the_free_space_share_is_of_the_drives_capacity() {
    let (mut headless, harness, _) = explore_window();
    use_free_space(|| Some(SPACE));
    let api = harness.global::<ExploreApi>();
    api.set_map_free_space(true);
    api.invoke_map_options_chosen();
    headless.settle();
    let detail = api
        .get_map_labels()
        .iter()
        .find(|label| label.text == "Free space")
        .map(|label| label.detail.to_string())
        .expect("the free-space block is named");
    assert!(detail.ends_with("20.0% of the drive"), "{detail}");
}

/// § 4.4: «Free space» is for a drive with the rectangles; Rings and Layers disable it, saying why.
#[test]
fn rings_and_layers_disable_free_space_with_their_reason() {
    let (mut headless, harness, _) = explore_window();
    use_free_space(|| Some(SPACE));
    set_shape_on(&harness, Shape::Rectangles);
    headless.settle();
    assert_eq!(free_space_box(&harness), (Some(true), String::new()));
    for shape in [Shape::Rings, Shape::Layers] {
        set_shape_on(&harness, shape);
        headless.settle();
        assert_eq!(
            free_space_box(&harness),
            (Some(false), "Not shown with Rings or Layers".to_owned()),
            "{shape:?}"
        );
    }
}

/// § 4.4 «Only for drives»: on a folder or a network path there is no free space to show.
#[test]
fn a_tab_that_is_not_a_drive_disables_free_space() {
    let (mut headless, harness, _) = explore_window();
    use_free_space(|| None);
    set_shape_on(&harness, Shape::Rectangles);
    headless.settle();
    assert_eq!(
        free_space_box(&harness),
        (Some(false), "Only for drives".to_owned())
    );
}

/// A click on «Free space» leaves the box following the option: what Rust writes after it (the settings) still shows.
#[test]
fn free_space_shows_rusts_choice_after_a_click() {
    let (mut headless, harness, _) = explore_window();
    use_free_space(|| Some(SPACE));
    set_shape_on(&harness, Shape::Rectangles);
    headless.settle();
    only(&harness, "Free space", AccessibleRole::Checkbox).invoke_accessible_default_action();
    headless.settle();
    assert_eq!(free_space_ticked(&harness), Some(true), "the click");
    harness.global::<ExploreApi>().set_map_free_space(false);
    headless.settle();
    assert_eq!(free_space_ticked(&harness), Some(false), "Rust's write");
}

/// A click on a segment of the options leaves the control following the option: Rust's later choice shows.
#[test]
fn the_options_show_rusts_choice_after_a_click() {
    let (mut headless, harness, _) = explore_window();
    open_options(&mut headless, &harness);
    let rings = segments(&harness, "Shape")
        .into_iter()
        .find(|segment| segment.accessible_label().as_deref() == Some("Rings"))
        .expect("a «Rings» segment");
    rings.invoke_accessible_default_action();
    headless.settle();
    assert_eq!(
        chosen(&harness, "Shape").as_deref(),
        Some("Rings"),
        "the click"
    );
    set_shape_on(&harness, Shape::Layers);
    headless.settle();
    assert_eq!(
        chosen(&harness, "Shape").as_deref(),
        Some("Layers"),
        "Rust's choice"
    );
}

/// § 4.7: «Colours: Age» kept from a scan with dates, on a scan with none the options show «File type», what the map is
/// drawn with; the choice stays for the next scan with dates.
#[test]
fn age_on_a_scan_with_no_date_shows_file_type() {
    let (mut headless, harness, _) = explore_window_of(scan(0));
    set_colouring_on(&harness, Colouring::Age { now: 0 });
    headless.settle();
    open_options(&mut headless, &harness);
    assert_eq!(chosen(&harness, "Colours").as_deref(), Some("File type"));
    assert_eq!(
        harness.global::<ExploreApi>().get_map_colouring(),
        MapColouring::Age,
        "the choice stays"
    );
}

/// § 4.4 «Names»: None leaves the map without names; All names at least as many items as Few.
#[test]
fn names_go_from_none_to_all() {
    let (mut headless, harness, _) = explore_window();
    let mut counts = Vec::new();
    for names in [
        MapNamesChoice::None,
        MapNamesChoice::Few,
        MapNamesChoice::All,
    ] {
        set_names_on(&harness, names);
        headless.settle();
        counts.push(harness.global::<ExploreApi>().get_map_labels().row_count());
    }
    assert_eq!(counts[0], 0, "None");
    assert!(counts[1] > 0, "Few names the largest");
    assert!(counts[2] >= counts[1], "All names at least as many");
}

/// The main window with the map's options installed from settings saved with Cushion and Rings (nothing saved to a
/// file).
fn main_window() -> (Headless, MainWindow) {
    let headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let window = MainWindow::new().expect("the main window compiles");
    let saved = Settings {
        map_style: MapStyle::Cushion,
        map_shape: Shape::Rings,
        ..Settings::default()
    };
    settings::install(&window, saved, None);
    explore::install(&window);
    explore_map::install(&window);
    (headless, window)
}

/// The map's style and options come from the settings (`Data.style`, § 4.4).
#[test]
fn the_settings_give_the_style_and_the_options() {
    let (_headless, window) = main_window();
    assert_eq!(window.global::<Data>().get_style(), UiStyle::Cushion);
    let api = window.global::<ExploreApi>();
    assert_eq!(api.get_map_style(), UiStyle::Cushion);
    assert_eq!(api.get_map_shape(), MapShape::Rings);
}

/// A choice of the map's options is kept in the settings.
#[test]
fn a_choice_is_kept_in_the_settings() {
    let (_headless, window) = main_window();
    explore_map::set_shape(&window, Shape::Layers);
    assert_eq!(settings::current(&window).map_shape, Shape::Layers);
}

/// § 4.5 «Colours: Age»: the side panel turns into «File ages», its six buckets, and back to the file types.
#[test]
fn age_turns_the_side_panel_into_six_age_buckets() {
    let (mut headless, harness, _) = explore_window();
    let panel = |harness: &KitExploreHarness| {
        let api = harness.global::<FileTypesApi>();
        (api.get_ages(), api.get_rows().row_count())
    };
    let types = panel(&harness).1;
    set_colouring_on(&harness, Colouring::Age { now: 0 });
    headless.settle();
    assert_eq!(panel(&harness), (true, AGES), "the six age buckets");
    let title = harness
        .global::<FileTypesApi>()
        .get_columns()
        .row_data(0)
        .map(|c| c.title.to_string());
    assert_eq!(title.as_deref(), Some("Age"));
    set_colouring_on(&harness, Colouring::Category);
    headless.settle();
    assert_eq!(panel(&harness), (false, types), "the file types again");
}

/// § 4.4: «Change in Settings» closes the popup and opens Settings › Appearance (§ 6.10).
#[test]
fn change_in_settings_closes_the_popup_for_appearance() {
    let (mut headless, harness, _users) = explore_window();
    open_options(&mut headless, &harness);
    press_button(&mut headless, &harness, "Change in Settings");
    headless.wait(PAST_BASE);
    let settings = harness.global::<SettingsApi>();
    assert!(settings.get_shown());
    assert_eq!(settings.get_section(), SettingsSection::Appearance);
    assert_eq!(
        only(&harness, "Map options", AccessibleRole::Button).accessible_expanded(),
        Some(false),
        "the popup closed"
    );
}
