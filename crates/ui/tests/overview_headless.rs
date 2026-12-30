//! The Overview (`crates/ui/ui/screens/overview.slint`, `src/overview.rs`, `docs/screens.md` § 4.5 «Overview», § 6.11)
//! in the main window over fake drives (`support/scan.rs`) whose walks find `drive`: the headline says how full the
//! drive is, its two biggest file types and what can be freed; «You can free» is Clean-up's own total
//! (`cleanup::can_free_total`); Windows' space shows on the system drive only; no control of the screen deletes, moves or
//! renames; a «Show» drills into Explore with its item selected, a place too, a file type highlights itself in Explore's
//! map; a Windows' space button opens its tool (the silent opener); the small map is drawn; a filter counts again; a
//! closed tab lets its tree go.

#![cfg(feature = "kit")]

mod support;

use std::sync::Arc;

use diskdome_core::cleanup::{can_free_total, groups};
use diskdome_core::views::places;
use diskdome_core::{FileCategory, Tree};
use diskdome_platform::windows_tools::WindowsTool;
use diskdome_ui::explore;
use diskdome_ui::explore_tree::read;
use diskdome_ui::file_types::Highlight;
use diskdome_ui::generated::{
    Drive, DrivesApi, ExploreApi, ExploreView, FiltersApi, MainWindow, NavApi, OverviewApi, Section,
};
use diskdome_ui::table_cells::{percent_text, size_text};
use diskdome_ui::test_tree::CLUSTER;
use dome_ui_headless::Headless;
use dome_ui_headless::access::named;
use dome_ui_headless::waits::PAST_BASE;
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::platform::PointerEventButton;
use slint::{ComponentHandle, Model};
use support::scan::{CAPACITY, FREE, GIB, WIDTH, open_main_with, scan_to_the_end, tab, wait_until};
use support::shell::fake_shell;
use support::tree::{add, empty};

/// The project's `node_modules`: many one-byte files, each taking a whole cluster, so its size on disk (what Clean-up
/// frees) is far from its size.
const MODULES: u64 = 1000;
const VIDEO: u64 = 3 * GIB;
const ARCHIVE: u64 = 2 * GIB;
/// A window tall enough for the whole Overview: the accessibility tree skips what its scroll area clips away, and
/// Windows' space is its last row.
const WHOLE_OVERVIEW: u32 = 3000;

/// What a walk of `root` finds: a project whose `node_modules` Clean-up rebuilds (`package.json` and a lockfile beside
/// it), a 3 GB video, a 2 GB archive, and Windows' page and hibernation files with its WinSxS.
fn drive(root: &str) -> Tree {
    let mut tree = empty();
    let top = add(&mut tree, root, 0, 0, true);
    let users = add(&mut tree, "Users", top, 0, true);
    let project = add(&mut tree, "project", users, 0, true);
    add(&mut tree, "package.json", project, 1, false);
    add(&mut tree, "package-lock.json", project, 1, false);
    let modules = add(&mut tree, "node_modules", project, 0, true);
    for n in 0..MODULES {
        add(&mut tree, &format!("m{n}.js"), modules, 1, false);
    }
    add(&mut tree, "film.mkv", users, VIDEO, false);
    add(&mut tree, "backup.zip", users, ARCHIVE, false);
    add(&mut tree, "pagefile.sys", top, GIB, false);
    add(&mut tree, "hiberfil.sys", top, GIB / 2, false);
    let windows = add(&mut tree, "Windows", top, 0, true);
    let sxs = add(&mut tree, "WinSxS", windows, 0, true);
    add(&mut tree, "a.dll", sxs, GIB / 8, false);
    tree.finish(top);
    tree
}

/// The main window with C: scanned to its end, its Overview counted.
fn overview_of_c() -> (Headless, MainWindow) {
    let (mut headless, window, _walks) = open_main_with(drive);
    scan_to_the_end(&mut headless, &window, 0);
    wait_for_count(&mut headless, &window, "C:");
    (headless, window)
}

/// Lets the Overview's worker count `drive`'s figures.
fn wait_for_count(headless: &mut Headless, window: &MainWindow, drive: &str) {
    let api = window.global::<OverviewApi>();
    wait_until(headless, || api.get_counted() && api.get_drive() == drive);
    headless.wait(PAST_BASE);
}

/// The names Explore shows selected on C:, checked to be the section shown.
fn selected_in_explore(window: &MainWindow) -> Vec<String> {
    assert_eq!(window.global::<NavApi>().get_section(), Section::Explore);
    explore::with_scan("C:", |tree, _| {
        let tree = read(tree);
        explore::selection("C:")
            .iter()
            .map(|&entry| tree.name(entry).to_owned())
            .collect()
    })
    .expect("C:'s scan")
}

/// The Overview's buttons, as a screen reader finds them.
fn buttons(window: &MainWindow) -> Vec<ElementHandle> {
    ElementHandle::find_by_element_type_name(window, "OverviewScreen")
        .next()
        .expect("the Overview is shown")
        .query_descendants()
        .match_accessible_role(AccessibleRole::Button)
        .find_all()
}

/// § 4.5: «C: is 70 % full: 670 GB used, 284 free. The biggest things are games (129 GB) and archives (104 GB). You
/// can free up to 182 GB without touching personal files.», with Windows' figures of the drive, the two largest file
/// types and Clean-up's total: the modules' clusters.
#[test]
fn the_headline_says_how_full_the_biggest_things_and_what_can_be_freed() {
    let (_headless, window) = overview_of_c();
    let used = CAPACITY - FREE;
    let headline = format!(
        "C: is {} full: {} used, {} free. The biggest things are video ({}) and archives ({}). You can free up to {} \
         without touching personal files.",
        percent_text(used, CAPACITY),
        size_text(used as f64),
        size_text(FREE as f64),
        size_text(VIDEO as f64),
        size_text(ARCHIVE as f64),
        size_text((MODULES * u64::from(CLUSTER)) as f64),
    );
    assert_eq!(
        named(&window, &headline, AccessibleRole::Text).len(),
        1,
        "{headline}"
    );
}

/// § 4.5 / § 6.8: «You can free» is Clean-up's header, through its one function on the same scan.
#[test]
fn you_can_free_is_clean_ups_total() {
    let (_headless, window) = overview_of_c();
    let tree = drive("C:\\");
    let user = diskdome_platform::places::user_places("C:\\");
    let now = u32::try_from(diskdome_ui::scan_time::now()).expect("a date in u32");
    let total = can_free_total(&groups(&tree, tree.root, &user, now, None), 0);
    assert_eq!(total, MODULES * u64::from(CLUSTER), "the modules' clusters");
    let summary = format!("up to {}", size_text(total as f64));
    assert_eq!(
        named(&window, &summary, AccessibleRole::Text).len(),
        1,
        "the card's key number: {summary}"
    );
}

/// § 4.5, § 4.7: Windows' space on the system drive (C:), not on D:.
#[test]
fn windows_space_shows_on_the_system_drive_only() {
    let (mut headless, window) = overview_of_c();
    headless.resize(WIDTH, WHOLE_OVERVIEW);
    headless.settle();
    let card =
        |window: &MainWindow| named(window, "Windows' space", AccessibleRole::Groupbox).len();
    assert_eq!(card(&window), 1, "C: runs Windows");
    assert_eq!(
        named(&window, "Largest files", AccessibleRole::Groupbox).len(),
        1,
        "the Overview's cards are in view, so D:'s 0 below means something"
    );

    scan_to_the_end(&mut headless, &window, 1);
    window.global::<DrivesApi>().set_current_index(2);
    wait_for_count(&mut headless, &window, "D:");
    assert_eq!(window.global::<NavApi>().get_section(), Section::Overview);
    assert_eq!(card(&window), 0, "D: does not");
}

/// Rule 3: the Overview only navigates and opens Windows' tools; nothing on it deletes, moves or renames.
#[test]
fn no_control_of_the_overview_deletes() {
    let (_headless, window) = overview_of_c();
    let labels: Vec<String> = buttons(&window)
        .iter()
        .filter_map(|button| button.accessible_label())
        .map(|label| label.to_string())
        .collect();
    assert!(
        labels.iter().any(|label| label == "Free up space…"),
        "the screen's buttons are found: {labels:?}"
    );
    for word in ["Delete", "Move", "Rename", "Remove", "Empty"] {
        assert!(
            labels.iter().all(|label| !label.contains(word)),
            "no {word}: {labels:?}"
        );
    }
}

/// § 6.11: «Show» on Rebuildable folders opens Explore with the group's largest item selected.
#[test]
fn show_drills_into_explore_with_the_item_selected() {
    let (mut headless, window) = overview_of_c();
    let show = buttons(&window)
        .into_iter()
        .find(|button| {
            button
                .accessible_label()
                .is_some_and(|label| label == "Show")
        })
        .expect("the first group's «Show»");
    show.mock_single_click(PointerEventButton::Left);
    headless.settle();
    assert_eq!(selected_in_explore(&window), ["node_modules"]);
}

/// § 4.5: a button of Windows' space opens its own tool of Windows, here through the fake shell.
#[test]
fn a_windows_space_button_opens_its_tool() {
    let (mut headless, window) = overview_of_c();
    let heard = fake_shell();
    let button = buttons(&window)
        .into_iter()
        .find(|button| {
            button
                .accessible_label()
                .is_some_and(|label| label == "Power options")
        })
        .expect("the hibernation file's «Power options»");
    button.mock_single_click(PointerEventButton::Left);
    headless.settle();
    assert_eq!(heard.borrow().tools, [WindowsTool::PowerOptions]);
}

/// § 4.5: the small map is drawn at its card's size.
#[test]
fn the_small_map_is_drawn() {
    let (_headless, window) = overview_of_c();
    let size = window.global::<OverviewApi>().get_map_buffer().size();
    assert!(size.width > 0 && size.height > 0, "{size:?}");
}

/// § 6.6: a search counts the Overview again, on what passes: «film» leaves one largest file.
#[test]
fn a_filter_counts_again() {
    let (mut headless, window) = overview_of_c();
    let api = window.global::<OverviewApi>();
    assert!(api.get_files().row_count() > 1, "every file before");
    let filters = window.global::<FiltersApi>();
    filters.set_text("film".into());
    filters.invoke_search_requested("film".into());
    wait_until(&mut headless, || api.get_files().row_count() == 1);
    assert_eq!(
        api.get_files().row_data(0).expect("film.mkv").name,
        "film.mkv"
    );
}

/// § 4.5: a file type of the bar opens Explore's map with the category highlighted, the search left as it was.
#[test]
fn a_file_type_highlights_itself_in_the_map() {
    let (mut headless, window) = overview_of_c();
    window.global::<OverviewApi>().invoke_category_activated(0);
    headless.settle();
    assert_eq!(window.global::<NavApi>().get_section(), Section::Explore);
    assert_eq!(window.global::<ExploreApi>().get_view(), ExploreView::Map);
    assert_eq!(
        explore::highlighted("C:"),
        Some(Highlight::Category(FileCategory::Video)),
        "the largest file type"
    );
    assert_eq!(window.global::<FiltersApi>().get_text(), "");
}

/// § 4.5, § 6.11: a folder of Where the space goes opens Explore with it selected.
#[test]
fn a_place_drills_into_explore_with_it_selected() {
    let (mut headless, window) = overview_of_c();
    let tree = drive("C:\\");
    let first = places(&tree, tree.root, None).where_space_goes[0];
    window.global::<OverviewApi>().invoke_place_activated(0);
    headless.settle();
    assert_eq!(selected_in_explore(&window), [tree.name(first)]);
}

/// § 6.13 «Close tab»: a closed tab's scan leaves memory, the Overview's small map and count included.
#[test]
fn a_closed_tab_lets_its_tree_go() {
    let (mut headless, window, _walks) = open_main_with(drive);
    scan_to_the_end(&mut headless, &window, 1);
    let drives = window.global::<DrivesApi>();
    drives.get_tabs().set_row_data(
        1,
        Drive {
            closable: true,
            ..tab(&window, 1)
        },
    );
    drives.set_current_index(2);
    wait_for_count(&mut headless, &window, "D:");
    let tree = explore::with_scan("D:", |tree, _| Arc::downgrade(tree)).expect("D:'s scan");
    drives.invoke_close_requested(2);
    wait_until(&mut headless, || tree.upgrade().is_none());
}
