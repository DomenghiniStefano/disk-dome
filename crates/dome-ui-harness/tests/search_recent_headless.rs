//! The SearchField's recent searches off screen (`crates/dome-ui/ui/components/search-field/search-field.slint`), on
//! its test window `KitSearchRecentHarness`: the empty field taking the focus lists the owner's recent searches, a field
//! without any opens nothing; typing hides them and emptying the text shows them again; ↓ and Enter, or a click on a
//! row, write one in the field and search at once; Delete on the highlighted row asks the owner to drop it and the
//! highlight stays on the row that takes its place (the new last one when the last went); a row's `x` drops it without
//! choosing it; Esc closes the list and ↓ opens it again.
//!
//! `DISKDOME_KIT_SHOTS=<folder>` also saves the list open.

use crate::generated::{KitSearchRecentHarness, KitSearchRecentProbe};
use dome_ui_headless::Headless;
use dome_ui_headless::waits::PAST_BASE;
use slint::platform::Key;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

dome_ui_harness::test_window!("kit-search-recent-harness");

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// `docs/slint.md` › Sizes and density at normal density: the field (`control`) and a menu row (`menu-item`).
const BOX: f32 = 28.0;
const ROW: f32 = 24.0;
/// From the field's bottom to the list's first row: `popup-gap` 4, the frame's 1 px edge, `menu-pad` 4
/// (`crates/dome-ui/ui/components/menu/menu-frame.slint`).
const LIST_TOP: f32 = 9.0;
/// Over a row's label, away from the edges.
const TEXT_X: f32 = 60.0;
/// A row's `x` centre from the field's end: the frame's edge 1 and `menu-pad` 4, the row's `item-pad-x` 8, half the
/// `dismiss-sm` 16 button (the list is as wide as the field: its rows are short).
const REMOVE_FROM_END: f32 = 1.0 + 4.0 + 8.0 + 8.0;
/// The recent searches the test window starts with, newest first.
const RECENT: [&str; 3] = ["holiday", "size:>1GB", "ext:mp4"];

/// The prefix of this test's shots (`Headless::save_shot`).
const SHOTS: &str = "search-recent";

/// The test window, shown off screen.
fn window() -> (Headless, KitSearchRecentHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitSearchRecentHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

/// A click on the field's text, then the list's rise.
fn focus_field(headless: &mut Headless, harness: &KitSearchRecentHarness) {
    headless.click(
        harness.get_field_x() + TEXT_X,
        harness.get_field_y() + BOX / 2.0,
    );
    headless.settle();
    headless.wait(PAST_BASE);
}

/// The centre of the list's row `index` (0 the section title, then the recent searches) at `x` from the field's start.
fn row(harness: &KitSearchRecentHarness, index: usize, x: f32) -> (f32, f32) {
    let top = harness.get_field_y() + BOX + LIST_TOP + ROW * index as f32;
    (harness.get_field_x() + x, top + ROW / 2.0)
}

/// The owner's list after it dropped a search.
fn set_recent(harness: &KitSearchRecentHarness, recent: &[&str]) {
    let texts: Vec<SharedString> = recent.iter().map(|&text| text.into()).collect();
    harness
        .global::<KitSearchRecentProbe>()
        .set_recent(ModelRc::new(VecModel::from(texts)));
}

#[test]
fn the_focus_on_the_empty_field_lists_the_recent_searches() {
    let (mut headless, harness) = window();
    focus_field(&mut headless, &harness);
    assert!(harness.get_field_focus());
    assert!(
        harness.get_field_open(),
        "the focus opens the recent searches"
    );
    headless.save_shot(SHOTS, "open");
}

#[test]
fn a_field_without_recent_searches_opens_nothing() {
    let (mut headless, harness) = window();
    headless.click(
        harness.get_bare_x() + TEXT_X,
        harness.get_bare_y() + BOX / 2.0,
    );
    headless.settle();
    headless.wait(PAST_BASE);
    assert!(harness.get_bare_focus());
    assert!(!harness.get_bare_open(), "nothing to list, no list");
}

#[test]
fn typing_hides_them_and_emptying_the_text_shows_them_again() {
    let (mut headless, harness) = window();
    focus_field(&mut headless, &harness);
    headless.type_text("a");
    headless.settle();
    assert!(
        !harness.get_field_open(),
        "the text has no suggestion: the list closes"
    );
    headless.key(Key::Backspace);
    headless.wait(PAST_BASE);
    assert!(harness.get_field_open(), "the empty text lists them again");
}

#[test]
fn down_and_enter_write_a_recent_search_and_search_at_once() {
    let (mut headless, harness) = window();
    let probe = harness.global::<KitSearchRecentProbe>();
    focus_field(&mut headless, &harness);
    // ↓ starts on the first search, past the section's title.
    headless.key(Key::DownArrow);
    headless.key(Key::Return);
    assert_eq!((probe.get_chosen(), probe.get_last_chosen()), (1, 0));
    assert_eq!(harness.get_field_text(), RECENT[0]);
    assert_eq!(
        (probe.get_requests(), probe.get_last_request().as_str()),
        (1, RECENT[0]),
        "searched at once, without the typing's rest"
    );
    assert!(!harness.get_field_open(), "the list closes");
}

#[test]
fn a_click_on_a_row_writes_it_and_searches() {
    let (mut headless, harness) = window();
    let probe = harness.global::<KitSearchRecentProbe>();
    focus_field(&mut headless, &harness);
    let last = row(&harness, 3, TEXT_X);
    headless.click(last.0, last.1);
    headless.settle();
    assert_eq!(probe.get_last_chosen(), 2);
    assert_eq!(harness.get_field_text(), RECENT[2]);
    assert_eq!(probe.get_last_request(), RECENT[2]);
    assert!(harness.get_field_focus(), "the focus stays in the text");
}

#[test]
fn delete_drops_the_highlighted_one_and_the_highlight_stays_in_place() {
    let (mut headless, harness) = window();
    let probe = harness.global::<KitSearchRecentProbe>();
    focus_field(&mut headless, &harness);
    headless.key(Key::DownArrow);
    headless.key(Key::DownArrow);
    headless.key(Key::Delete);
    assert_eq!((probe.get_removed(), probe.get_last_removed()), (1, 1));
    assert_eq!(harness.get_field_text(), "", "Delete typed nothing");
    set_recent(&harness, &[RECENT[0], RECENT[2]]);
    headless.settle();
    assert!(harness.get_field_open(), "the list stays open");
    headless.key(Key::Return);
    assert_eq!(
        harness.get_field_text(),
        RECENT[2],
        "the row that took its place is highlighted"
    );
}

#[test]
fn delete_on_the_last_one_highlights_the_new_last() {
    let (mut headless, harness) = window();
    let probe = harness.global::<KitSearchRecentProbe>();
    focus_field(&mut headless, &harness);
    headless.key(Key::UpArrow);
    headless.key(Key::Delete);
    assert_eq!(probe.get_last_removed(), 2);
    set_recent(&harness, &RECENT[..2]);
    headless.settle();
    headless.key(Key::Return);
    assert_eq!(harness.get_field_text(), RECENT[1]);
}

#[test]
fn a_rows_x_drops_it_without_choosing_it() {
    let (mut headless, harness) = window();
    let probe = harness.global::<KitSearchRecentProbe>();
    focus_field(&mut headless, &harness);
    let remove = row(&harness, 2, harness.get_field_width() - REMOVE_FROM_END);
    headless.click(remove.0, remove.1);
    headless.settle();
    assert_eq!((probe.get_removed(), probe.get_last_removed()), (1, 1));
    assert_eq!(probe.get_chosen(), 0, "the row was not chosen");
    assert_eq!(harness.get_field_text(), "");
    assert!(harness.get_field_open(), "the list stays open");
}

#[test]
fn esc_closes_the_list_and_down_opens_it_again() {
    let (mut headless, harness) = window();
    focus_field(&mut headless, &harness);
    headless.key(Key::Escape);
    assert!(!harness.get_field_open(), "Esc closes the list");
    assert!(harness.get_field_focus(), "and keeps the focus");
    headless.key(Key::DownArrow);
    headless.wait(PAST_BASE);
    assert!(harness.get_field_open(), "↓ opens it again");
}
