//! The SearchField off screen (`crates/dome-ui/ui/components/search-field/search-field.slint`), on its test window
//! `KitSearchHarness`: its widths; the text after the leading icon, or at the padding without it; a field with match
//! case only; typing applies after the rest from the last key and not before, Enter at once; an error turns the edge
//! `danger` and its reason shows under the field while it has the focus, after the delay on hover without it, and is
//! a polite live region; Esc clears, and Esc on the empty field goes on to the owner, the focus kept; a click on the
//! icon puts the focus back; Ctrl+F's entry focuses the text with the query selected; the clear `x` shows only with
//! text on an enabled field, clears, is no Tab stop, and its tooltip goes with it; the toggles apply, and regex puts
//! the text in the mono step; a disabled field takes no typing; Tab out of the text turns the keyboard flag on,
//! a click in it off; the edge turns `line-strong` under the pointer, over a toggle too, and not on a disabled field; a
//! screen reader hears a `search` named by its label or placeholder, described by its error, and the text input that
//! holds the focus says the placeholder and the error.
//!
//! `DISKDOME_KIT_SHOTS=<folder>` also saves the error's tooltip under the field, for a look.

use std::ops::Range;
use std::time::Duration;

dome_ui_harness::test_window!("kit-search-harness");

use crate::generated::{InputMode, KitSearchHarness, Theme};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{bubble, description, named, only};
use dome_ui_headless::pixels::rgba;
use dome_ui_headless::waits::{PAST_SEARCH_REST, PAST_TOOLTIP_DELAY};
use i_slint_backend_testing::{AccessibleLiveness, AccessibleRole};
use slint::ComponentHandle;
use slint::platform::Key;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// Over the field's text, away from the icon.
const TEXT_X: f32 = 60.0;
/// Over the `search` icon: `field-pad-x` (6) plus half the icon (16).
const ICON_X: f32 = 6.0 + 8.0;
/// Half a control-sm toggle (24), plus the field's end padding (`field-pad-end`, 2): the regex toggle's centre from
/// the field's right edge.
const REGEX_FROM_RIGHT: f32 = 2.0 + 12.0;
/// Inside the field, vertically.
const ROW_Y: f32 = 14.0;
/// `field-pad-x`, the leading icon (`Size.icon`, normal density) and the gap after it (`field-icon-gap`)
/// (`crates/dome-ui/ui/components/search-field/search-field.slint`).
const PAD_X: usize = 6;
const ICON: usize = 16;
const ICON_GAP: usize = 4;
/// `control`, the field's height (`docs/slint.md` › Sizes and density), and the rows the text is read in, inside it.
const BOX: f32 = 28.0;
const INK_INSET: f32 = 4.0;
/// Inside the box, in its start padding: the field's ground.
const GROUND_X: usize = 3;
/// Where the text is looked for: the field's start, short of its end.
const READ_W: usize = 160;
/// Less than and past `Motion.search-rest` (150 ms): the search waits for the rest, then applies.
const SHORT_OF_REST: Duration = Duration::from_millis(100);
/// The toggles' centres from the field's right edge, each a control-sm toggle (24) after the right inset
/// (`field-pad-end`, 2) and `space-4` between them: regular expression, match case, then the clear `x`, a small button
/// (24).
const CASE_FROM_RIGHT: f32 = 2.0 + 24.0 + 4.0 + 12.0;
const CLEAR_FROM_RIGHT: f32 = 2.0 + 24.0 + 4.0 + 24.0 + 4.0 + 12.0;
/// Half an icon around the clear `x`'s centre: its ink is looked for there.
const HALF_ICON: f32 = 8.0;
/// `search-w-min`, `search-w`, `search-w-max`: the field's widths (§ 2.1).
const SEARCH_W_MIN: f32 = 200.0;
const SEARCH_W: f32 = 320.0;
const SEARCH_W_MAX: f32 = 400.0;
/// How much wider «iiii» reads in the mono step than in `body`, at least: Cascadia Mono's «i» is as wide as any
/// letter, Segoe UI's is narrow. More than the caret, which one reading may show and the other not.
#[cfg(windows)]
const MONO_WIDER: usize = 8;

/// The first and last inked column of the field at `top`, within `columns`.
fn ink(headless: &Headless, top: f32, columns: Range<usize>) -> Option<(usize, usize)> {
    headless.ink_columns_in_box(
        columns,
        (top + INK_INSET) as usize..(top + BOX - INK_INSET) as usize,
        GROUND_X,
    )
}

/// The disabled field's tooltip (`kit-search-harness.slint`).
const OFF_REASON: &str = "Locked while scanning";

/// The prefix of this test's shots (`Headless::save_shot`).
const SHOTS: &str = "search";

/// The harness shown off screen, its first frames drawn, on this test's thread.
fn open() -> (Headless, KitSearchHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitSearchHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

/// Focuses the text at `y`, types «ab» and lets it rest (one search), then types «c» and presses Enter (a second): the
/// state the tests after Enter start from.
fn search_abc(headless: &mut Headless, y: f32) {
    headless.click(TEXT_X, y);
    headless.type_text("ab");
    headless.settle();
    headless.advance(PAST_SEARCH_REST);
    headless.settle();
    headless.type_text("c");
    headless.press_key(Key::Return);
    headless.advance(PAST_SEARCH_REST);
    headless.settle();
}

#[test]
fn the_text_starts_at_the_padding_or_follows_the_icon() {
    let (headless, harness) = open();

    // Without an icon the text starts at the padding (plus its first glyph's side bearing); with the default
    // `search` icon, the icon sits there and the same text moves by the icon and its gap.
    let (bare_start, _) =
        ink(&headless, harness.get_bare_y(), 0..READ_W).expect("the text is drawn");
    assert!(
        (PAD_X..PAD_X + 3).contains(&bare_start),
        "no icon: the text starts at the padding, not at {bare_start}"
    );
    let iconed_top = harness.get_iconed_y();
    let (icon_start, icon_end) =
        ink(&headless, iconed_top, 0..PAD_X + ICON).expect("the icon is drawn");
    assert!(
        icon_start >= PAD_X && icon_end < PAD_X + ICON,
        "the icon in its slot"
    );
    let (text_start, _) =
        ink(&headless, iconed_top, PAD_X + ICON..READ_W).expect("the text is drawn");
    assert_eq!(
        text_start,
        bare_start + ICON + ICON_GAP,
        "the text follows the icon"
    );
}

#[test]
fn the_field_takes_the_search_widths() {
    let (_headless, harness) = open();

    // Widths: `search-w` where the layout sets none, up to `search-w-max` stretched, down to `search-w-min` squeezed.
    assert_eq!(harness.get_field_width(), SEARCH_W, "`search-w` by default");
    assert_eq!(
        harness.get_wide_width(),
        SEARCH_W_MAX,
        "it grows to `search-w-max`"
    );
    assert_eq!(
        harness.get_narrow_width(),
        SEARCH_W_MIN,
        "never under `search-w-min`"
    );
}

#[test]
fn with_match_case_only_the_one_toggle_is_match_case() {
    let (mut headless, harness) = open();

    // With the match-case toggle only, the toggle at the field's end is match case.
    headless.click(
        harness.get_case_width() - REGEX_FROM_RIGHT,
        harness.get_case_y() + ROW_Y,
    );
    assert!(
        harness.get_case_match() && !harness.get_case_regex(),
        "the one toggle is match case"
    );
}

#[test]
fn typing_applies_after_the_rest_from_the_last_key() {
    let (mut headless, harness) = open();
    let y = harness.get_field_y() + ROW_Y;

    // Typing applies once it rests.
    headless.click(TEXT_X, y);
    assert!(
        harness.get_field_focus(),
        "a click puts the focus in the text"
    );
    headless.type_text("a");
    headless.settle();
    headless.advance(SHORT_OF_REST);
    headless.settle();
    headless.type_text("b");
    headless.settle();
    assert_eq!(harness.get_requests(), 0, "nothing applies while typing");
    headless.advance(SHORT_OF_REST);
    headless.settle();
    assert_eq!(
        harness.get_requests(),
        0,
        "not before the rest: it counts from the last key, not the first"
    );
    headless.advance(SHORT_OF_REST);
    headless.settle();
    assert_eq!(harness.get_requests(), 1, "the rest applies the search");
    assert_eq!(harness.get_last_request(), "ab");
}

#[test]
fn enter_applies_the_search_at_once() {
    let (mut headless, harness) = open();
    let y = harness.get_field_y() + ROW_Y;
    // «ab» typed and rested, one search, as in the test above.
    headless.click(TEXT_X, y);
    headless.type_text("ab");
    headless.settle();
    headless.advance(PAST_SEARCH_REST);
    headless.settle();

    // Enter applies at once, and the rest it cut short adds nothing.
    headless.type_text("c");
    headless.press_key(Key::Return);
    assert_eq!(harness.get_requests(), 2, "Enter applies at once");
    assert_eq!(harness.get_last_request(), "abc");
    headless.advance(PAST_SEARCH_REST);
    headless.settle();
    assert_eq!(harness.get_requests(), 2, "no second search after Enter");
}

#[test]
fn an_errors_reason_shows_at_once_while_the_field_has_the_focus() {
    let (mut headless, harness) = open();
    let danger = rgba(harness.global::<Theme>().get_danger());
    let y = harness.get_field_y() + ROW_Y;
    // The focus in a text that has searched.
    search_abc(&mut headless, y);

    // An error's reason shows at once while the field has the focus.
    harness.set_error_text("Not a valid regular expression".into());
    headless.settle();
    assert!(
        harness.get_error_shown(),
        "the reason shows under the field"
    );
    headless.request_redraw();
    headless.frame();
    assert_eq!(
        headless.pixel(0, y as usize),
        danger,
        "an error's edge is `danger`"
    );
    headless.save_shot(SHOTS, "error");
    harness.set_error_text("".into());
    headless.settle();
    assert!(!harness.get_error_shown(), "no error, no tooltip");
}

/// The second Esc is the owner's (a dialog closes, the toolbar sends the focus to the table): the field never drops the
/// focus to nothing, which would leave a dialog deaf to its keys.
#[test]
fn esc_clears_the_text_and_a_second_esc_goes_on_to_the_owner() {
    let (mut headless, harness) = open();
    let y = harness.get_field_y() + ROW_Y;
    // A text to clear, after two searches.
    search_abc(&mut headless, y);

    // Esc clears and applies, and stays in the field.
    headless.press_key(Key::Escape);
    assert_eq!(harness.get_field_text(), "");
    assert_eq!(harness.get_requests(), 3);
    assert_eq!(harness.get_last_request(), "");
    assert!(harness.get_field_focus(), "the first Esc keeps the focus");
    assert_eq!(
        harness.get_owner_escapes(),
        0,
        "the first Esc is the field's"
    );
    headless.press_key(Key::Escape);
    assert_eq!(
        harness.get_owner_escapes(),
        1,
        "Esc on the empty field reaches the owner"
    );
    assert!(
        harness.get_field_focus(),
        "the field does not drop the focus on its own"
    );
}

/// Ctrl+F on a search that holds a query: typing replaces it, as in Windows and the browsers.
#[test]
fn focus_and_select_all_lets_typing_replace_the_query() {
    let (mut headless, harness) = open();
    search_abc(&mut headless, harness.get_field_y() + ROW_Y);
    // The focus elsewhere, as when the table has it.
    headless.click(TEXT_X, harness.get_plain_y() + ROW_Y);
    headless.settle();
    harness.invoke_find();
    headless.settle();
    assert!(harness.get_field_focus(), "the focus is in the search");
    headless.type_text("z");
    headless.settle();
    assert_eq!(harness.get_field_text(), "z", "typing replaced the query");
}

/// Tab from the text goes to the first toggle, past the `x` (§ 2: «Search (Aa and .* inside with Tab)»): Space there
/// turns match case on and leaves the text.
#[test]
fn the_clear_x_is_no_tab_stop() {
    let (mut headless, harness) = open();
    let y = harness.get_field_y() + ROW_Y;
    headless.click(TEXT_X, y);
    headless.type_text("iiii");
    headless.settle();
    headless.press_key(Key::Tab);
    headless.press_key(Key::Space);
    headless.settle();
    assert!(harness.get_field_match_case(), "Tab went to match case");
    assert_eq!(harness.get_field_text(), "iiii", "the `x` was not focused");
}

/// The `x` goes as the field empties under the pointer resting on it: its tooltip goes with it.
#[test]
fn the_clear_xs_tooltip_goes_with_it() {
    let (mut headless, harness) = open();
    let y = harness.get_field_y() + ROW_Y;
    headless.click(TEXT_X, y);
    headless.type_text("iiii");
    headless.settle();
    headless.hover(harness.get_field_width() - CLEAR_FROM_RIGHT, y);
    headless.wait(PAST_TOOLTIP_DELAY);
    assert!(bubble(&harness).is_some(), "the `x`'s tooltip shows");
    headless.press_text_with(Key::Control, "a");
    headless.press_key(Key::Backspace);
    headless.settle();
    assert_eq!(harness.get_field_text(), "", "the field is empty");
    assert_eq!(bubble(&harness), None, "the tooltip went with the `x`");
}

/// The hint that the box takes text, as the text field's: the edge only.
#[test]
fn hover_turns_the_edge_line_strong() {
    let (mut headless, harness) = open();
    let line = rgba(harness.global::<Theme>().get_line());
    let line_strong = rgba(harness.global::<Theme>().get_line_strong());
    let y = harness.get_iconed_y() + ROW_Y;
    let rest = headless.pixel(0, y as usize);
    headless.hover(TEXT_X, y);
    headless.settle();
    headless.request_redraw();
    headless.frame();
    assert_eq!(rest, line, "at rest the edge is `line`");
    assert_eq!(
        headless.pixel(0, y as usize),
        line_strong,
        "under the pointer the edge is `line-strong`"
    );
}

/// The pointer on a toggle is still over the box: the edge stays `line-strong`, so it does not flicker as the pointer
/// crosses the field.
#[test]
fn the_edge_stays_line_strong_over_a_toggle() {
    let (mut headless, harness) = open();
    let line_strong = rgba(harness.global::<Theme>().get_line_strong());
    let y = harness.get_case_y() + ROW_Y;
    headless.hover(harness.get_case_width() - REGEX_FROM_RIGHT, y);
    headless.settle();
    headless.request_redraw();
    headless.frame();
    assert_eq!(
        headless.pixel(0, y as usize),
        line_strong,
        "over the toggle the edge is `line-strong`"
    );
}

/// The text input, which holds the focus, says the placeholder too: Narrator reads the focused node.
#[test]
fn the_text_says_its_placeholder() {
    let (_headless, harness) = open();
    assert_eq!(
        only(&harness, "Files", AccessibleRole::TextInput)
            .accessible_placeholder_text()
            .as_deref(),
        Some("Search names")
    );
}

/// The text input carries the field's description: an error is heard where the focus is.
#[test]
fn the_text_is_described_by_the_error() {
    let (mut headless, harness) = open();
    const REASON: &str = "Not a valid regular expression";
    harness.set_error_text(REASON.into());
    headless.settle();
    assert_eq!(
        description(&harness, "Files", AccessibleRole::TextInput),
        REASON
    );
}

/// Named by its label, a field without one by its placeholder.
#[test]
fn a_screen_reader_hears_a_search_named_by_its_label_or_placeholder() {
    let (_headless, harness) = open();
    only(&harness, "Files", AccessibleRole::Search);
    assert!(
        !named(&harness, "Search names", AccessibleRole::Search).is_empty(),
        "with no label the placeholder names it"
    );
}

/// The error is the description, and a polite live region says it as it appears.
#[test]
fn an_error_is_the_description_and_is_announced() {
    let (mut headless, harness) = open();
    const REASON: &str = "Not a valid regular expression";
    assert_eq!(description(&harness, "Files", AccessibleRole::Search), "");
    harness.set_error_text(REASON.into());
    headless.settle();
    assert_eq!(
        description(&harness, "Files", AccessibleRole::Search),
        REASON
    );
    assert!(
        named(&harness, REASON, AccessibleRole::Text)
            .iter()
            .any(|element| element.accessible_live_region() == Some(AccessibleLiveness::Polite)),
        "the reason is a polite live region"
    );
}

#[test]
fn without_the_focus_the_errors_reason_waits_for_the_pointer_to_rest() {
    let (mut headless, harness) = open();
    let y = harness.get_field_y() + ROW_Y;

    // Without the focus, the error's reason waits for the pointer to rest on the text (once `tooltip-skip` has passed
    // since the last tooltip, which would let it show at once).
    headless.wait(PAST_TOOLTIP_DELAY);
    harness.set_error_text("Not a valid regular expression".into());
    headless.hover(TEXT_X, y);
    headless.settle();
    assert!(!harness.get_error_shown(), "not at once on hover");
    headless.advance(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert!(
        harness.get_error_shown(),
        "after the delay on hover over the text"
    );
    harness.set_error_text("".into());
    headless.settle();
}

#[test]
fn a_click_on_the_icon_focuses_the_text() {
    let (mut headless, harness) = open();
    let y = harness.get_field_y() + ROW_Y;

    // A click on the icon puts the focus back in the text.
    headless.click(ICON_X, y);
    assert!(harness.get_field_focus(), "the icon focuses the text");
}

#[test]
fn the_clear_x_shows_only_with_text_on_an_enabled_field() {
    let (mut headless, harness) = open();
    let y = harness.get_field_y() + ROW_Y;
    // The focus in the empty text.
    headless.click(ICON_X, y);

    // The clear `x` shows only with text.
    let width = harness.get_field_width();
    let clear_x = width - CLEAR_FROM_RIGHT;
    let clear_ink = |headless: &Headless, top: f32| {
        ink(
            headless,
            top,
            (clear_x - HALF_ICON) as usize..(clear_x + HALF_ICON) as usize,
        )
    };
    assert!(
        clear_ink(&headless, harness.get_field_y()).is_none(),
        "no clear `x` when empty"
    );
    headless.type_text("iiii");
    headless.settle();
    assert!(
        clear_ink(&headless, harness.get_field_y()).is_some(),
        "the clear `x` with text"
    );
    assert!(
        clear_ink(&headless, harness.get_off_y()).is_none(),
        "no clear `x` on a disabled field"
    );
}

#[test]
fn the_toggles_flip_and_search_and_regex_sets_the_mono_step() {
    let (mut headless, harness) = open();
    let y = harness.get_field_y() + ROW_Y;
    let width = harness.get_field_width();
    // A text typed with the focus kept, after three searches, the last one Esc's.
    search_abc(&mut headless, y);
    headless.press_key(Key::Escape);
    headless.settle();
    headless.type_text("iiii");
    headless.settle();
    let body_ink = ink(&headless, harness.get_field_y(), PAD_X + ICON..READ_W);

    // The match-case toggle flips and applies, then the regex toggle; with regex on the text is in the mono step.
    headless.click(width - CASE_FROM_RIGHT, y);
    assert!(harness.get_field_match_case());
    assert_eq!(harness.get_requests(), 4, "a toggle applies the search");
    headless.click(width - REGEX_FROM_RIGHT, y);
    assert!(harness.get_field_regex());
    assert_eq!(harness.get_requests(), 5, "a toggle applies the search");
    headless.settle();
    // Windows only: the mono step's Cascadia Mono, as Segoe UI, is missing on the macOS CI, where both fall back to
    // the same font.
    #[cfg(windows)]
    {
        let wide = |extent: Option<(usize, usize)>| extent.map_or(0, |(first, last)| last - first);
        assert!(
            wide(ink(&headless, harness.get_field_y(), PAD_X + ICON..READ_W))
                > wide(body_ink) + MONO_WIDER,
            "a regular expression is in the mono step"
        );
    }
    #[cfg(not(windows))]
    let _ = body_ink;
}

#[test]
fn the_clear_x_empties_the_field_and_searches_keeping_the_focus() {
    let (mut headless, harness) = open();
    let y = harness.get_field_y() + ROW_Y;
    let width = harness.get_field_width();
    let clear_x = width - CLEAR_FROM_RIGHT;
    // A text with both toggles on, after five searches: what the tests above leave.
    search_abc(&mut headless, y);
    headless.press_key(Key::Escape);
    headless.settle();
    headless.type_text("iiii");
    headless.settle();
    headless.click(width - CASE_FROM_RIGHT, y);
    headless.click(width - REGEX_FROM_RIGHT, y);
    headless.settle();

    // The clear `x` empties the field and searches, the focus kept.
    headless.click(clear_x, y);
    assert_eq!(harness.get_field_text(), "");
    assert_eq!(harness.get_requests(), 6, "clearing searches");
    assert_eq!(harness.get_last_request(), "");
    assert!(harness.get_field_focus(), "the focus stays in the field");
}

#[test]
fn a_disabled_field_takes_no_typing() {
    let (mut headless, harness) = open();

    // A disabled field takes no typing.
    headless.click(TEXT_X, harness.get_off_y() + ROW_Y);
    headless.type_text("z");
    headless.settle();
    assert_eq!(harness.get_off_text(), "kept");
}

#[test]
fn tab_out_of_the_text_turns_the_keyboard_flag_on() {
    let (mut headless, harness) = open();

    // The pointer brought the focus: no ring. Tab then goes to the next field's text, which sets no flag of its own,
    // so the field Tab leaves turns it on (`docs/slint.md` › Borders and focus), as the TextField does.
    headless.click(TEXT_X, harness.get_plain_y() + ROW_Y);
    headless.settle();
    assert!(
        harness.get_plain_focus(),
        "a click puts the focus in the text"
    );
    harness.global::<InputMode>().set_keyboard(false);
    headless.press_key(Key::Tab);
    headless.settle();
    assert!(!harness.get_plain_focus(), "Tab moves to the next field");
    assert!(
        harness.global::<InputMode>().get_keyboard(),
        "Tab out of a field is keyboard navigation"
    );
}

/// The keyboard flag on (a Tab elsewhere first), a click in the text turns it off, so the field shows no ring: the text
/// takes the press itself, and only the entry can tell (`TextEntry`).
#[test]
fn a_click_in_the_text_turns_the_keyboard_flag_off() {
    let (mut headless, harness) = open();
    harness.global::<InputMode>().set_keyboard(true);
    headless.click(TEXT_X, harness.get_plain_y() + ROW_Y);
    headless.settle();
    assert!(harness.get_plain_focus(), "the click focuses the text");
    assert!(
        !harness.global::<InputMode>().get_keyboard(),
        "a click is no keyboard navigation: no ring"
    );
}

/// A disabled field says why on hover (§ 6.13): its tooltip watches the pointer itself, the box taking none.
#[test]
fn a_disabled_field_says_why_in_its_tooltip() {
    let (mut headless, harness) = open();
    headless.hover(TEXT_X, harness.get_off_y() + ROW_Y);
    headless.wait(PAST_TOOLTIP_DELAY);
    assert_eq!(bubble(&harness).as_deref(), Some(OFF_REASON));
}

/// A disabled field's edge does not answer the pointer (`FieldFrame`'s `enabled`): hovered, it stays as it was at
/// rest, `line` faded with the field.
#[test]
fn a_disabled_fields_edge_ignores_the_pointer() {
    let (mut headless, harness) = open();
    let y = harness.get_off_y() + ROW_Y;
    let rest = headless.pixel(0, y as usize);
    headless.hover(TEXT_X, y);
    headless.settle();
    headless.request_redraw();
    headless.frame();
    assert_eq!(
        headless.pixel(0, y as usize),
        rest,
        "under the pointer the edge stays as at rest"
    );
}
