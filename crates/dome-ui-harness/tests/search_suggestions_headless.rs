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

use std::path::PathBuf;
use std::time::Duration;

use dome_ui_harness::design_system;
use dome_ui_harness::generated::{KitSearchSuggestionsHarness, KitSearchSuggestionsProbe};
use dome_ui_headless::Headless;
use slint::platform::Key;
use slint::{ComponentHandle, Model};
use support::bubble;

mod support;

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
/// Past the popup's fade-in (`Motion.base`), with room for a busy machine.
const FADE: Duration = Duration::from_millis(300);
/// Past the typing's rest (`search-rest`, 150 ms) before a search applies.
const PAST_REST: Duration = Duration::from_millis(200);
/// A quarter of a turn of the ring (`Motion.spin`, 1 s): its arc has clearly moved.
const QUARTER_TURN: Duration = Duration::from_millis(250);
/// The ring in the icon's slot: `field-pad-x` 6 from the field's start, `ring` 16 wide, centred in the box.
const RING_X: usize = 6;
const RING: usize = 16;
/// The tooltip's bubble and the list are looked for this far from the field's edge, at this indent from its start.
const OUTSIDE: f32 = 14.0;
const INDENT: f32 = 12.0;
/// The clear `x`, a small button (24), sits `segment-inset` (2) from the field's end: its centre.
const CLEAR_FROM_END: f32 = 2.0 + 12.0;
/// Just inside the field's right edge.
const EDGE_IN: f32 = 2.0;
/// Past `Motion.tooltip-delay` (500 ms), with a margin for a busy CI machine.
const TOOLTIP_WAIT: Duration = Duration::from_millis(700);
/// Into the list's exit fade (`Motion.fast`, 90 ms): well before its end.
const INTO_EXIT: Duration = Duration::from_millis(30);
/// Past a closed list's exit fade (`Motion.fast`, 90 ms), with a margin: its popup is gone.
const MENU_FADE: Duration = Duration::from_millis(150);
/// The far corner of the window, where nothing is drawn: the window's ground.
const GROUND: (usize, usize) = (WIDTH as usize - 4, HEIGHT as usize - 4);

fn save_shot(headless: &Headless, name: &str) {
    let Some(folder) = std::env::var_os("DISKDOME_KIT_SHOTS") else {
        return;
    };
    let path = PathBuf::from(folder).join(format!("search-suggestions-{name}.bmp"));
    std::fs::write(&path, headless.bmp()).expect("the shots folder is writable");
}

/// Two turns of the loop: a timer or a change handler is seen in the next one.
fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}

/// Types text key after key, a frame after each, as a user types.
fn type_keys(headless: &mut Headless, text: &str) {
    for c in text.chars() {
        headless.type_text(&c.to_string());
        settle(headless);
    }
}

fn key(headless: &mut Headless, key: Key) {
    headless.press_key(key);
    settle(headless);
}

/// Whether something is drawn at a point (not the window's ground).
fn drawn(headless: &Headless, x: f32, y: f32) -> bool {
    headless.pixel(x as usize, y as usize) != headless.pixel(GROUND.0, GROUND.1)
}

/// The pixels of the busy field's icon slot.
fn ring_pixels(headless: &Headless, harness: &KitSearchSuggestionsHarness) -> Vec<[u8; 4]> {
    let left = harness.get_busy_x() as usize + RING_X;
    let top = (harness.get_busy_y() + (BOX - RING as f32) / 2.0) as usize;
    (top..top + RING)
        .flat_map(|y| (left..left + RING).map(move |x| (x, y)))
        .map(|(x, y)| headless.pixel(x, y))
        .collect()
}

/// One test: the headless platform is installed once per thread.
#[test]
fn search_suggestions_keys_pointer_placement_and_busy() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitSearchSuggestionsHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);
    let probe = harness.global::<KitSearchSuggestionsProbe>();
    let (x, y) = (harness.get_field_x(), harness.get_field_y());
    let text = (x + TEXT_X, y + BOX / 2.0);
    // The list's rows: 0 «Filters», 1 ext:, 2 size:, 3 attr: (disabled), 4 a separator, 5 done.
    let row = |index: usize| {
        let top = y + BOX + LIST_TOP + ROW * index.min(4) as f32;
        let after_separator = if index > 4 { SEPARATOR } else { 0.0 };
        (x + TEXT_X, top + after_separator + ROW / 2.0)
    };

    // Typing opens the list under the field; the focus stays in the text, which goes on taking the keys.
    headless.click(text.0, text.1);
    assert!(harness.get_field_focus());
    assert!(!harness.get_field_open(), "the focus alone opens nothing");
    type_keys(&mut headless, "e");
    headless.wait(FADE);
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
    save_shot(&headless, "open");
    type_keys(&mut headless, "x");
    assert_eq!(harness.get_field_text(), "ex", "typing reaches the text");
    assert!(harness.get_field_open());

    // ↓ starts at the first item, past the section's title; the disabled item is highlighted, and Enter on it does
    // nothing; ↑ and Enter choose «size:», which writes it, and the list stays open on the owner's new suggestions.
    key(&mut headless, Key::DownArrow);
    key(&mut headless, Key::DownArrow);
    key(&mut headless, Key::DownArrow);
    key(&mut headless, Key::Return);
    assert_eq!(probe.get_chosen(), 0, "a disabled item is never chosen");
    assert!(harness.get_field_open());
    key(&mut headless, Key::UpArrow);
    let searches = probe.get_requests();
    key(&mut headless, Key::Return);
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
    headless.wait(PAST_REST);
    assert_eq!(
        probe.get_requests(),
        searches + 1,
        "but after the rest, as after typing"
    );

    // The caret went after the text: typing goes on there. End, Home and PgDn move in the open list: End and Enter
    // choose «done», after which the owner has nothing and the list closes.
    type_keys(&mut headless, "1");
    assert_eq!(
        harness.get_field_text(),
        "size:1",
        "the caret is at the end"
    );
    key(&mut headless, Key::End);
    key(&mut headless, Key::Home);
    key(&mut headless, Key::PageDown);
    key(&mut headless, Key::Return);
    assert_eq!(
        probe.get_last_chosen(),
        5,
        "Home, then a page down to the last"
    );
    assert_eq!(harness.get_field_text(), "done");
    assert!(!harness.get_field_open(), "no suggestions, no list");

    // Closed, Home moves the caret; ↓ opens the list on its first item, and Esc closes it before it clears.
    type_keys(&mut headless, "!");
    key(&mut headless, Key::Escape);
    assert!(!harness.get_field_open(), "Esc closes the list");
    assert_eq!(harness.get_field_text(), "done!", "and keeps the text");
    headless.caret_to_start();
    settle(&mut headless);
    type_keys(&mut headless, "<");
    assert_eq!(harness.get_field_text(), "<done!", "Home moved the caret");
    key(&mut headless, Key::Escape);
    key(&mut headless, Key::DownArrow);
    headless.wait(FADE);
    assert!(harness.get_field_open(), "↓ opens the list");
    key(&mut headless, Key::Return);
    assert_eq!(probe.get_last_chosen(), 1, "↓ started on the first item");
    key(&mut headless, Key::Escape);
    key(&mut headless, Key::Escape);
    assert_eq!(harness.get_field_text(), "", "the second Esc clears");
    assert!(harness.get_field_focus(), "and keeps the focus");

    // With nothing highlighted, Enter searches and closes the list.
    type_keys(&mut headless, "ab");
    assert!(harness.get_field_open());
    let searches = probe.get_requests();
    key(&mut headless, Key::Return);
    assert_eq!(probe.get_requests(), searches + 1, "Enter searched");
    assert_eq!(probe.get_last_request(), "ab");
    assert!(!harness.get_field_open(), "Enter closes the list");

    // The pointer: over a row it highlights without taking the focus, a click chooses the row under it; a click
    // outside closes the list, and the next letter opens it again.
    type_keys(&mut headless, "c");
    headless.wait(FADE);
    let size_row = row(2);
    headless.hover(size_row.0, size_row.1);
    settle(&mut headless);
    type_keys(&mut headless, "d");
    assert_eq!(
        harness.get_field_text(),
        "abcd",
        "the pointer left the focus in the text"
    );
    let done_row = row(5);
    headless.click(done_row.0, done_row.1);
    settle(&mut headless);
    assert_eq!(
        probe.get_last_chosen(),
        5,
        "the click chose the row under it"
    );
    assert!(!harness.get_field_open());
    type_keys(&mut headless, "e");
    headless.wait(FADE);
    assert!(harness.get_field_open());
    headless.click(WIDTH as f32 - OUTSIDE, HEIGHT as f32 / 2.0);
    settle(&mut headless);
    assert!(!harness.get_field_open(), "a click outside closes the list");

    // The error's reason shows under the field; it moves above while the list is under it, and back under once the
    // list closes.
    harness.set_error_text("\"sise:\" is not a filter".into());
    settle(&mut headless);
    headless.wait(FADE);
    assert!(harness.get_error_shown());
    assert!(
        drawn(&headless, x + INDENT, y + BOX + OUTSIDE),
        "the reason is under the field"
    );
    type_keys(&mut headless, "f");
    assert!(harness.get_field_open(), "the next letter opens it again");
    headless.wait(FADE);
    assert!(
        drawn(&headless, x + INDENT, y - OUTSIDE),
        "the reason is above the field"
    );
    save_shot(&headless, "error");
    key(&mut headless, Key::Escape);
    headless.wait(FADE);
    assert!(
        !drawn(&headless, x + INDENT, y - OUTSIDE),
        "nothing above once the list is closed"
    );
    assert!(
        drawn(&headless, x + INDENT, y + BOX + OUTSIDE),
        "the reason is back under the field"
    );
    harness.set_error_text("".into());

    // ↑ on the closed list opens it on its last item.
    key(&mut headless, Key::UpArrow);
    headless.wait(FADE);
    assert!(harness.get_field_open(), "↑ opens the list");
    key(&mut headless, Key::Return);
    assert_eq!(probe.get_last_chosen(), 5, "↑ started on the last item");
    assert_eq!(harness.get_field_text(), "done");

    // Closed, End moves the caret: back at the start, End takes it to the end again.
    headless.caret_to_start();
    settle(&mut headless);
    headless.caret_to_end();
    settle(&mut headless);
    type_keys(&mut headless, "x");
    assert_eq!(harness.get_field_text(), "donex", "End moved the caret");

    // Open, the arrows go round: ↑ from the first item is the last.
    // `last_chosen` is already 5 from the ↑ above, so the choice itself is what is read: one more, and the last
    // suggestion's text in the field (a search would leave «donex»).
    let chosen_before = probe.get_chosen();
    key(&mut headless, Key::DownArrow);
    key(&mut headless, Key::UpArrow);
    key(&mut headless, Key::Return);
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

    // PgUp moves up a page: from the last item, to the first.
    type_keys(&mut headless, "y");
    key(&mut headless, Key::End);
    key(&mut headless, Key::PageUp);
    key(&mut headless, Key::Return);
    assert_eq!(probe.get_last_chosen(), 1, "PgUp from the last item");
    assert_eq!(harness.get_field_text(), "ext:");

    // Typing again drops the highlight: Enter then searches instead of choosing.
    let chosen = probe.get_chosen();
    key(&mut headless, Key::DownArrow);
    type_keys(&mut headless, "z");
    let searches = probe.get_requests();
    key(&mut headless, Key::Return);
    assert_eq!(probe.get_chosen(), chosen, "typing dropped the highlight");
    assert_eq!(probe.get_requests(), searches + 1, "Enter searched");

    // The pointer highlights the row under it: Enter chooses that row. It moves there from the row above: a list
    // hovers nothing for a pointer that has not moved since it opened.
    type_keys(&mut headless, "w");
    headless.wait(FADE);
    let size_row = row(2);
    headless.sweep(row(1), size_row, 4);
    settle(&mut headless);
    key(&mut headless, Key::Return);
    assert_eq!(
        probe.get_last_chosen(),
        2,
        "the pointer highlighted the row under it"
    );

    // Shift+Tab closes the list and moves on.
    assert!(harness.get_field_open());
    key(&mut headless, Key::Backtab);
    assert!(!harness.get_field_open(), "Shift+Tab closes the list");
    assert!(!harness.get_field_focus(), "and moves on");
    headless.click(text.0, text.1);
    settle(&mut headless);

    // Tab closes the list and moves on.
    type_keys(&mut headless, "g");
    assert!(harness.get_field_open());
    key(&mut headless, Key::Tab);
    assert!(!harness.get_field_open(), "Tab closes the list");
    assert!(!harness.get_field_focus(), "and moves on");

    // Low in the window the list opens above the field.
    let low_y = harness.get_low_y();
    headless.click(x + TEXT_X, low_y + BOX / 2.0);
    type_keys(&mut headless, "e");
    headless.wait(FADE);
    assert!(harness.get_low_open());
    assert!(
        drawn(&headless, x + INDENT, low_y - OUTSIDE),
        "the list is above the field"
    );
    save_shot(&headless, "above");
    key(&mut headless, Key::Escape);

    // Busy: a ring in the icon's place, turning; still with reduced motion.
    let turning = ring_pixels(&headless, &harness);
    headless.wait(QUARTER_TURN);
    assert_ne!(ring_pixels(&headless, &harness), turning, "the ring turns");
    save_shot(&headless, "busy");
    harness.set_reduced(true);
    settle(&mut headless);
    headless.request_redraw();
    settle(&mut headless);
    let still = ring_pixels(&headless, &harness);
    headless.wait(QUARTER_TURN);
    assert_eq!(
        ring_pixels(&headless, &harness),
        still,
        "reduced motion: the ring stays"
    );
    harness.set_busy_on(false);
    settle(&mut headless);
    assert_ne!(
        ring_pixels(&headless, &harness),
        still,
        "not busy: the icon is back"
    );
    harness.set_reduced(false);
}

/// A suggestion's tooltip is drawn over the list: the disabled «attr:» says why after the delay, over the rows under
/// it, and closing the list takes it away for good.
#[test]
fn a_suggestions_tooltip_shows_over_the_list() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitSearchSuggestionsHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);
    let (x, y) = (harness.get_field_x(), harness.get_field_y());
    let list_top = y + BOX + LIST_TOP;
    let reason = harness
        .global::<KitSearchSuggestionsProbe>()
        .get_entries()
        .row_data(3)
        .expect("the disabled entry")
        .reason
        .to_string();
    headless.click(x + TEXT_X, y + BOX / 2.0);
    type_keys(&mut headless, "e");
    headless.wait(FADE);
    assert!(harness.get_field_open(), "typing opens the suggestions");

    // «attr:», the fourth row; under it a separator and «done».
    headless.hover(x + TEXT_X, list_top + ROW * 3.0 + ROW / 2.0);
    settle(&mut headless);
    let below = |headless: &Headless| -> Vec<[u8; 4]> {
        let rows = (list_top + ROW * 4.0) as usize..(list_top + ROW * 5.0 + SEPARATOR) as usize;
        let columns = (x + INDENT) as usize..(x + harness.get_field_width() - INDENT) as usize;
        rows.flat_map(|row| columns.clone().map(move |column| (column, row)))
            .map(|(column, row)| headless.pixel(column, row))
            .collect()
    };
    let list_only = below(&headless);
    headless.wait(TOOLTIP_WAIT);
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
    save_shot(&headless, "row-tooltip");

    key(&mut headless, Key::Escape);
    assert!(!harness.get_field_open(), "Esc closes the list");
    assert_eq!(bubble(&harness), None, "the tooltip goes with the list");
    // Opened again, the list shows no tooltip until a row asks for one.
    type_keys(&mut headless, "x");
    headless.wait(FADE);
    assert!(harness.get_field_open(), "typing opens the list again");
    assert_eq!(
        bubble(&harness),
        None,
        "the list opens again without the old tooltip"
    );

    // Typing that takes «attr:» out from under the pointer takes its tooltip too: «ext» leaves «ext:» only.
    headless.hover(x + TEXT_X, list_top + ROW + ROW / 2.0);
    settle(&mut headless);
    headless.hover(x + TEXT_X, list_top + ROW * 3.0 + ROW / 2.0);
    headless.wait(TOOLTIP_WAIT);
    assert_eq!(
        bubble(&harness).as_deref(),
        Some(reason.as_str()),
        "«attr:» says why again"
    );
    type_keys(&mut headless, "t");
    settle(&mut headless);
    assert!(harness.get_field_open(), "the list stays open on «ext:»");
    assert_eq!(bubble(&harness), None, "the tooltip goes with its row");
}

/// Opens the list under the field: a click into its text, then a letter.
fn open_list(headless: &mut Headless, harness: &KitSearchSuggestionsHarness) {
    let (x, y) = (harness.get_field_x(), harness.get_field_y());
    headless.click(x + TEXT_X, y + BOX / 2.0);
    type_keys(headless, "e");
    headless.wait(FADE);
    assert!(harness.get_field_open(), "typing opens the suggestions");
}

/// A click as a user makes it: the press, a frame, the release, then the frames that follow.
fn click_slowly(headless: &mut Headless, x: f32, y: f32) {
    headless.press(x, y);
    headless.frame();
    headless.release(x, y);
    settle(headless);
}

/// A click on the field's clear `x` while the list shows closes the list and clears the field: one click, not two
/// (Windows: a combo box's list hands on the click outside it).
#[test]
fn a_click_on_the_clear_x_over_an_open_list_clears_at_once() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitSearchSuggestionsHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);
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
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitSearchSuggestionsHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);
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

/// The list fades out as a menu does: closed for the user at once, still drawn mid-fade, gone after it, and at once
/// under reduced motion. Tab closes the popup at once, before the focus moves on: a popup closing later would bring
/// the focus back to the text.
#[test]
fn the_suggestions_fade_out_and_tab_leaves_the_focus_where_it_went() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitSearchSuggestionsHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);
    let (x, y) = (harness.get_field_x(), harness.get_field_y());
    let inside = (x + INDENT, y + BOX + OUTSIDE);
    let ground = headless.pixel(GROUND.0, GROUND.1);
    let open = |headless: &mut Headless| {
        type_keys(headless, "e");
        headless.wait(FADE);
        assert!(harness.get_field_open(), "typing opens the suggestions");
    };
    headless.click(x + TEXT_X, y + BOX / 2.0);
    open(&mut headless);
    let list = headless.pixel(inside.0 as usize, inside.1 as usize);
    assert_ne!(list, ground, "the list is drawn");

    // Esc: closed for the user at once, still drawn, fading, in the next frame; gone after the fade.
    key(&mut headless, Key::Escape);
    assert!(!harness.get_field_open(), "Esc closes the list at once");
    headless.advance(INTO_EXIT);
    headless.frame();
    let fading = headless.pixel(inside.0 as usize, inside.1 as usize);
    assert!(
        fading != list && fading != ground,
        "the list fades out: {list:?} → {fading:?} → {ground:?}"
    );
    headless.wait(MENU_FADE);
    assert!(!drawn(&headless, inside.0, inside.1), "gone after the fade");
    assert!(harness.get_field_focus(), "the text keeps the focus");

    // Tab moves on, and the list closing does not bring the focus back.
    type_keys(&mut headless, "x");
    headless.wait(FADE);
    assert!(harness.get_field_open());
    key(&mut headless, Key::Tab);
    headless.wait(MENU_FADE);
    assert!(
        !harness.get_field_focus(),
        "Tab moved on, and the focus stays where it went"
    );

    // Reduced motion: gone at once.
    harness.set_reduced(true);
    headless.click(x + TEXT_X, y + BOX / 2.0);
    open(&mut headless);
    key(&mut headless, Key::Escape);
    assert!(
        !drawn(&headless, inside.0, inside.1),
        "reduced motion: gone at once"
    );
    harness.set_reduced(false);
}
