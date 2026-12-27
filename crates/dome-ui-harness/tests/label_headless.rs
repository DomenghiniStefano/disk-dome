//! The Label off screen (`crates/dome-ui/ui/components/label/label.slint`, `docs/slint.md` › Typography), on its test
//! window `KitLabelHarness`: a text that fits is not cut and one in a narrow box is, on one line; a sentence wraps
//! between words and a path anywhere, neither cut; `max-lines` holds a text to that many lines of the font, cut, with
//! nothing drawn under them; a wrapped text starts at the top of a taller box. A
//! `SelectableLabel` is selected by a drag and by Ctrl+A, cleared by a click, a right click on it reaches the context
//! menu's area and keeps the selection for «Copy», a double click selects a word and a triple click the line, and Tab
//! reaches it and shows the focus ring, which a click does not (the Kit's forced focus draws it too); a screen reader
//! hears the focused `TextInput` as a read-only text input whose value is the label, said once, and cannot set it.

use crate::generated::{InputMode, KitLabelHarness, Theme};
use std::time::Duration;

dome_ui_harness::test_window!("kit-label-harness");

use dome_ui_headless::Headless;
use dome_ui_headless::pixels::rgba;
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::ComponentHandle;
use slint::platform::Key;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// `Type.line(body)`: a single-line label is exactly that tall (`docs/slint.md` › Typography).
const BODY_LINE: f32 = 18.0;
/// Longer than a double click's interval: the next click counts as a first one.
const CLICK_PAUSE: Duration = Duration::from_secs(1);
/// The harness's selectable label (`pick`).
const PICK_TEXT: &str = "Select this whole line of text";
/// Where the focus ring is drawn, left of the label: past `focus-gap` (1), inside the `border-focus` (2) line.
const RING_OUT: f32 = 2.0;

fn open() -> (Headless, KitLabelHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitLabelHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

/// The selectable label's left edge, the middle of its line and its width.
fn pick(harness: &KitLabelHarness) -> (f32, f32, f32) {
    (
        harness.get_pick_x(),
        harness.get_pick_y() + BODY_LINE / 2.0,
        harness.get_pick_width(),
    )
}

/// Selects the selectable label's text by dragging across it.
fn drag_across(headless: &mut Headless, harness: &KitLabelHarness) {
    let (x, y, width) = pick(harness);
    headless.press(x + 1.0, y);
    headless.hover(x + width - 1.0, y);
    headless.release(x + width - 1.0, y);
    headless.settle();
}

#[test]
fn a_one_line_label_is_cut_only_in_a_narrow_box() {
    let (_headless, harness) = open();

    // A short text fits, a long one in the narrow box is cut, and both are one body line tall.
    assert!(!harness.get_short_cut(), "a text that fits is not cut");
    assert!(harness.get_long_cut(), "a long text in a narrow box is cut");
    assert_eq!(harness.get_single_height(), BODY_LINE);
}

#[test]
fn a_sentence_wraps_between_words_without_being_cut() {
    let (_headless, harness) = open();

    assert!(!harness.get_sentence_cut(), "a wrapped sentence is not cut");
    assert!(
        harness.get_sentence_height() > 3.0 * BODY_LINE,
        "it takes several lines: {}",
        harness.get_sentence_height()
    );
}

#[test]
fn a_path_wraps_anywhere_without_being_cut() {
    let (_headless, harness) = open();

    // A path has no spaces.
    assert!(
        !harness.get_path_cut(),
        "a path wrapped anywhere is not cut"
    );
    assert!(
        harness.get_path_height() > BODY_LINE,
        "it takes more than one line: {}",
        harness.get_path_height()
    );
}

#[test]
fn max_lines_holds_a_text_to_that_many_lines_and_cuts_it() {
    let (_headless, harness) = open();

    // Held to two and to three lines: each is that many lines of the font (2 : 3), shorter than the whole text,
    // and cut.
    let two = harness.get_two_height();
    let three = harness.get_three_height();
    assert!(
        (two * 3.0 - three * 2.0).abs() < 0.01,
        "two and three lines step by the same line: {two} and {three}"
    );
    assert!(
        three < harness.get_sentence_height(),
        "held shorter than the whole text"
    );
    assert!(harness.get_two_cut(), "a text held to two lines is cut");
}

#[test]
fn nothing_is_drawn_under_the_last_held_line() {
    let (headless, harness) = open();

    // The band of one more line under the second is the window's ground.
    let two = harness.get_two_height();
    let x0 = harness.get_two_x() as usize;
    let top = (harness.get_two_y() + two).ceil() as usize + 1;
    let ground = headless.pixel(WIDTH as usize - 4, HEIGHT as usize - 4);
    let drawn = (top..top + (two / 2.0) as usize)
        .flat_map(|y| (x0..x0 + harness.get_narrow() as usize).map(move |x| (x, y)))
        .filter(|&(x, y)| headless.pixel(x, y) != ground)
        .count();
    assert_eq!(drawn, 0, "nothing drawn under the second line");
}

#[test]
fn a_drag_selects_a_selectable_labels_text() {
    let (mut headless, harness) = open();

    assert!(!harness.get_pick_selected(), "nothing selected at rest");
    drag_across(&mut headless, &harness);
    assert!(harness.get_pick_selected(), "a drag selects the text");
}

#[test]
fn a_right_click_asks_for_the_menu_and_keeps_the_selection() {
    let (mut headless, harness) = open();
    let (x, y, _) = pick(&harness);
    // A selection for «Copy» to work on.
    drag_across(&mut headless, &harness);

    // The right click still reaches the area that asks for a context menu.
    headless.right_click(x + 4.0, y);
    headless.settle();
    assert_eq!(
        harness.get_menu_requests(),
        1,
        "the right click asks for the menu"
    );
    assert!(
        harness.get_pick_selected(),
        "the selection stays for the menu"
    );
}

#[test]
fn a_click_clears_the_selection() {
    let (mut headless, harness) = open();
    let (x, y, _) = pick(&harness);
    // A selection to clear, left as the right click's test leaves it.
    drag_across(&mut headless, &harness);
    headless.right_click(x + 4.0, y);
    headless.settle();

    headless.click(x + 4.0, y);
    headless.settle();
    assert!(!harness.get_pick_selected(), "a click clears the selection");
}

#[test]
fn ctrl_a_selects_the_whole_text() {
    let (mut headless, harness) = open();
    let (x, y, _) = pick(&harness);
    // The focus on the label with nothing selected: a selection, a right click, then the click that clears it.
    drag_across(&mut headless, &harness);
    headless.right_click(x + 4.0, y);
    headless.settle();
    headless.click(x + 4.0, y);
    headless.settle();

    headless.press_text_with(Key::Control, "a");
    headless.settle();
    assert!(harness.get_pick_selected(), "Ctrl+A selects the whole text");
}

#[test]
fn a_double_click_selects_a_word_and_a_third_click_the_line() {
    let (mut headless, harness) = open();
    let (x, y, width) = pick(&harness);

    // The selection's fill covers more of the label: counted as the pixels that differ from the label with nothing
    // selected.
    headless.wait(CLICK_PAUSE);
    headless.click(x + 4.0, y);
    headless.wait(CLICK_PAUSE);
    headless.settle();
    let band = |headless: &Headless| {
        let top = harness.get_pick_y() as usize;
        let left = x as usize;
        (top..top + BODY_LINE as usize)
            .flat_map(|row| (left..left + width as usize).map(move |column| (column, row)))
            .map(|(column, row)| headless.pixel(column, row))
            .collect::<Vec<_>>()
    };
    let rest = band(&headless);
    let selected = |headless: &Headless| {
        band(headless)
            .iter()
            .zip(&rest)
            .filter(|(now, before)| now != before)
            .count()
    };
    headless.double_click(x + 4.0, y);
    headless.settle();
    let word = selected(&headless);
    assert!(word > 0, "a double click selects a word");
    headless.click(x + 4.0, y);
    headless.settle();
    let line = selected(&headless);
    assert!(
        line > 3 * word,
        "a triple click selects the line, not the word: {line} against {word}"
    );
}

#[test]
fn tab_reaches_a_selectable_label() {
    let (mut headless, harness) = open();
    let (x, y, _) = pick(&harness);
    // The focus on the label with its text selected, so leaving it is seen.
    headless.click(x + 4.0, y);
    headless.settle();
    headless.press_text_with(Key::Control, "a");
    headless.settle();

    // Shift+Tab takes the focus away (Ctrl+A then selects nothing), Tab brings it back.
    headless.press_key_with(Key::Shift, Key::Tab);
    headless.settle();
    headless.press_text_with(Key::Control, "a");
    headless.settle();
    assert!(!harness.get_pick_selected(), "the focus left the label");
    headless.press_key(Key::Tab);
    headless.settle();
    headless.press_text_with(Key::Control, "a");
    headless.settle();
    assert!(harness.get_pick_selected(), "Tab reaches the label");
}

#[test]
fn a_wrapped_text_starts_at_the_top_of_a_taller_box() {
    let (headless, harness) = open();

    // Ink on its first line, none under it.
    let (left, right) = (
        harness.get_tall_x() as usize,
        (harness.get_tall_x() + harness.get_narrow()) as usize,
    );
    let top = harness.get_tall_y() as usize;
    let ground = headless.pixel(WIDTH as usize - 4, HEIGHT as usize - 4);
    assert!(
        headless
            .ink_columns(left..right, top..top + BODY_LINE as usize, ground)
            .is_some(),
        "the text is on the first line"
    );
    let under = top + BODY_LINE as usize + 2;
    assert_eq!(
        headless.ink_columns(
            left..right,
            under..top + harness.get_tall_height() as usize,
            ground
        ),
        None,
        "nothing under the first line"
    );
}

/// Reached by Tab, the selectable label shows the focus ring; focused by a click, it does not.
#[test]
fn tab_shows_the_focus_ring_on_a_selectable_label() {
    let (mut headless, harness) = open();
    let (x, y, _) = pick(&harness);
    let focus = rgba(harness.global::<Theme>().get_focus());
    let (ring, middle) = ((x - RING_OUT) as usize, y as usize);

    headless.click(x + 4.0, y);
    headless.settle();
    assert_ne!(headless.pixel(ring, middle), focus, "a click shows no ring");
    headless.press_key_with(Key::Shift, Key::Tab);
    headless.settle();
    headless.press_key(Key::Tab);
    headless.settle();
    assert_eq!(
        headless.pixel(ring, middle),
        focus,
        "reached by Tab, the label shows the focus ring"
    );
}

/// The Kit's forced focus draws the ring on a selectable label that has no focus.
#[test]
fn the_kits_forced_focus_draws_the_ring_on_a_selectable_label() {
    let (headless, harness) = open();
    let focus = rgba(harness.global::<Theme>().get_focus());

    assert_eq!(
        headless.pixel(
            (harness.get_forced_x() - RING_OUT) as usize,
            (harness.get_forced_y() + BODY_LINE / 2.0) as usize
        ),
        focus
    );
}

/// The selectable label's text as a screen reader finds it: the one read-only text input whose value is `PICK_TEXT`.
fn pick_text(harness: &KitLabelHarness) -> ElementHandle {
    let mut found: Vec<ElementHandle> =
        ElementHandle::find_by_element_type_name(harness, "TextInput")
            .filter(|element| element.accessible_value().as_deref() == Some(PICK_TEXT))
            .collect();
    assert_eq!(found.len(), 1, "one text input holds {PICK_TEXT}");
    found.remove(0)
}

/// What Tab lands on, the `TextInput`, is what a screen reader hears: a read-only text input (Windows' read-only Edit,
/// whose text Narrator can select) whose value is the label's text, with no name repeating it (Narrator would say it
/// twice), and the component around it says nothing of its own.
#[test]
fn a_screen_reader_hears_the_focused_selectable_label_as_a_read_only_text_input() {
    let (_headless, harness) = open();

    let text = pick_text(&harness);
    assert_eq!(
        text.accessible_role(),
        Some(AccessibleRole::TextInput),
        "the role is on the element that takes the focus"
    );
    assert_eq!(text.accessible_read_only(), Some(true));
    assert!(
        text.accessible_label().unwrap_or_default().is_empty(),
        "the text is said once, as the value"
    );
}

/// A screen reader's SetValue cannot rewrite a read-only label: its text stays the screen's.
#[test]
fn a_screen_reader_cannot_set_a_selectable_labels_text() {
    let (mut headless, harness) = open();

    pick_text(&harness).set_accessible_value("Rewritten");
    headless.settle();
    assert_eq!(
        pick_text(&harness).accessible_value().as_deref(),
        Some(PICK_TEXT)
    );
}

/// A click into a selectable label after a Tab elsewhere shows no ring: the ring says the focus came by Tab, and the
/// keyboard flag that Tab left on does not.
#[test]
fn a_click_after_a_tab_elsewhere_shows_no_ring_on_a_selectable_label() {
    let (mut headless, harness) = open();
    let (x, y, _) = pick(&harness);
    let focus = rgba(harness.global::<Theme>().get_focus());
    let (ring, middle) = ((x - RING_OUT) as usize, y as usize);

    headless.click(x + 4.0, y);
    headless.settle();
    // On to the next label, which hears the Tab and turns the keyboard flag on.
    headless.press_key(Key::Tab);
    headless.settle();
    assert!(
        harness.global::<InputMode>().get_keyboard(),
        "the Tab elsewhere left the keyboard flag on"
    );
    headless.click(x + 4.0, y);
    headless.settle();
    assert_ne!(headless.pixel(ring, middle), focus, "a click shows no ring");
}
