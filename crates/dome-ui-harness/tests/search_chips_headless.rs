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
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use dome_ui_harness::design_system;
use dome_ui_harness::generated::{KitSearchChipsHarness, SearchFieldChip, Theme, ThemeMode};
use dome_ui_headless::Headless;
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
/// A chip's `x` is centred `chip-remove` / 2 (8) plus the chip's own inset ((24 − 16) / 2) from its right end
/// (`crates/dome-ui/ui/components/chip/chip.slint`); the clear `x`, a small button (24), sits `segment-inset` (2) from
/// the field's end.
const CHIP_X_FROM_END: f32 = 4.0 + 8.0;
const CLEAR_FROM_END: f32 = 2.0 + 12.0;
/// Into a chip's label, and into the empty text after the chips.
const INTO_CHIP: f32 = 10.0;
const INTO_TEXT: f32 = 220.0;
/// The columns looked at just before the clear `x`, and how many chips make the line overflow.
const END_SPAN: f32 = 60.0;
const MANY: usize = 10;
/// Past the colours' change after a theme switch (`Motion.fast`), with room for a busy machine.
const FADE: Duration = Duration::from_millis(300);
/// Past the typing's rest (`search-rest`, 150 ms) before a search applies.
const PAST_REST: Duration = Duration::from_millis(200);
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

fn save_shot(headless: &Headless, name: &str) {
    let Some(folder) = std::env::var_os("DISKDOME_KIT_SHOTS") else {
        return;
    };
    let path = PathBuf::from(folder).join(format!("search-chips-{name}.bmp"));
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

/// The pixels of a run of columns across the middle of the field.
fn span(headless: &Headless, from: f32, to: f32, middle: f32) -> Vec<[u8; 4]> {
    (from as usize..to as usize)
        .map(|x| headless.pixel(x, middle as usize))
        .collect()
}

/// One test: the headless platform is installed once per thread.
#[test]
fn search_chips_keys_pointer_and_overflow() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitSearchChipsHarness::new().expect("the harness compiles");
    design_system::install(&harness);

    let chips = Rc::new(VecModel::<SearchFieldChip>::default());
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
    settle(&mut headless);

    let (x, y, width) = (
        harness.get_field_x(),
        harness.get_field_y(),
        harness.get_field_width(),
    );
    let middle = y + BOX / 2.0;
    let strip = x + STRIP_X;
    // The leading icon's slot, which the scrolled line never covers.
    let icon_slot = |headless: &Headless| span(headless, x + ICON_FROM, strip - ICON_GAP, middle);
    let icon_at_rest = icon_slot(&headless);
    // The placeholder's first letters where the text starts while the field is empty, and the text's room after a
    // chip as wide as the lone one.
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
    assert!(
        span(&headless, strip, strip + PLACEHOLDER_SPAN, middle)
            .iter()
            .any(|pixel| *pixel != ground),
        "the placeholder shows in an empty field"
    );

    // Space after a complete filter makes a chip and types nothing; the search follows after the rest, as after typing.
    headless.click(x + INTO_TEXT, middle);
    assert!(harness.get_field_focus());
    type_keys(&mut headless, "ext:mp4");
    let searches = harness.get_requests();
    key(&mut headless, Key::Space);
    assert_eq!(texts(&chips), ["ext:mp4"], "a chip");
    assert_eq!(harness.get_field_text(), "", "the filter left the text");
    assert!(
        after_chip(&headless).iter().all(|pixel| *pixel == ground),
        "no placeholder once a chip leads the empty text"
    );
    assert_eq!(harness.get_requests(), searches, "not at once");
    headless.wait(PAST_REST);
    assert_eq!(harness.get_requests(), searches + 1, "after the rest");
    save_shot(&headless, "one");

    // After another word Space types; before the text's end it types without asking.
    type_keys(&mut headless, "holiday");
    key(&mut headless, Key::Space);
    assert_eq!(harness.get_field_text(), "holiday ");
    assert_eq!(asked.borrow().len(), 2, "Space after the text asked");
    headless.caret_to_start();
    settle(&mut headless);
    key(&mut headless, Key::Space);
    assert_eq!(
        harness.get_field_text(),
        " holiday ",
        "a space at the start"
    );
    assert_eq!(asked.borrow().len(), 2, "not at the end: not asked");

    // Esc empties the text and the chips, and searches; the focus stays.
    let searches = harness.get_requests();
    key(&mut headless, Key::Escape);
    assert_eq!(harness.get_field_text(), "");
    assert!(chips.row_count() == 0, "Esc dropped the chips");
    assert_eq!(harness.get_requests(), searches + 1);
    assert!(harness.get_field_focus());

    // Enter makes the chip and searches what is left.
    type_keys(&mut headless, "size:>1GB");
    key(&mut headless, Key::Return);
    assert_eq!(texts(&chips), ["size:>1GB"], "Enter made the chip");
    assert_eq!(harness.get_requests(), searches + 2, "and searched");
    assert_eq!(harness.get_last_request(), "");

    // Backspace takes back a letter first, then the last chip once the text is empty.
    type_keys(&mut headless, "a");
    key(&mut headless, Key::Backspace);
    assert_eq!(
        texts(&chips),
        ["size:>1GB"],
        "the letter went, not the chip"
    );
    key(&mut headless, Key::Backspace);
    assert!(chips.row_count() == 0, "then the chip");

    // A click on a chip says so and leaves the focus in the text; a click on its `x` removes it.
    type_keys(&mut headless, "ext:mp4 ");
    assert_eq!(texts(&chips), ["ext:mp4"]);
    headless.click(strip + INTO_CHIP, middle);
    settle(&mut headless);
    assert_eq!(*clicked.borrow(), [0], "the chip says it was clicked");
    assert!(harness.get_field_focus(), "the focus is in the text");
    let chip_end = strip + harness.get_lone_width();
    headless.click(chip_end - CHIP_X_FROM_END, middle);
    settle(&mut headless);
    assert!(chips.row_count() == 0, "its `x` removed it");
    assert!(harness.get_field_focus(), "the focus stayed in the text");

    // The clear `x` shows with chips alone, and empties the field.
    type_keys(&mut headless, "type:video ");
    assert_eq!(harness.get_field_text(), "");
    headless.click(x + width - CLEAR_FROM_END, middle);
    settle(&mut headless);
    assert!(chips.row_count() == 0, "the clear `x` dropped the chips");

    // Many chips: the field keeps its height; the line scrolls so the typed text shows before the clear `x`.
    chips.set_vec(
        (0..MANY)
            .map(|at| chip(&format!("ext:type{at}")))
            .collect::<Vec<_>>(),
    );
    settle(&mut headless);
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
    let end_from = x + width - CLEAR_FROM_END - END_SPAN;
    let end_to = x + width - CLEAR_FROM_END - BOX / 2.0;
    let before = span(&headless, end_from, end_to, middle);
    type_keys(&mut headless, "WWW");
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
    save_shot(&headless, "many");
    harness.global::<Theme>().set_mode(ThemeMode::Light);
    headless.wait(FADE);
    save_shot(&headless, "many-light");
    harness.global::<Theme>().set_mode(ThemeMode::Dark);
    headless.wait(FADE);

    // Backspace takes the letters, then the last chip: the line's end stays in view, a chip before the clear `x`.
    for _ in 0.."WWW".len() + 1 {
        key(&mut headless, Key::Backspace);
    }
    assert_eq!(chips.row_count(), MANY - 1);
    assert!(
        span(&headless, end_from, end_to, middle)
            .iter()
            .any(|pixel| *pixel != ground),
        "the line's end is still in view"
    );

    // Fewer chips bring the line back to its start: the first chip shows where the chips start.
    chips.set_vec(vec![chip("ext:mp4")]);
    settle(&mut headless);
    assert!(
        span(&headless, strip + 2.0, strip + INTO_CHIP, middle)
            .iter()
            .any(|pixel| *pixel != ground),
        "the first chip is back in view"
    );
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

/// The harness shown, its field holding these chips, the focus in the empty text; the test removes chips when the
/// field asks.
fn field_with_chips(
    texts: &[&str],
) -> (
    Headless,
    KitSearchChipsHarness,
    Rc<VecModel<SearchFieldChip>>,
) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitSearchChipsHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    let chips = Rc::new(VecModel::from(
        texts.iter().map(|text| chip(text)).collect::<Vec<_>>(),
    ));
    harness.set_chips(ModelRc::from(chips.clone()));
    remove_when_asked(&harness, &chips);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);
    // A click on the leading icon puts the focus in the text, wherever the chips end.
    let (x, y) = (harness.get_field_x(), harness.get_field_y());
    headless.click(x + ICON_FROM + ICON_GAP, y + BOX / 2.0);
    settle(&mut headless);
    assert!(harness.get_field_focus(), "the focus is in the text");
    (headless, harness, chips)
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

/// ← at the text's start chooses the last chip, ← → walk the chips (← stops at the first), → past the last one goes
/// back to the text.
#[test]
fn the_arrows_walk_the_chips_from_the_texts_start() {
    let (mut headless, harness, chips) = field_with_chips(&["ext:mp4", "size:>1GB", "type:video"]);
    assert_eq!(chosen(&harness, &chips), None);
    key(&mut headless, Key::LeftArrow);
    assert_eq!(
        chosen(&harness, &chips).as_deref(),
        Some("type:video"),
        "← chose the last chip"
    );
    key(&mut headless, Key::LeftArrow);
    assert_eq!(chosen(&harness, &chips).as_deref(), Some("size:>1GB"));
    key(&mut headless, Key::LeftArrow);
    key(&mut headless, Key::LeftArrow);
    assert_eq!(
        chosen(&harness, &chips).as_deref(),
        Some("ext:mp4"),
        "← stops at the first chip"
    );
    key(&mut headless, Key::RightArrow);
    key(&mut headless, Key::RightArrow);
    assert_eq!(chosen(&harness, &chips).as_deref(), Some("type:video"));
    key(&mut headless, Key::RightArrow);
    assert_eq!(
        chosen(&harness, &chips),
        None,
        "→ past the last chip is the text again"
    );
    assert!(harness.get_field_focus(), "the focus never left the text");
}

/// ← inside the text moves the caret: only at the text's start does it reach the chips.
#[test]
fn left_inside_the_text_moves_the_caret() {
    let (mut headless, harness, chips) = field_with_chips(&["ext:mp4"]);
    type_keys(&mut headless, "ab");
    key(&mut headless, Key::LeftArrow);
    assert_eq!(
        chosen(&harness, &chips),
        None,
        "the caret moved, no chip chosen"
    );
    key(&mut headless, Key::LeftArrow);
    key(&mut headless, Key::LeftArrow);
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
    key(&mut headless, Key::LeftArrow);
    key(&mut headless, Key::LeftArrow);
    key(&mut headless, Key::Delete);
    assert_eq!(texts(&chips), ["ext:mp4", "type:video"]);
    assert_eq!(
        chosen(&harness, &chips).as_deref(),
        Some("type:video"),
        "the chip after it"
    );
    key(&mut headless, Key::Backspace);
    assert_eq!(texts(&chips), ["ext:mp4"]);
    assert_eq!(
        chosen(&harness, &chips).as_deref(),
        Some("ext:mp4"),
        "the last one gone: the chip before it"
    );
    key(&mut headless, Key::Backspace);
    assert!(chips.row_count() == 0, "none left");
    assert!(
        harness.get_field_focus(),
        "the text has the focus, and the keys"
    );
    type_keys(&mut headless, "a");
    assert_eq!(harness.get_field_text(), "a");
}

/// Esc or typing goes back to the text: Esc empties nothing, a letter is typed.
#[test]
fn esc_or_typing_goes_back_to_the_text() {
    let (mut headless, harness, chips) = field_with_chips(&["ext:mp4", "size:>1GB"]);
    key(&mut headless, Key::LeftArrow);
    key(&mut headless, Key::Escape);
    assert_eq!(chosen(&harness, &chips), None, "Esc went back to the text");
    assert_eq!(chips.row_count(), 2, "and emptied nothing");
    key(&mut headless, Key::LeftArrow);
    type_keys(&mut headless, "a");
    assert_eq!(chosen(&harness, &chips), None);
    assert_eq!(harness.get_field_text(), "a", "the letter was typed");
    assert_eq!(chips.row_count(), 2);
}

/// The chosen chip wears a chip's focus ring: `focus` pixels appear just outside it.
#[test]
fn the_chosen_chip_wears_the_focus_ring() {
    let (mut headless, harness, _chips) = field_with_chips(&["ext:mp4"]);
    harness.set_lone_text("ext:mp4".into());
    settle(&mut headless);
    let (x, y) = (harness.get_field_x(), harness.get_field_y());
    // Just right of the chip's end, in the gap before the text (the line clips the ring's left side at its start).
    let ring_x = x + STRIP_X + harness.get_lone_width() + RING_OUT;
    let ring_column = |headless: &Headless| span(headless, ring_x, ring_x + 1.0, y + BOX / 2.0);
    let before = ring_column(&headless);
    key(&mut headless, Key::LeftArrow);
    assert_ne!(
        ring_column(&headless),
        before,
        "a ring beside the chosen chip"
    );
    key(&mut headless, Key::RightArrow);
    assert_eq!(ring_column(&headless), before, "gone with the choice");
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
