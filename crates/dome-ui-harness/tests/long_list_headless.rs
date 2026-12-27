//! A long list off screen (`crates/dome-ui/ui/components/menu/menu-list.slint`), on its test window
//! `KitLongListHarness`: a list of two thousand entries builds only the rows in view, End reaches its last entry, a
//! Select opens on a chosen entry far down its list, and opening a Combobox and typing in it are timed: run with
//! `--nocapture` to read the times, the measure of a long list before and after it drew only its rows in view. A row
//! says its place among all the entries and the list their whole count.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::time::Instant;

dome_ui_harness::test_window!("kit-long-list-harness");

use crate::generated::{KitLongListHarness, KitLongListProbe, MenuEntry};
use dome_ui_headless::Headless;
use dome_ui_headless::access::only;
use dome_ui_headless::waits::PAST_BASE;
use i_slint_backend_testing::{AccessibleRole, ElementQuery};
use slint::platform::Key;
use slint::{ComponentHandle, Model, ModelNotify, ModelPeer, ModelRc, ModelTracker, SharedString};

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// How many entries the lists hold: a drive's extensions, a long folder.
const ENTRIES: usize = 2000;
/// `Size.control` at normal density: the closed lists are normal buttons.
const CONTROL: f32 = 28.0;
/// `Size.menu-item` at normal density.
const ROW: f32 = 24.0;
/// A point inside a button, away from its edge.
const BUTTON_X: f32 = 40.0;
/// The rows a list builds at most: those within the window's height of its scroll, and the one cut at that end.
const ROWS_BUILT: usize = (HEIGHT as f32 / ROW) as usize + 1;
/// The Select's chosen entry, far down the list.
const FAR_DOWN: i32 = 1500;

/// The lists' entries, noting each row a Slint binding reads (`entries[i]` goes through `track_row_data_changes`): the
/// rows a list builds. Rust's walk (`MenuNav`) reads rows without it.
struct Watched {
    rows: Vec<MenuEntry>,
    notify: ModelNotify,
    read: RefCell<BTreeSet<usize>>,
}

impl ModelTracker for Watched {
    fn attach_peer(&self, peer: ModelPeer) {
        self.notify.attach_peer(peer);
    }

    fn track_row_count_changes(&self) {
        self.notify.track_row_count_changes();
    }

    fn track_row_data_changes(&self, row: usize) {
        self.read.borrow_mut().insert(row);
        self.notify.track_row_data_changes(row);
    }
}

impl Model for Watched {
    type Data = MenuEntry;

    fn row_count(&self) -> usize {
        self.rows.len()
    }

    fn row_data(&self, row: usize) -> Option<MenuEntry> {
        self.rows.get(row).cloned()
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        self
    }
}

/// The harness shown off screen, every list holding «Item 0» to «Item 1999», and those entries.
fn shown() -> (Headless, KitLongListHarness, Rc<Watched>) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitLongListHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    let entries = Rc::new(Watched {
        rows: (0..ENTRIES)
            .map(|index| MenuEntry {
                label: SharedString::from(format!("Item {index}")),
                ..Default::default()
            })
            .collect(),
        notify: ModelNotify::default(),
        read: RefCell::default(),
    });
    harness
        .global::<KitLongListProbe>()
        .set_entries(ModelRc::from(entries.clone()));
    harness.show().expect("the harness shows off screen");
    headless.frame();
    (headless, harness, entries)
}

/// A click on the Combobox's button.
fn click_combobox(headless: &mut Headless, harness: &KitLongListHarness) {
    headless.click(harness.get_combobox_x() + BUTTON_X, CONTROL / 2.0);
}

/// Whether the row named `label` is the highlighted one; the test fails unless exactly one row has that name.
fn highlighted(harness: &KitLongListHarness, label: &str) -> Option<bool> {
    only(harness, label, AccessibleRole::ListItem).accessible_item_selected()
}

/// The menu's list of two thousand entries reads only the rows it builds: those in view.
#[test]
fn a_long_list_builds_only_the_rows_in_view() {
    let (mut headless, harness, entries) = shown();
    headless.click(BUTTON_X, harness.get_menu_y() + CONTROL / 2.0);
    headless.wait(PAST_BASE);
    assert!(harness.get_menu_open(), "a click opens the menu");

    let built = entries.read.borrow().len();
    assert!(
        built > 0 && built <= ROWS_BUILT,
        "{built} rows read of {ENTRIES}, at most {ROWS_BUILT}"
    );
}

/// End brings the last entry into view, built and highlighted, though it was never in view before.
#[test]
fn end_reaches_the_last_of_two_thousand_entries() {
    let (mut headless, harness, _) = shown();
    click_combobox(&mut headless, &harness);
    headless.wait(PAST_BASE);

    headless.key(Key::End);
    assert_eq!(highlighted(&harness, "Item 1999"), Some(true));
}

/// The Select opens on its chosen entry, far down the list: built and highlighted.
#[test]
fn a_select_opens_on_its_chosen_entry_far_down() {
    let (mut headless, harness, _) = shown();
    harness
        .global::<KitLongListProbe>()
        .set_chosen_index(FAR_DOWN);
    headless.frame();

    headless.click(BUTTON_X, CONTROL / 2.0);
    headless.wait(PAST_BASE);
    assert!(harness.get_select_open(), "a click opens the list");
    assert_eq!(highlighted(&harness, "Item 1500"), Some(true));
}

/// Opening the list and each letter typed into its search, by the wall's clock: printed, not compared (the machines
/// differ). The search ends on the one entry it names.
#[test]
fn opening_and_typing_in_two_thousand_entries_is_timed() {
    let (mut headless, harness, _) = shown();

    let started = Instant::now();
    click_combobox(&mut headless, &harness);
    headless.settle();
    let opening = started.elapsed();
    assert!(harness.get_combobox_open(), "a click opens the list");

    let typing: Vec<_> = "1999"
        .chars()
        .map(|letter| {
            let started = Instant::now();
            headless.type_text(&letter.to_string());
            headless.settle();
            started.elapsed()
        })
        .collect();
    println!("{ENTRIES} entries: opening {opening:?}, typing «1999» {typing:?}");

    headless.wait(PAST_BASE);
    assert_eq!(
        highlighted(&harness, "Item 1999"),
        Some(true),
        "the search leaves the one entry it names, highlighted"
    );
}

/// A screen reader hears a row's place among all the entries and the list's whole count, not the few rows built: after
/// End, the last entry is 1999 of 2000.
#[test]
fn a_long_list_says_each_rows_place_among_all_its_entries() {
    let (mut headless, harness, _) = shown();
    click_combobox(&mut headless, &harness);
    headless.wait(PAST_BASE);

    headless.key(Key::End);
    assert_eq!(
        only(&harness, "Item 1999", AccessibleRole::ListItem).accessible_item_index(),
        Some(ENTRIES - 1),
        "the last row's place among the entries"
    );
    let lists = ElementQuery::from_root(&harness)
        .match_accessible_role(AccessibleRole::List)
        .match_predicate(|list| list.accessible_item_count() == Some(ENTRIES))
        .find_all();
    assert_eq!(lists.len(), 1, "the open list counts every entry");
}
