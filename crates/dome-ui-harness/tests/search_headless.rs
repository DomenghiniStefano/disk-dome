//! The SearchField off screen (`crates/dome-ui/ui/components/search-field/search-field.slint`), on its test window
//! `KitSearchHarness`: its widths; the text after the leading icon, or at the padding without it; a field with match
//! case only; typing applies after the rest from the last key and not before, Enter at once; an error turns the edge
//! `danger` and its reason shows under the field while it has the focus, after the delay on hover without it; Esc
//! clears, a second Esc leaves; a click on the icon puts the focus back; the clear `x` shows only with text on an
//! enabled field and clears; the toggles apply, and regex puts the text in the mono step; a disabled field takes no
//! typing; Tab out of the text turns the keyboard flag on.
//!
//! `DISKDOME_KIT_SHOTS=<folder>` also saves the error's tooltip under the field, for a look.

use std::ops::Range;
use std::time::Duration;

use dome_ui_harness::design_system;
use dome_ui_harness::generated::{InputMode, KitSearchHarness};
use dome_ui_headless::Headless;
use dome_ui_headless::waits::PAST_TOOLTIP_DELAY;
use slint::ComponentHandle;
use slint::platform::Key;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// Past `Motion.search-rest` (150 ms), with a margin for a busy CI machine.
const AFTER_REST: Duration = Duration::from_millis(400);
/// Over the field's text, away from the icon.
const TEXT_X: f32 = 60.0;
/// Over the `search` icon: `field-pad-x` (6) plus half the icon (16).
const ICON_X: f32 = 6.0 + 8.0;
/// Half a control-sm toggle (24), plus the field's right inset (`segment-inset`, 2): the regex toggle's centre from
/// the field's right edge.
const REGEX_FROM_RIGHT: f32 = 2.0 + 12.0;
/// Inside the field, vertically.
const ROW_Y: f32 = 14.0;
/// `field-pad-x`, the leading icon (`Size.icon`, normal density) and the gap after it (`space-4`)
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
/// (`segment-inset`, 2) and `space-4` between them: regular expression, match case, then the clear `x`, a small button
/// (24).
const CASE_FROM_RIGHT: f32 = 2.0 + 24.0 + 4.0 + 12.0;
const CLEAR_FROM_RIGHT: f32 = 2.0 + 24.0 + 4.0 + 24.0 + 4.0 + 12.0;
/// Half an icon around the clear `x`'s centre: its ink is looked for there.
const HALF_ICON: f32 = 8.0;
/// `search-w-min`, `search-w`, `search-w-max`: the field's widths (§ 2.1).
const SEARCH_W_MIN: f32 = 200.0;
const SEARCH_W: f32 = 320.0;
const SEARCH_W_MAX: f32 = 400.0;
/// `danger` in the dark theme, as the edge pixel reads it (opaque).
const DANGER: [u8; 4] = [0xf6, 0x6d, 0x67, 0xff];
/// How much wider «iiii» reads in the mono step than in `body`, at least: Cascadia Mono's «i» is as wide as any
/// letter, Segoe UI's is narrow. More than the caret, which one reading may show and the other not.
#[cfg(windows)]
const MONO_WIDER: usize = 8;

/// The first and last inked column of the field at `top`, within `columns`.
fn ink(headless: &Headless, top: f32, columns: Range<usize>) -> Option<(usize, usize)> {
    let ground = headless.pixel(GROUND_X, (top + BOX / 2.0) as usize);
    headless.ink_columns(
        columns,
        (top + INK_INSET) as usize..(top + BOX - INK_INSET) as usize,
        ground,
    )
}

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
    headless.advance(AFTER_REST);
    headless.settle();
    headless.type_text("c");
    headless.press_key(Key::Return);
    headless.advance(AFTER_REST);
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
    headless.advance(AFTER_REST);
    headless.settle();

    // Enter applies at once, and the rest it cut short adds nothing.
    headless.type_text("c");
    headless.press_key(Key::Return);
    assert_eq!(harness.get_requests(), 2, "Enter applies at once");
    assert_eq!(harness.get_last_request(), "abc");
    headless.advance(AFTER_REST);
    headless.settle();
    assert_eq!(harness.get_requests(), 2, "no second search after Enter");
}

#[test]
fn an_errors_reason_shows_at_once_while_the_field_has_the_focus() {
    let (mut headless, harness) = open();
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
        DANGER,
        "an error's edge is `danger`"
    );
    headless.save_shot(SHOTS, "error");
    harness.set_error_text("".into());
    headless.settle();
    assert!(!harness.get_error_shown(), "no error, no tooltip");
}

#[test]
fn esc_clears_the_text_and_a_second_esc_leaves_the_field() {
    let (mut headless, harness) = open();
    let y = harness.get_field_y() + ROW_Y;
    // A text to clear, after two searches.
    search_abc(&mut headless, y);

    // Esc clears and applies; a second Esc leaves the field.
    headless.press_key(Key::Escape);
    assert_eq!(harness.get_field_text(), "");
    assert_eq!(harness.get_requests(), 3);
    assert_eq!(harness.get_last_request(), "");
    assert!(harness.get_field_focus(), "the first Esc keeps the focus");
    headless.press_key(Key::Escape);
    assert!(
        !harness.get_field_focus(),
        "the second Esc leaves the field"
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
