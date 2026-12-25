//! The SearchField's suggestions and busy ring off screen
//! (`crates/dome-ui/ui/components/search-field/search-field.slint`, § 6.6), on its test window
//! `KitSearchSuggestionsHarness`: typing opens the owner's suggestions under the field, at least as wide as it, and the
//! focus stays in the text; ↓ ↑ open the closed list on its first or last item; ↓ ↑ (going round), Home, End, PgUp and
//! PgDn move the highlight while the list is open (Home and End move the caret while it is closed); Enter on a disabled
//! item does nothing, on an item chooses it, with none highlighted applies the search; typing drops the highlight; the
//! list stays open while the owner still has suggestions; the pointer highlights the row under it and a click chooses
//! it; Esc closes the list before it clears; Tab, Shift+Tab and a click outside close it, that click landing where it
//! falls (the clear `x`, another field); low in the window it opens
//! above; the error's tooltip goes to the other side of the list; a disabled suggestion's tooltip shows over the list
//! and goes when typing takes its row away; the list fades out, at once under reduced motion, and Tab closes it before
//! the focus moves on; a busy field's ring turns, and stays still with reduced motion.
//!
//! `DISKDOME_KIT_SHOTS=<folder>` also saves the list open under and above a field, with the error, and the busy ring.

use std::time::Duration;

use dome_ui_harness::design_system;
use dome_ui_harness::generated::{KitSearchSuggestionsHarness, KitSearchSuggestionsProbe};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{bubble, named, only};
use dome_ui_headless::waits::{
    PAST_BASE, PAST_FAST, PAST_SEARCH_REST, PAST_TOOLTIP_DELAY, QUARTER_SPIN,
};
use i_slint_backend_testing::AccessibleRole;
use slint::platform::Key;
use slint::{ComponentHandle, Model};

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// `docs/slint.md` › Sizes and density at normal density: the field (`control`) and a menu row (`menu-item`).
const BOX: f32 = 28.0;
const ROW: f32 = 24.0;
/// From the field's bottom to the list's first row: `popup-gap` 4, the frame's 1 px edge, `menu-pad` 4
/// (`crates/dome-ui/ui/components/menu/menu-frame.slint`).
const LIST_TOP: f32 = 9.0;
/// A separator row: 1 px and 4 px above and below (`crates/dome-ui/ui/components/menu/menu-list.slint`).
const SEPARATOR: f32 = 9.0;
/// Over the field's text, and over a row's label, away from the edges.
const TEXT_X: f32 = 60.0;
/// The ring in the icon's slot: `field-pad-x` 6 from the field's start, `ring` 16 wide, centred in the box.
const RING_X: usize = 6;
const RING: usize = 16;
/// The tooltip's bubble and the list are looked for this far from the field's edge, at this indent from its start.
const OUTSIDE: f32 = 14.0;
const INDENT: f32 = 12.0;
/// The clear `x`, a small button (24), sits `field-pad-end` (2) from the field's end: its centre.
const CLEAR_FROM_END: f32 = 2.0 + 12.0;
/// Just inside the field's right edge.
const EDGE_IN: f32 = 2.0;
/// Into the list's exit fade (`Motion.fast`, 90 ms): well before its end.
const INTO_EXIT: Duration = Duration::from_millis(30);
/// The far corner of the window, where nothing is drawn: the window's ground.
const GROUND: (usize, usize) = (WIDTH as usize - 4, HEIGHT as usize - 4);

/// The prefix of this test's shots (`Headless::save_shot`).
const SHOTS: &str = "search-suggestions";

/// Whether something is drawn at a point (not the window's ground).
fn drawn(headless: &Headless, x: f32, y: f32) -> bool {
    headless.pixel(x as usize, y as usize) != headless.pixel(GROUND.0, GROUND.1)
}

/// The pixels of the busy field's icon slot.
fn ring_pixels(headless: &Headless, harness: &KitSearchSuggestionsHarness) -> Vec<[u8; 4]> {
    let left = harness.get_busy_x() as usize + RING_X;
    let top = (harness.get_busy_y() + (BOX - RING as f32) / 2.0) as usize;
    headless.pixels_in(left..left + RING, top..top + RING)
}

/// The harness shown off screen, its first frames drawn, on this test's thread.
fn start() -> (Headless, KitSearchSuggestionsHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitSearchSuggestionsHarness::new().expect("the harness compiles");
    // The words are checked in English whatever the PC's language is.
    slint::select_bundled_translation("en").expect("English is the source");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

/// The middle of the field's text.
fn text_of(harness: &KitSearchSuggestionsHarness) -> (f32, f32) {
    (
        harness.get_field_x() + TEXT_X,
        harness.get_field_y() + BOX / 2.0,
    )
}

/// The middle of the list's row `index` under the field, at its label.
/// The list's rows: 0 «Filters», 1 ext:, 2 size:, 3 attr: (disabled), 4 a separator, 5 done.
fn row(harness: &KitSearchSuggestionsHarness, index: usize) -> (f32, f32) {
    let (x, y) = (harness.get_field_x(), harness.get_field_y());
    let top = y + BOX + LIST_TOP + ROW * index.min(4) as f32;
    let after_separator = if index > 4 { SEPARATOR } else { 0.0 };
    (x + TEXT_X, top + after_separator + ROW / 2.0)
}

/// The list open on «ex», the highlight moved down to the disabled «attr:».
fn highlight_attr(headless: &mut Headless, harness: &KitSearchSuggestionsHarness) {
    open_list(headless, harness);
    headless.type_keys("x");
    headless.key(Key::DownArrow);
    headless.key(Key::DownArrow);
    headless.key(Key::DownArrow);
}

/// «size:» chosen from there with ↑ and Enter, and its search's rest passed.
fn choose_size(headless: &mut Headless, harness: &KitSearchSuggestionsHarness) {
    highlight_attr(headless, harness);
    headless.key(Key::Return);
    headless.key(Key::UpArrow);
    headless.key(Key::Return);
    headless.wait(PAST_SEARCH_REST);
}

/// «done», the last item, chosen with ↑ from the closed list: no list left, the focus in the text.
fn choose_done(headless: &mut Headless, harness: &KitSearchSuggestionsHarness) {
    open_list(headless, harness);
    headless.key(Key::Escape);
    headless.key(Key::UpArrow);
    headless.wait(PAST_BASE);
    headless.key(Key::Return);
}

/// «done», then «!» typed, the list closed with Esc and «<» typed at the text's start.
fn type_around_done(headless: &mut Headless, harness: &KitSearchSuggestionsHarness) {
    choose_done(headless, harness);
    headless.type_keys("!");
    headless.key(Key::Escape);
    headless.caret_to_start();
    headless.settle();
    headless.type_keys("<");
}

/// «ab» typed and searched with Enter: the list closed, the focus in the text.
fn search_ab(headless: &mut Headless, harness: &KitSearchSuggestionsHarness) {
    let text = text_of(harness);
    headless.click(text.0, text.1);
    headless.type_keys("ab");
    headless.key(Key::Return);
}

/// Why the disabled «attr:» cannot be chosen: what its tooltip says.
fn attr_reason(harness: &KitSearchSuggestionsHarness) -> String {
    harness
        .global::<KitSearchSuggestionsProbe>()
        .get_entries()
        .row_data(3)
        .expect("the disabled entry")
        .reason
        .to_string()
}

/// The list open, the pointer resting on «attr:» until its tooltip shows.
fn rest_on_attr(headless: &mut Headless, harness: &KitSearchSuggestionsHarness) {
    open_list(headless, harness);
    let attr = row(harness, 3);
    headless.hover(attr.0, attr.1);
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
}

#[test]
fn typing_opens_the_list_under_the_field_and_the_text_keeps_the_focus() {
    let (mut headless, harness) = start();
    let (x, y) = (harness.get_field_x(), harness.get_field_y());
    let text = text_of(&harness);

    // Typing opens the list under the field; the focus stays in the text, which goes on taking the keys.
    headless.click(text.0, text.1);
    assert!(harness.get_field_focus());
    assert!(!harness.get_field_open(), "the focus alone opens nothing");
    headless.type_keys("e");
    headless.wait(PAST_BASE);
    assert!(harness.get_field_open(), "typing opens the suggestions");
    assert!(harness.get_field_focus(), "the text keeps the focus");
    assert!(
        drawn(&headless, x + INDENT, y + BOX + OUTSIDE),
        "the list is under the field"
    );
    assert!(
        drawn(
            &headless,
            x + harness.get_field_width() - EDGE_IN,
            y + BOX + OUTSIDE
        ),
        "the list is at least as wide as the field"
    );
    headless.save_shot(SHOTS, "open");
    headless.type_keys("x");
    assert_eq!(harness.get_field_text(), "ex", "typing reaches the text");
    assert!(harness.get_field_open());
}

#[test]
fn enter_on_a_disabled_item_chooses_nothing() {
    let (mut headless, harness) = start();
    let probe = harness.global::<KitSearchSuggestionsProbe>();
    // The list open on «ex», as in the test above.
    open_list(&mut headless, &harness);
    headless.type_keys("x");

    // ↓ starts at the first item, past the section's title; the disabled item is highlighted, and Enter on it does
    // nothing.
    headless.key(Key::DownArrow);
    headless.key(Key::DownArrow);
    headless.key(Key::DownArrow);
    headless.key(Key::Return);
    assert_eq!(probe.get_chosen(), 0, "a disabled item is never chosen");
    assert!(harness.get_field_open());
}

#[test]
fn enter_chooses_the_highlighted_item_and_searches_after_the_rest() {
    let (mut headless, harness) = start();
    let probe = harness.global::<KitSearchSuggestionsProbe>();
    // On the disabled item, Enter having done nothing, as in the test above.
    highlight_attr(&mut headless, &harness);
    headless.key(Key::Return);

    // ↑ and Enter choose «size:», which writes it, and the list stays open on the owner's new suggestions.
    headless.key(Key::UpArrow);
    let searches = probe.get_requests();
    headless.key(Key::Return);
    assert_eq!(
        (probe.get_chosen(), probe.get_last_chosen()),
        (1, 2),
        "Enter chooses the highlighted item"
    );
    assert_eq!(harness.get_field_text(), "size:");
    assert!(harness.get_field_open(), "open while the owner has more");
    assert_eq!(
        probe.get_requests(),
        searches,
        "choosing does not search at once"
    );
    headless.wait(PAST_SEARCH_REST);
    assert_eq!(
        probe.get_requests(),
        searches + 1,
        "but after the rest, as after typing"
    );
}

#[test]
fn the_caret_goes_after_the_chosen_suggestions_text() {
    let (mut headless, harness) = start();
    choose_size(&mut headless, &harness);

    // The caret went after the text: typing goes on there.
    headless.type_keys("1");
    assert_eq!(
        harness.get_field_text(),
        "size:1",
        "the caret is at the end"
    );
}

#[test]
fn end_home_and_page_down_move_the_highlight_in_the_open_list() {
    let (mut headless, harness) = start();
    let probe = harness.global::<KitSearchSuggestionsProbe>();
    // «size:» chosen and «1» typed after it, as in the test above.
    choose_size(&mut headless, &harness);
    headless.type_keys("1");

    // End, Home and PgDn move in the open list: End and Enter choose «done», after which the owner has nothing and the
    // list closes.
    headless.key(Key::End);
    headless.key(Key::Home);
    headless.key(Key::PageDown);
    headless.key(Key::Return);
    assert_eq!(
        probe.get_last_chosen(),
        5,
        "Home, then a page down to the last"
    );
    assert_eq!(harness.get_field_text(), "done");
    assert!(!harness.get_field_open(), "no suggestions, no list");
}

#[test]
fn esc_closes_the_list_and_keeps_the_text() {
    let (mut headless, harness) = start();
    choose_done(&mut headless, &harness);

    headless.type_keys("!");
    headless.key(Key::Escape);
    assert!(!harness.get_field_open(), "Esc closes the list");
    assert_eq!(harness.get_field_text(), "done!", "and keeps the text");
}

#[test]
fn home_moves_the_caret_while_the_list_is_closed() {
    let (mut headless, harness) = start();
    // The list closed over «done!», as in the test above.
    choose_done(&mut headless, &harness);
    headless.type_keys("!");
    headless.key(Key::Escape);

    headless.caret_to_start();
    headless.settle();
    headless.type_keys("<");
    assert_eq!(harness.get_field_text(), "<done!", "Home moved the caret");
}

#[test]
fn down_opens_the_closed_list_on_its_first_item() {
    let (mut headless, harness) = start();
    let probe = harness.global::<KitSearchSuggestionsProbe>();
    type_around_done(&mut headless, &harness);

    headless.key(Key::Escape);
    headless.key(Key::DownArrow);
    headless.wait(PAST_BASE);
    assert!(harness.get_field_open(), "↓ opens the list");
    headless.key(Key::Return);
    assert_eq!(probe.get_last_chosen(), 1, "↓ started on the first item");
}

#[test]
fn a_second_esc_clears_the_text_and_keeps_the_focus() {
    let (mut headless, harness) = start();
    // The list open again after its first item was chosen, as in the test above.
    type_around_done(&mut headless, &harness);
    headless.key(Key::Escape);
    headless.key(Key::DownArrow);
    headless.wait(PAST_BASE);
    headless.key(Key::Return);

    headless.key(Key::Escape);
    headless.key(Key::Escape);
    assert_eq!(harness.get_field_text(), "", "the second Esc clears");
    assert!(harness.get_field_focus(), "and keeps the focus");
}

#[test]
fn enter_with_nothing_highlighted_searches_and_closes_the_list() {
    let (mut headless, harness) = start();
    let probe = harness.global::<KitSearchSuggestionsProbe>();
    let text = text_of(&harness);
    headless.click(text.0, text.1);

    // With nothing highlighted, Enter searches and closes the list.
    headless.type_keys("ab");
    assert!(harness.get_field_open());
    let searches = probe.get_requests();
    headless.key(Key::Return);
    assert_eq!(probe.get_requests(), searches + 1, "Enter searched");
    assert_eq!(probe.get_last_request(), "ab");
    assert!(!harness.get_field_open(), "Enter closes the list");
}

#[test]
fn a_row_under_the_pointer_leaves_the_focus_in_the_text() {
    let (mut headless, harness) = start();
    search_ab(&mut headless, &harness);

    // The pointer over a row highlights it without taking the focus.
    headless.type_keys("c");
    headless.wait(PAST_BASE);
    let size_row = row(&harness, 2);
    headless.hover(size_row.0, size_row.1);
    headless.settle();
    headless.type_keys("d");
    assert_eq!(
        harness.get_field_text(),
        "abcd",
        "the pointer left the focus in the text"
    );
}

#[test]
fn a_click_on_a_row_chooses_it() {
    let (mut headless, harness) = start();
    let probe = harness.global::<KitSearchSuggestionsProbe>();
    // The pointer over «size:», the list open, as in the test above.
    search_ab(&mut headless, &harness);
    headless.type_keys("c");
    headless.wait(PAST_BASE);
    let size_row = row(&harness, 2);
    headless.hover(size_row.0, size_row.1);
    headless.settle();
    headless.type_keys("d");

    let done_row = row(&harness, 5);
    headless.click(done_row.0, done_row.1);
    headless.settle();
    assert_eq!(
        probe.get_last_chosen(),
        5,
        "the click chose the row under it"
    );
    assert!(!harness.get_field_open());
}

#[test]
fn a_click_outside_closes_the_list() {
    let (mut headless, harness) = start();
    // «done» chosen by a click, as in the test above: the next letter opens the list again.
    open_list(&mut headless, &harness);
    let done_row = row(&harness, 5);
    headless.click(done_row.0, done_row.1);
    headless.settle();

    headless.type_keys("e");
    headless.wait(PAST_BASE);
    assert!(harness.get_field_open());
    headless.click(WIDTH as f32 - OUTSIDE, HEIGHT as f32 / 2.0);
    headless.settle();
    assert!(!harness.get_field_open(), "a click outside closes the list");
}

/// The error's tooltip goes to the other side of the list.
#[test]
fn an_errors_reason_moves_above_while_the_list_is_under_the_field() {
    let (mut headless, harness) = start();
    let (x, y) = (harness.get_field_x(), harness.get_field_y());
    // The list closed by a click outside, the focus in the text.
    open_list(&mut headless, &harness);
    headless.click(WIDTH as f32 - OUTSIDE, HEIGHT as f32 / 2.0);
    headless.settle();

    // The error's reason shows under the field; it moves above while the list is under it, and back under once the
    // list closes.
    harness.set_error_text("\"sise:\" is not a filter".into());
    headless.settle();
    headless.wait(PAST_BASE);
    assert!(harness.get_error_shown());
    assert!(
        drawn(&headless, x + INDENT, y + BOX + OUTSIDE),
        "the reason is under the field"
    );
    headless.type_keys("f");
    assert!(harness.get_field_open(), "the next letter opens it again");
    headless.wait(PAST_BASE);
    assert!(
        drawn(&headless, x + INDENT, y - OUTSIDE),
        "the reason is above the field"
    );
    headless.save_shot(SHOTS, "error");
    headless.key(Key::Escape);
    headless.wait(PAST_BASE);
    assert!(
        !drawn(&headless, x + INDENT, y - OUTSIDE),
        "nothing above once the list is closed"
    );
    assert!(
        drawn(&headless, x + INDENT, y + BOX + OUTSIDE),
        "the reason is back under the field"
    );
    harness.set_error_text("".into());
}

#[test]
fn up_opens_the_closed_list_on_its_last_item() {
    let (mut headless, harness) = start();
    let probe = harness.global::<KitSearchSuggestionsProbe>();
    open_list(&mut headless, &harness);
    headless.key(Key::Escape);

    // ↑ on the closed list opens it on its last item.
    headless.key(Key::UpArrow);
    headless.wait(PAST_BASE);
    assert!(harness.get_field_open(), "↑ opens the list");
    headless.key(Key::Return);
    assert_eq!(probe.get_last_chosen(), 5, "↑ started on the last item");
    assert_eq!(harness.get_field_text(), "done");
}

#[test]
fn end_moves_the_caret_while_the_list_is_closed() {
    let (mut headless, harness) = start();
    choose_done(&mut headless, &harness);

    // Closed, End moves the caret: back at the start, End takes it to the end again.
    headless.caret_to_start();
    headless.settle();
    headless.caret_to_end();
    headless.settle();
    headless.type_keys("x");
    assert_eq!(harness.get_field_text(), "donex", "End moved the caret");
}

#[test]
fn up_from_the_first_item_goes_round_to_the_last() {
    let (mut headless, harness) = start();
    let probe = harness.global::<KitSearchSuggestionsProbe>();
    // The list open on «donex».
    choose_done(&mut headless, &harness);
    headless.type_keys("x");

    // Open, the arrows go round: ↑ from the first item is the last.
    // `last_chosen` is already 5 from choosing «done», so the choice itself is what is read: one more, and the last
    // suggestion's text in the field (a search would leave «donex»).
    let chosen_before = probe.get_chosen();
    headless.key(Key::DownArrow);
    headless.key(Key::UpArrow);
    headless.key(Key::Return);
    assert_eq!(
        probe.get_chosen(),
        chosen_before + 1,
        "↑ from the first item highlights an item, Enter chooses it"
    );
    assert_eq!(
        probe.get_last_chosen(),
        5,
        "↑ from the first item wraps to the last"
    );
    assert_eq!(
        harness.get_field_text(),
        "done",
        "the last suggestion's text is in the field"
    );
}

#[test]
fn page_up_moves_from_the_last_item_to_the_first() {
    let (mut headless, harness) = start();
    let probe = harness.global::<KitSearchSuggestionsProbe>();
    choose_done(&mut headless, &harness);

    // PgUp moves up a page: from the last item, to the first.
    headless.type_keys("y");
    headless.key(Key::End);
    headless.key(Key::PageUp);
    headless.key(Key::Return);
    assert_eq!(probe.get_last_chosen(), 1, "PgUp from the last item");
    assert_eq!(harness.get_field_text(), "ext:");
}

#[test]
fn typing_again_drops_the_highlight() {
    let (mut headless, harness) = start();
    let probe = harness.global::<KitSearchSuggestionsProbe>();
    open_list(&mut headless, &harness);

    // Typing again drops the highlight: Enter then searches instead of choosing.
    let chosen = probe.get_chosen();
    headless.key(Key::DownArrow);
    headless.type_keys("z");
    let searches = probe.get_requests();
    headless.key(Key::Return);
    assert_eq!(probe.get_chosen(), chosen, "typing dropped the highlight");
    assert_eq!(probe.get_requests(), searches + 1, "Enter searched");
}

#[test]
fn the_pointer_highlights_the_row_under_it() {
    let (mut headless, harness) = start();
    let probe = harness.global::<KitSearchSuggestionsProbe>();
    open_list(&mut headless, &harness);

    // The pointer highlights the row under it: Enter chooses that row. It moves there from the row above: a list
    // hovers nothing for a pointer that has not moved since it opened.
    let size_row = row(&harness, 2);
    headless.sweep(row(&harness, 1), size_row, 4);
    headless.settle();
    headless.key(Key::Return);
    assert_eq!(
        probe.get_last_chosen(),
        2,
        "the pointer highlighted the row under it"
    );
}

#[test]
fn shift_tab_closes_the_list_and_moves_on() {
    let (mut headless, harness) = start();
    open_list(&mut headless, &harness);

    // Shift+Tab closes the list and moves on.
    assert!(harness.get_field_open());
    headless.key(Key::Backtab);
    assert!(!harness.get_field_open(), "Shift+Tab closes the list");
    assert!(!harness.get_field_focus(), "and moves on");
}

#[test]
fn tab_closes_the_list_and_moves_on() {
    let (mut headless, harness) = start();
    let text = text_of(&harness);
    headless.click(text.0, text.1);

    // Tab closes the list and moves on.
    headless.type_keys("g");
    assert!(harness.get_field_open());
    headless.key(Key::Tab);
    assert!(!harness.get_field_open(), "Tab closes the list");
    assert!(!harness.get_field_focus(), "and moves on");
}

#[test]
fn low_in_the_window_the_list_opens_above_the_field() {
    let (mut headless, harness) = start();
    let x = harness.get_field_x();

    // Low in the window the list opens above the field.
    let low_y = harness.get_low_y();
    headless.click(x + TEXT_X, low_y + BOX / 2.0);
    headless.type_keys("e");
    headless.wait(PAST_BASE);
    assert!(harness.get_low_open());
    assert!(
        drawn(&headless, x + INDENT, low_y - OUTSIDE),
        "the list is above the field"
    );
    headless.save_shot(SHOTS, "above");
    headless.key(Key::Escape);
}

#[test]
fn a_busy_fields_ring_turns() {
    let (mut headless, harness) = start();

    // Busy: a ring in the icon's place, turning.
    let turning = ring_pixels(&headless, &harness);
    headless.wait(QUARTER_SPIN);
    assert_ne!(ring_pixels(&headless, &harness), turning, "the ring turns");
    headless.save_shot(SHOTS, "busy");
}

#[test]
fn with_reduced_motion_the_ring_stays_still() {
    let (mut headless, harness) = start();

    harness.set_reduced(true);
    headless.settle();
    headless.request_redraw();
    headless.settle();
    let still = ring_pixels(&headless, &harness);
    headless.wait(QUARTER_SPIN);
    assert_eq!(
        ring_pixels(&headless, &harness),
        still,
        "reduced motion: the ring stays"
    );
    harness.set_reduced(false);
}

#[test]
fn a_field_no_longer_busy_shows_its_icon_again() {
    let (mut headless, harness) = start();
    // The ring still under reduced motion, as in the test above.
    harness.set_reduced(true);
    headless.settle();
    headless.request_redraw();
    headless.settle();
    let still = ring_pixels(&headless, &harness);
    headless.wait(QUARTER_SPIN);

    harness.set_busy_on(false);
    headless.settle();
    assert_ne!(
        ring_pixels(&headless, &harness),
        still,
        "not busy: the icon is back"
    );
    harness.set_reduced(false);
}

/// A suggestion's tooltip is drawn over the list: the disabled «attr:» says why after the delay, over the rows under
/// it.
#[test]
fn a_suggestions_tooltip_shows_over_the_list() {
    let (mut headless, harness) = start();
    let (x, y) = (harness.get_field_x(), harness.get_field_y());
    let list_top = y + BOX + LIST_TOP;
    let reason = attr_reason(&harness);
    headless.click(x + TEXT_X, y + BOX / 2.0);
    headless.type_keys("e");
    headless.wait(PAST_BASE);
    assert!(harness.get_field_open(), "typing opens the suggestions");

    // «attr:», the fourth row; under it a separator and «done».
    headless.hover(x + TEXT_X, list_top + ROW * 3.0 + ROW / 2.0);
    headless.settle();
    let below = |headless: &Headless| -> Vec<[u8; 4]> {
        let rows = (list_top + ROW * 4.0) as usize..(list_top + ROW * 5.0 + SEPARATOR) as usize;
        let columns = (x + INDENT) as usize..(x + harness.get_field_width() - INDENT) as usize;
        rows.flat_map(|row| columns.clone().map(move |column| (column, row)))
            .map(|(column, row)| headless.pixel(column, row))
            .collect()
    };
    let list_only = below(&headless);
    headless.wait(PAST_TOOLTIP_DELAY);
    assert_eq!(
        bubble(&harness).as_deref(),
        Some(reason.as_str()),
        "the disabled suggestion says why"
    );
    assert_ne!(
        below(&headless),
        list_only,
        "its bubble is drawn over the list, not under it"
    );
    headless.save_shot(SHOTS, "row-tooltip");
}

/// Closing the list takes the tooltip away for good.
#[test]
fn closing_the_list_takes_its_tooltip_away_for_good() {
    let (mut headless, harness) = start();
    let reason = attr_reason(&harness);
    rest_on_attr(&mut headless, &harness);
    assert_eq!(
        bubble(&harness).as_deref(),
        Some(reason.as_str()),
        "the tooltip to take away"
    );

    headless.key(Key::Escape);
    assert!(!harness.get_field_open(), "Esc closes the list");
    assert_eq!(bubble(&harness), None, "the tooltip goes with the list");
    // Opened again, the list shows no tooltip until a row asks for one.
    headless.type_keys("x");
    headless.wait(PAST_BASE);
    assert!(harness.get_field_open(), "typing opens the list again");
    assert_eq!(
        bubble(&harness),
        None,
        "the list opens again without the old tooltip"
    );
}

#[test]
fn typing_that_takes_a_row_away_takes_its_tooltip_too() {
    let (mut headless, harness) = start();
    let reason = attr_reason(&harness);
    let (x, y) = (harness.get_field_x(), harness.get_field_y());
    let list_top = y + BOX + LIST_TOP;
    // The tooltip shown once and gone with the list, which a letter opens again, as in the test above.
    rest_on_attr(&mut headless, &harness);
    headless.key(Key::Escape);
    headless.type_keys("x");
    headless.wait(PAST_BASE);

    // Typing that takes «attr:» out from under the pointer takes its tooltip too: «ext» leaves «ext:» only.
    headless.hover(x + TEXT_X, list_top + ROW + ROW / 2.0);
    headless.settle();
    headless.hover(x + TEXT_X, list_top + ROW * 3.0 + ROW / 2.0);
    headless.wait(PAST_TOOLTIP_DELAY);
    assert_eq!(
        bubble(&harness).as_deref(),
        Some(reason.as_str()),
        "«attr:» says why again"
    );
    headless.type_keys("t");
    headless.settle();
    assert!(harness.get_field_open(), "the list stays open on «ext:»");
    assert_eq!(bubble(&harness), None, "the tooltip goes with its row");
}

/// Opens the list under the field: a click into its text, then a letter.
fn open_list(headless: &mut Headless, harness: &KitSearchSuggestionsHarness) {
    let (x, y) = (harness.get_field_x(), harness.get_field_y());
    headless.click(x + TEXT_X, y + BOX / 2.0);
    headless.type_keys("e");
    headless.wait(PAST_BASE);
    assert!(harness.get_field_open(), "typing opens the suggestions");
}

/// A click as a user makes it: the press, a frame, the release, then the frames that follow.
fn click_slowly(headless: &mut Headless, x: f32, y: f32) {
    headless.press(x, y);
    headless.frame();
    headless.release(x, y);
    headless.settle();
}

/// A click on the field's clear `x` while the list shows closes the list and clears the field: one click, not two
/// (Windows: a combo box's list hands on the click outside it).
#[test]
fn a_click_on_the_clear_x_over_an_open_list_clears_at_once() {
    let (mut headless, harness) = start();
    open_list(&mut headless, &harness);
    let (x, y) = (harness.get_field_x(), harness.get_field_y());
    click_slowly(
        &mut headless,
        x + harness.get_field_width() - CLEAR_FROM_END,
        y + BOX / 2.0,
    );
    assert!(!harness.get_field_open(), "the list closed");
    assert_eq!(
        harness.get_field_text(),
        "",
        "the same click cleared the field"
    );
    assert!(harness.get_field_focus(), "the text keeps the focus");
}

/// A click on another control while the list shows lands on it: the busy field takes the focus.
#[test]
fn a_click_on_another_control_over_an_open_list_reaches_it() {
    let (mut headless, harness) = start();
    open_list(&mut headless, &harness);
    click_slowly(
        &mut headless,
        harness.get_busy_x() + TEXT_X,
        harness.get_busy_y() + BOX / 2.0,
    );
    assert!(!harness.get_field_open(), "the list closed");
    assert!(harness.get_busy_focus(), "the other field took the focus");
    assert!(!harness.get_field_focus());
}

/// The list fades out as a menu does: closed for the user at once, still drawn mid-fade, gone after it.
#[test]
fn the_suggestions_fade_out_after_esc() {
    let (mut headless, harness) = start();
    let (x, y) = (harness.get_field_x(), harness.get_field_y());
    let inside = (x + INDENT, y + BOX + OUTSIDE);
    let ground = headless.pixel(GROUND.0, GROUND.1);
    let open = |headless: &mut Headless| {
        headless.type_keys("e");
        headless.wait(PAST_BASE);
        assert!(harness.get_field_open(), "typing opens the suggestions");
    };
    headless.click(x + TEXT_X, y + BOX / 2.0);
    open(&mut headless);
    let list = headless.pixel(inside.0 as usize, inside.1 as usize);
    assert_ne!(list, ground, "the list is drawn");

    // Esc: closed for the user at once, still drawn, fading, in the next frame; gone after the fade.
    headless.key(Key::Escape);
    assert!(!harness.get_field_open(), "Esc closes the list at once");
    headless.advance(INTO_EXIT);
    headless.frame();
    let fading = headless.pixel(inside.0 as usize, inside.1 as usize);
    assert!(
        fading != list && fading != ground,
        "the list fades out: {list:?} → {fading:?} → {ground:?}"
    );
    headless.wait(PAST_FAST);
    assert!(!drawn(&headless, inside.0, inside.1), "gone after the fade");
    assert!(harness.get_field_focus(), "the text keeps the focus");
}

/// Tab closes the popup at once, before the focus moves on: a popup closing later would bring the focus back to the
/// text.
#[test]
fn tab_over_an_open_list_leaves_the_focus_where_it_went() {
    let (mut headless, harness) = start();
    // A list faded out before, the focus kept in the text, as in the test above.
    open_list(&mut headless, &harness);
    headless.key(Key::Escape);
    headless.wait(PAST_FAST);

    // Tab moves on, and the list closing does not bring the focus back.
    headless.type_keys("x");
    headless.wait(PAST_BASE);
    assert!(harness.get_field_open());
    headless.key(Key::Tab);
    headless.wait(PAST_FAST);
    assert!(
        !harness.get_field_focus(),
        "Tab moved on, and the focus stays where it went"
    );
}

#[test]
fn with_reduced_motion_the_suggestions_go_at_once() {
    let (mut headless, harness) = start();
    let (x, y) = (harness.get_field_x(), harness.get_field_y());
    let inside = (x + INDENT, y + BOX + OUTSIDE);

    // Reduced motion: gone at once.
    harness.set_reduced(true);
    open_list(&mut headless, &harness);
    headless.key(Key::Escape);
    assert!(
        !drawn(&headless, inside.0, inside.1),
        "reduced motion: gone at once"
    );
    harness.set_reduced(false);
}

/// A field with suggestions can open: expandable, and expanded while its list is open.
#[test]
fn the_search_says_it_is_expanded_while_its_list_is_open() {
    let (mut headless, harness) = start();
    let field = || only(&harness, "Names", AccessibleRole::Search);
    assert_eq!(
        field().accessible_expandable(),
        Some(false),
        "no suggestion for an empty text: nothing to open"
    );
    open_list(&mut headless, &harness);
    assert_eq!(field().accessible_expandable(), Some(true));
    assert_eq!(
        field().accessible_expanded(),
        Some(true),
        "the list is open"
    );
    headless.key(Key::Escape);
    headless.wait(PAST_FAST);
    assert_eq!(
        field().accessible_expanded(),
        Some(false),
        "the list closed"
    );
}

/// The ring in the icon's place says what the field is doing.
#[test]
fn a_busy_field_says_searching() {
    let (_headless, harness) = start();
    assert_eq!(
        named(&harness, "Searching", AccessibleRole::ProgressIndicator).len(),
        1,
        "the busy field's ring says «Searching»"
    );
}
