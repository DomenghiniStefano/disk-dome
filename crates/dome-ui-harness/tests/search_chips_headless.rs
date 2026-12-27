//! The SearchField's chips off screen (`crates/dome-ui/ui/components/search-field/search-field.slint`,
//! `crates/dome-ui/ui/components/chip/chip.slint`, § 6.6), on its test window `KitSearchChipsHarness`, with the test as
//! the owner: a word `key:value` is a complete filter. The placeholder shows only with no text and no chip. Space after
//! a complete filter makes a chip and types nothing, Space after another word or before the end types a space; Enter
//! makes the chip and searches; Backspace in an empty text removes the last chip; a click on a chip says so and leaves
//! the focus in the text, on its `x` removes it; Esc and the clear `x` empty the text and the chips. Many chips keep
//! the field's height and scroll sideways so the typed text shows, clipped at the icon; fewer chips bring the line's
//! start back.
//!
//! The arrows walk the chips with the focus kept in the text (← from its start, ← →, → back to the text, Delete and
//! Backspace removing the chosen one, Esc or typing back to the text), the chosen chip wearing the focus ring and
//! said as the text's description.
//!
//! `DISKDOME_KIT_SHOTS=<folder>` also saves a few chips and many, in both themes.

use std::cell::RefCell;
use std::rc::Rc;

dome_ui_harness::test_window!("kit-search-chips-harness");

use crate::generated::{KitSearchChipsHarness, SearchFieldChip, Theme, ThemeMode};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{bubble, description};
use dome_ui_headless::waits::{PAST_FAST, PAST_SEARCH_REST};
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::platform::Key;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// `control`, the field's height (`docs/slint.md` › Sizes and density).
const BOX: f32 = 28.0;
/// Where the chips start: `field-pad-x` 6, the `search` icon 16 and its gap `space-4` 4
/// (`crates/dome-ui/ui/components/search-field/search-field.slint`).
const STRIP_X: f32 = 6.0 + 16.0 + 4.0;
/// A chip's `x` is centred `dismiss-sm` / 2 (8) plus the chip's own inset ((24 − 16) / 2) from its right end
/// (`crates/dome-ui/ui/components/chip/chip.slint`); the clear `x`, a small button (24), sits `field-pad-end` (2) from
/// the field's end.
const CHIP_X_FROM_END: f32 = 4.0 + 8.0;
const CLEAR_FROM_END: f32 = 2.0 + 12.0;
/// Into a chip's label, and into the empty text after the chips.
const INTO_CHIP: f32 = 10.0;
const INTO_TEXT: f32 = 220.0;
/// The columns looked at just before the clear `x`, and how many chips make the line overflow.
const END_SPAN: f32 = 60.0;
const MANY: usize = 10;
/// `chip-min-w` (`crates/dome-ui/ui/components/chip/chip.slint`): how narrow a chip would give way to outside a field.
const CHIP_MIN: f32 = 48.0;
/// The icon's slot, from `field-pad-x` (6) to the chips' start less its gap `space-4` (4).
const ICON_FROM: f32 = 6.0;
const ICON_GAP: f32 = 4.0;
/// Past a chip's end, its gap `space-4` (4) and the caret after it; the run of columns looked at there.
const PAST_CARET: f32 = 10.0;
const PLACEHOLDER_SPAN: f32 = 60.0;
/// Inside the field, in its start padding: the field's ground.
const GROUND_IN: f32 = 3.0;
/// The focus ring's middle column from the chip's edge: `focus-gap` 1, then `border-focus` 2
/// (`crates/dome-ui/ui/primitives/focus-ring.slint`).
const RING_OUT: f32 = 2.0;
/// `field-pad-end` (2): the box's end padding, after the clear `x`, which no control takes.
const FIELD_PAD_END: f32 = 2.0;
/// A filter wider than the whole field (`search-w`, 320) in any font: its chip is cut at the line's width.
const LONG_CHIP: &str =
    "name:a-file-name-long-enough-to-be-wider-than-the-whole-search-field-in-any-font.mp4";

/// The owner's rule: the text's last word `key:value` is a complete filter; the words before it stay.
fn complete_filter(text: &str) -> Option<(String, String)> {
    let (rest, last) = text.rsplit_once(' ').unwrap_or(("", text));
    let (key, value) = last.split_once(':')?;
    (!key.is_empty() && !value.is_empty()).then(|| (rest.trim_end().to_string(), last.to_string()))
}

fn chip(text: &str) -> SearchFieldChip {
    SearchFieldChip {
        text: SharedString::from(text),
        ..Default::default()
    }
}

fn texts(chips: &VecModel<SearchFieldChip>) -> Vec<String> {
    chips.iter().map(|chip| chip.text.to_string()).collect()
}

/// The prefix of this test's shots (`Headless::save_shot`).
const SHOTS: &str = "search-chips";

/// The pixels of a run of columns across the middle of the field.
fn span(headless: &Headless, from: f32, to: f32, middle: f32) -> Vec<[u8; 4]> {
    (from as usize..to as usize)
        .map(|x| headless.pixel(x, middle as usize))
        .collect()
}
/// The field's placeholder, which names its text for screen readers.
const PLACEHOLDER: &str = "Search names, types and sizes";

/// The test as the owner: it removes a chip, or all of them, when the field asks.
fn remove_when_asked(harness: &KitSearchChipsHarness, chips: &Rc<VecModel<SearchFieldChip>>) {
    harness.on_chip_removed({
        let chips = chips.clone();
        move |index| {
            chips.remove(index as usize);
        }
    });
    harness.on_chips_cleared({
        let chips = chips.clone();
        move || chips.set_vec(Vec::new())
    });
}

/// The test as the owner of the harness's field: its chips, and what the field asked and said.
struct Owner {
    headless: Headless,
    harness: KitSearchChipsHarness,
    chips: Rc<VecModel<SearchFieldChip>>,
    asked: Rc<RefCell<Vec<String>>>,
    clicked: Rc<RefCell<Vec<i32>>>,
}

/// The harness shown, its field holding these chips and no focus; the test makes, removes and notes chips as the field
/// asks.
fn open(held: &[&str]) -> Owner {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitSearchChipsHarness::new().expect("the harness compiles");
    // The words are checked in English whatever the PC's language is.
    slint::select_bundled_translation("en").expect("English is the source");
    design_system::install(&harness);

    let chips = Rc::new(VecModel::from(
        held.iter().map(|text| chip(text)).collect::<Vec<_>>(),
    ));
    harness.set_chips(ModelRc::from(chips.clone()));
    let asked = Rc::new(RefCell::new(Vec::<String>::new()));
    let clicked = Rc::new(RefCell::new(Vec::<i32>::new()));
    harness.on_chip_requested({
        let (chips, asked, weak) = (chips.clone(), asked.clone(), harness.as_weak());
        move |text| {
            asked.borrow_mut().push(text.to_string());
            let Some((rest, filter)) = complete_filter(&text) else {
                return false;
            };
            chips.push(chip(&filter));
            if let Some(harness) = weak.upgrade() {
                harness.set_field_text(rest.into());
            }
            true
        }
    });
    remove_when_asked(&harness, &chips);
    harness.on_chip_clicked({
        let clicked = clicked.clone();
        move |index| clicked.borrow_mut().push(index)
    });
    harness.set_lone_text("ext:mp4".into());
    harness.show().expect("the harness shows off screen");
    headless.settle();
    Owner {
        headless,
        harness,
        chips,
        asked,
        clicked,
    }
}

/// The harness shown, its field holding these chips, the focus in the empty text; the test removes chips when the
/// field asks.
fn field_with_chips(
    texts: &[&str],
) -> (
    Headless,
    KitSearchChipsHarness,
    Rc<VecModel<SearchFieldChip>>,
) {
    let Owner {
        mut headless,
        harness,
        chips,
        ..
    } = open(texts);
    // A click on the leading icon puts the focus in the text, wherever the chips end.
    let (x, y) = (harness.get_field_x(), harness.get_field_y());
    headless.click(x + ICON_FROM + ICON_GAP, y + BOX / 2.0);
    headless.settle();
    assert!(harness.get_field_focus(), "the focus is in the text");
    (headless, harness, chips)
}

/// The field's start and width, its vertical middle and where its chips start.
#[derive(Clone, Copy)]
struct Place {
    x: f32,
    width: f32,
    middle: f32,
    strip: f32,
}

fn place(harness: &KitSearchChipsHarness) -> Place {
    let (x, y, width) = (
        harness.get_field_x(),
        harness.get_field_y(),
        harness.get_field_width(),
    );
    let middle = y + BOX / 2.0;
    let strip = x + STRIP_X;
    Place {
        x,
        width,
        middle,
        strip,
    }
}

/// Focuses the empty text, types a filter and presses Space, which makes its chip, then lets the search's rest pass.
fn chip_by_space(headless: &mut Headless, at: Place) {
    headless.click(at.x + INTO_TEXT, at.middle);
    headless.type_keys("ext:mp4");
    headless.key(Key::Space);
    headless.wait(PAST_SEARCH_REST);
}

/// A chip, then «holiday» with a space after it and one before it.
fn text_beside_a_chip(headless: &mut Headless, at: Place) {
    chip_by_space(headless, at);
    headless.type_keys("holiday");
    headless.key(Key::Space);
    headless.caret_to_start();
    headless.settle();
    headless.key(Key::Space);
}

/// The focus in the text, a chip made and dropped with the clear `x`, then many chips: the line overflows.
fn many_chips(headless: &mut Headless, chips: &VecModel<SearchFieldChip>, at: Place) {
    headless.click(at.x + INTO_TEXT, at.middle);
    headless.type_keys("type:video ");
    headless.click(at.x + at.width - CLEAR_FROM_END, at.middle);
    headless.settle();
    chips.set_vec(
        (0..MANY)
            .map(|at| chip(&format!("ext:type{at}")))
            .collect::<Vec<_>>(),
    );
    headless.settle();
}

/// The chip the arrows chose, as a screen reader hears it: the field's description, when it names one of its chips
/// (otherwise it counts them).
fn chosen(harness: &KitSearchChipsHarness, chips: &VecModel<SearchFieldChip>) -> Option<String> {
    ElementHandle::find_by_accessible_label(harness, PLACEHOLDER)
        .find(|element| element.accessible_role() == Some(AccessibleRole::Search))
        .and_then(|field| field.accessible_description())
        .map(|description| description.to_string())
        .filter(|description| texts(chips).contains(description))
}

#[test]
fn the_placeholder_shows_in_an_empty_field() {
    let Owner {
        headless, harness, ..
    } = open(&[]);
    let Place {
        x, middle, strip, ..
    } = place(&harness);
    let ground = headless.pixel((x + GROUND_IN) as usize, middle as usize);
    assert!(
        span(&headless, strip, strip + PLACEHOLDER_SPAN, middle)
            .iter()
            .any(|pixel| *pixel != ground),
        "the placeholder shows in an empty field"
    );
}

#[test]
fn space_after_a_complete_filter_makes_a_chip_and_searches_after_the_rest() {
    let Owner {
        mut headless,
        harness,
        chips,
        ..
    } = open(&[]);
    let Place {
        x, middle, strip, ..
    } = place(&harness);
    // The text's room after a chip as wide as the lone one.
    let lone = harness.get_lone_width();
    let after_chip = |headless: &Headless| {
        span(
            headless,
            strip + lone + PAST_CARET,
            strip + lone + PAST_CARET + PLACEHOLDER_SPAN,
            middle,
        )
    };
    let ground = headless.pixel((x + GROUND_IN) as usize, middle as usize);

    // Space after a complete filter makes a chip and types nothing; the search follows after the rest, as after typing.
    headless.click(x + INTO_TEXT, middle);
    assert!(harness.get_field_focus());
    headless.type_keys("ext:mp4");
    let searches = harness.get_requests();
    headless.key(Key::Space);
    assert_eq!(texts(&chips), ["ext:mp4"], "a chip");
    assert_eq!(harness.get_field_text(), "", "the filter left the text");
    assert!(
        after_chip(&headless).iter().all(|pixel| *pixel == ground),
        "no placeholder once a chip leads the empty text"
    );
    assert_eq!(harness.get_requests(), searches, "not at once");
    headless.wait(PAST_SEARCH_REST);
    assert_eq!(harness.get_requests(), searches + 1, "after the rest");
    headless.save_shot(SHOTS, "one");
}

#[test]
fn space_elsewhere_types_a_space() {
    let Owner {
        mut headless,
        harness,
        asked,
        ..
    } = open(&[]);
    // A chip made by Space, as in the test above: the field has asked once.
    chip_by_space(&mut headless, place(&harness));

    // After another word Space types; before the text's end it types without asking.
    headless.type_keys("holiday");
    headless.key(Key::Space);
    assert_eq!(harness.get_field_text(), "holiday ");
    assert_eq!(asked.borrow().len(), 2, "Space after the text asked");
    headless.caret_to_start();
    headless.settle();
    headless.key(Key::Space);
    assert_eq!(
        harness.get_field_text(),
        " holiday ",
        "a space at the start"
    );
    assert_eq!(asked.borrow().len(), 2, "not at the end: not asked");
}

#[test]
fn esc_empties_the_text_and_the_chips() {
    let Owner {
        mut headless,
        harness,
        chips,
        ..
    } = open(&[]);
    // A chip and a text to empty.
    text_beside_a_chip(&mut headless, place(&harness));

    // Esc empties the text and the chips, and searches; the focus stays.
    assert_eq!(chips.row_count(), 1, "a chip to drop");
    let searches = harness.get_requests();
    headless.key(Key::Escape);
    assert_eq!(harness.get_field_text(), "");
    assert!(chips.row_count() == 0, "Esc dropped the chips");
    assert_eq!(harness.get_requests(), searches + 1);
    assert!(harness.get_field_focus());
}

#[test]
fn enter_makes_the_chip_and_searches_what_is_left() {
    let Owner {
        mut headless,
        harness,
        chips,
        ..
    } = open(&[]);
    // Esc on a chip and a text, as in the test above: the searches are counted from before it.
    text_beside_a_chip(&mut headless, place(&harness));
    let searches = harness.get_requests();
    headless.key(Key::Escape);

    // Enter makes the chip and searches what is left.
    headless.type_keys("size:>1GB");
    headless.key(Key::Return);
    assert_eq!(texts(&chips), ["size:>1GB"], "Enter made the chip");
    assert_eq!(harness.get_requests(), searches + 2, "and searched");
    assert_eq!(harness.get_last_request(), "");
}

#[test]
fn backspace_takes_a_letter_then_the_last_chip() {
    let (mut headless, _harness, chips) = field_with_chips(&["size:>1GB"]);

    // Backspace takes back a letter first, then the last chip once the text is empty.
    headless.type_keys("a");
    headless.key(Key::Backspace);
    assert_eq!(
        texts(&chips),
        ["size:>1GB"],
        "the letter went, not the chip"
    );
    headless.key(Key::Backspace);
    assert!(chips.row_count() == 0, "then the chip");
}

#[test]
fn a_click_on_a_chip_says_so_and_keeps_the_focus() {
    let Owner {
        mut headless,
        harness,
        chips,
        clicked,
        ..
    } = open(&[]);
    let Place {
        x, middle, strip, ..
    } = place(&harness);
    headless.click(x + INTO_TEXT, middle);

    headless.type_keys("ext:mp4 ");
    assert_eq!(texts(&chips), ["ext:mp4"]);
    headless.click(strip + INTO_CHIP, middle);
    headless.settle();
    assert_eq!(*clicked.borrow(), [0], "the chip says it was clicked");
    assert!(harness.get_field_focus(), "the focus is in the text");
}

#[test]
fn a_click_on_a_chips_x_removes_it() {
    let Owner {
        mut headless,
        harness,
        chips,
        ..
    } = open(&[]);
    let Place {
        x, middle, strip, ..
    } = place(&harness);
    // A chip clicked, the focus in the text, as in the test above.
    headless.click(x + INTO_TEXT, middle);
    headless.type_keys("ext:mp4 ");
    headless.click(strip + INTO_CHIP, middle);
    headless.settle();

    assert_eq!(chips.row_count(), 1, "a chip to remove");
    let chip_end = strip + harness.get_lone_width();
    headless.click(chip_end - CHIP_X_FROM_END, middle);
    headless.settle();
    assert!(chips.row_count() == 0, "its `x` removed it");
    assert!(harness.get_field_focus(), "the focus stayed in the text");
}

#[test]
fn the_clear_x_shows_with_chips_alone_and_empties_the_field() {
    let Owner {
        mut headless,
        harness,
        chips,
        ..
    } = open(&[]);
    let Place {
        x, width, middle, ..
    } = place(&harness);
    headless.click(x + INTO_TEXT, middle);

    // The clear `x` shows with chips alone, and empties the field.
    headless.type_keys("type:video ");
    assert_eq!(harness.get_field_text(), "");
    headless.click(x + width - CLEAR_FROM_END, middle);
    headless.settle();
    assert!(chips.row_count() == 0, "the clear `x` dropped the chips");
}

#[test]
fn many_chips_keep_the_fields_height_and_their_whole_width() {
    let Owner {
        mut headless,
        harness,
        chips,
        ..
    } = open(&[]);
    let at = place(&harness);
    let Place {
        x, middle, strip, ..
    } = at;
    many_chips(&mut headless, &chips, at);

    assert_eq!(
        harness.get_field_height(),
        BOX,
        "the field keeps its height"
    );
    // Each chip keeps its whole width (each is longer than the lone «ext:mp4»): no field ground shows inside the first
    // one past `chip-min-w`, where a chip given way would already have ended.
    let ground = span(&headless, x + 3.0, x + 4.0, middle)[0];
    let lone = harness.get_lone_width();
    assert!(
        lone > CHIP_MIN + INTO_CHIP,
        "the lone chip is wider than the minimum"
    );
    assert!(
        span(
            &headless,
            strip + CHIP_MIN,
            strip + lone - INTO_CHIP,
            middle
        )
        .iter()
        .all(|pixel| *pixel != ground),
        "the chips keep their whole width"
    );
}

#[test]
fn the_line_scrolls_so_the_typed_text_shows_clipped_at_the_icon() {
    let Owner {
        mut headless,
        harness,
        chips,
        ..
    } = open(&[]);
    let at = place(&harness);
    let Place {
        x,
        width,
        middle,
        strip,
    } = at;
    // The leading icon's slot, which the scrolled line never covers.
    let icon_slot = |headless: &Headless| span(headless, x + ICON_FROM, strip - ICON_GAP, middle);
    let icon_at_rest = icon_slot(&headless);
    many_chips(&mut headless, &chips, at);

    let end_from = x + width - CLEAR_FROM_END - END_SPAN;
    let end_to = x + width - CLEAR_FROM_END - BOX / 2.0;
    let before = span(&headless, end_from, end_to, middle);
    headless.type_keys("WWW");
    assert_ne!(
        span(&headless, end_from, end_to, middle),
        before,
        "the typed text shows at the line's end"
    );
    assert_eq!(
        icon_slot(&headless),
        icon_at_rest,
        "the scrolled line is clipped at the icon"
    );
    headless.save_shot(SHOTS, "many");
    harness.global::<Theme>().set_mode(ThemeMode::Light);
    headless.wait(PAST_FAST);
    headless.save_shot(SHOTS, "many-light");
    harness.global::<Theme>().set_mode(ThemeMode::Dark);
    headless.wait(PAST_FAST);
}

#[test]
fn backspace_keeps_the_lines_end_in_view() {
    let Owner {
        mut headless,
        harness,
        chips,
        ..
    } = open(&[]);
    let at = place(&harness);
    let Place {
        x, width, middle, ..
    } = at;
    many_chips(&mut headless, &chips, at);
    let ground = span(&headless, x + 3.0, x + 4.0, middle)[0];
    let end_from = x + width - CLEAR_FROM_END - END_SPAN;
    let end_to = x + width - CLEAR_FROM_END - BOX / 2.0;
    // The typed text at the line's end, at rest.
    headless.type_keys("WWW");
    headless.wait(PAST_FAST);

    // Backspace takes the letters, then the last chip: the line's end stays in view, a chip before the clear `x`.
    for _ in 0.."WWW".len() + 1 {
        headless.key(Key::Backspace);
    }
    assert_eq!(chips.row_count(), MANY - 1);
    assert!(
        span(&headless, end_from, end_to, middle)
            .iter()
            .any(|pixel| *pixel != ground),
        "the line's end is still in view"
    );
}

#[test]
fn fewer_chips_bring_the_line_back_to_its_start() {
    let Owner {
        mut headless,
        harness,
        chips,
        ..
    } = open(&[]);
    let at = place(&harness);
    let Place {
        x, middle, strip, ..
    } = at;
    many_chips(&mut headless, &chips, at);
    let ground = span(&headless, x + 3.0, x + 4.0, middle)[0];
    // Scrolled to the line's end and back by a chip, as in the tests above.
    headless.type_keys("WWW");
    headless.wait(PAST_FAST);
    for _ in 0.."WWW".len() + 1 {
        headless.key(Key::Backspace);
    }

    // Fewer chips bring the line back to its start: the first chip shows where the chips start.
    chips.set_vec(vec![chip("ext:mp4")]);
    headless.settle();
    assert!(
        span(&headless, strip + 2.0, strip + INTO_CHIP, middle)
            .iter()
            .any(|pixel| *pixel != ground),
        "the first chip is back in view"
    );
}

/// ← at the text's start chooses the last chip, ← → walk the chips (← stops at the first), → past the last one goes
/// back to the text.
#[test]
fn the_arrows_walk_the_chips_from_the_texts_start() {
    let (mut headless, harness, chips) = field_with_chips(&["ext:mp4", "size:>1GB", "type:video"]);
    assert_eq!(chosen(&harness, &chips), None);
    headless.key(Key::LeftArrow);
    assert_eq!(
        chosen(&harness, &chips).as_deref(),
        Some("type:video"),
        "← chose the last chip"
    );
    headless.key(Key::LeftArrow);
    assert_eq!(chosen(&harness, &chips).as_deref(), Some("size:>1GB"));
    headless.key(Key::LeftArrow);
    headless.key(Key::LeftArrow);
    assert_eq!(
        chosen(&harness, &chips).as_deref(),
        Some("ext:mp4"),
        "← stops at the first chip"
    );
    headless.key(Key::RightArrow);
    headless.key(Key::RightArrow);
    assert_eq!(chosen(&harness, &chips).as_deref(), Some("type:video"));
    headless.key(Key::RightArrow);
    assert_eq!(
        chosen(&harness, &chips),
        None,
        "→ past the last chip is the text again"
    );
    assert!(harness.get_field_focus(), "the focus never left the text");
}

/// The chosen chip is said where the focus is: the text input's description, not only the `search` node's, which
/// Narrator does not read again while the focus stays in the text.
#[test]
fn the_text_that_holds_the_focus_says_the_chosen_chip() {
    let (mut headless, harness, _chips) = field_with_chips(&["ext:mp4", "size:>1GB"]);
    headless.key(Key::LeftArrow);
    assert_eq!(
        description(&harness, PLACEHOLDER, AccessibleRole::TextInput),
        "size:>1GB"
    );
}

/// ← inside the text moves the caret: only at the text's start does it reach the chips.
#[test]
fn left_inside_the_text_moves_the_caret() {
    let (mut headless, harness, chips) = field_with_chips(&["ext:mp4"]);
    headless.type_keys("ab");
    headless.key(Key::LeftArrow);
    assert_eq!(
        chosen(&harness, &chips),
        None,
        "the caret moved, no chip chosen"
    );
    headless.key(Key::LeftArrow);
    headless.key(Key::LeftArrow);
    assert_eq!(
        chosen(&harness, &chips).as_deref(),
        Some("ext:mp4"),
        "from the start, the chip"
    );
}

/// Delete or Backspace removes the chosen chip; the choice moves to the chip after it, or before it when it was the
/// last, and to the text when none is left.
#[test]
fn delete_removes_the_chosen_chip_and_the_choice_moves_on() {
    let (mut headless, harness, chips) = field_with_chips(&["ext:mp4", "size:>1GB", "type:video"]);
    headless.key(Key::LeftArrow);
    headless.key(Key::LeftArrow);
    headless.key(Key::Delete);
    assert_eq!(texts(&chips), ["ext:mp4", "type:video"]);
    assert_eq!(
        chosen(&harness, &chips).as_deref(),
        Some("type:video"),
        "the chip after it"
    );
    headless.key(Key::Backspace);
    assert_eq!(texts(&chips), ["ext:mp4"]);
    assert_eq!(
        chosen(&harness, &chips).as_deref(),
        Some("ext:mp4"),
        "the last one gone: the chip before it"
    );
    headless.key(Key::Backspace);
    assert!(chips.row_count() == 0, "none left");
    assert!(
        harness.get_field_focus(),
        "the text has the focus, and the keys"
    );
    headless.type_keys("a");
    assert_eq!(harness.get_field_text(), "a");
}

/// Esc or typing goes back to the text: Esc empties nothing, a letter is typed.
#[test]
fn esc_or_typing_goes_back_to_the_text() {
    let (mut headless, harness, chips) = field_with_chips(&["ext:mp4", "size:>1GB"]);
    headless.key(Key::LeftArrow);
    headless.key(Key::Escape);
    assert_eq!(chosen(&harness, &chips), None, "Esc went back to the text");
    assert_eq!(chips.row_count(), 2, "and emptied nothing");
    headless.key(Key::LeftArrow);
    headless.type_keys("a");
    assert_eq!(chosen(&harness, &chips), None);
    assert_eq!(harness.get_field_text(), "a", "the letter was typed");
    assert_eq!(chips.row_count(), 2);
}

/// The chosen chip wears a chip's focus ring: `focus` pixels appear just outside it.
#[test]
fn the_chosen_chip_wears_the_focus_ring() {
    let (mut headless, harness, _chips) = field_with_chips(&["ext:mp4"]);
    harness.set_lone_text("ext:mp4".into());
    headless.settle();
    let (x, y) = (harness.get_field_x(), harness.get_field_y());
    // Just right of the chip's end, in the gap before the text (the line clips the ring's left side at its start).
    let ring_x = x + STRIP_X + harness.get_lone_width() + RING_OUT;
    let ring_column = |headless: &Headless| span(headless, ring_x, ring_x + 1.0, y + BOX / 2.0);
    let before = ring_column(&headless);
    headless.key(Key::LeftArrow);
    assert_ne!(
        ring_column(&headless),
        before,
        "a ring beside the chosen chip"
    );
    headless.key(Key::RightArrow);
    assert_eq!(ring_column(&headless), before, "gone with the choice");
}

/// A chosen chip cut at the line's width says its whole text in its tooltip at once, as the same chip in a group does
/// (`Chip.focused`).
#[test]
fn a_chosen_cut_chip_says_its_whole_text() {
    let (mut headless, harness, _chips) = field_with_chips(&[LONG_CHIP]);
    headless.key(Key::LeftArrow);
    headless.settle();
    assert_eq!(bubble(&harness).as_deref(), Some(LONG_CHIP));
}

/// A click on the box that no control takes (its end padding, after the clear `x`) puts the focus back in the text
/// and drops the chosen chip: the field says its filters again.
#[test]
fn a_click_on_the_boxs_padding_drops_the_chosen_chip() {
    let (mut headless, harness, chips) = field_with_chips(&["ext:mp4", "size:>1GB"]);
    headless.key(Key::LeftArrow);
    assert_eq!(
        chosen(&harness, &chips).as_deref(),
        Some("size:>1GB"),
        "a chip is chosen"
    );
    headless.click(
        harness.get_field_x() + harness.get_field_width() - FIELD_PAD_END / 2.0,
        harness.get_field_y() + BOX / 2.0,
    );
    headless.settle();
    assert!(harness.get_field_focus(), "the text has the focus");
    assert_eq!(chosen(&harness, &chips), None, "no chip chosen");
    assert_eq!(
        description(&harness, PLACEHOLDER, AccessibleRole::TextInput),
        "2 filters"
    );
}

#[test]
fn a_complete_filter_is_a_key_and_a_value() {
    assert_eq!(
        complete_filter("holiday ext:mp4"),
        Some(("holiday".into(), "ext:mp4".into()))
    );
    assert_eq!(complete_filter("ext:"), None);
    assert_eq!(complete_filter("holiday"), None);
}

/// With no chip chosen, a screen reader hears how many filters the field holds; with none, nothing.
#[test]
fn the_field_says_how_many_filters_it_holds() {
    let Owner {
        headless: _headless,
        harness,
        ..
    } = open(&["ext:mp4", "size:>1GB"]);
    let said = || {
        ElementHandle::find_by_accessible_label(&harness, PLACEHOLDER)
            .find(|element| element.accessible_role() == Some(AccessibleRole::Search))
            .and_then(|field| field.accessible_description())
            .map(|description| description.to_string())
    };
    assert_eq!(said().as_deref(), Some("2 filters"));
    harness.set_chips(ModelRc::from(Rc::new(
        VecModel::<SearchFieldChip>::default(),
    )));
    assert_eq!(said().unwrap_or_default(), "", "no chip, no count");
}
