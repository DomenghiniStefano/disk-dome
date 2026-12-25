//! The TextField off screen (`crates/dome-ui/ui/components/field/text-field.slint`), on its test window
//! `KitTextFieldHarness`: the label above a `control`-tall box and the help under it; a hidden label takes no room; a
//! long help wraps, a long label is cut at the field's edge and does not widen it; the field keeps `field-w-min`
//! squeezed and fills a column that stretches it; a child sits at the box's end, centred in it; hover turns the edge
//! `line-strong`, a disabled field is faded, a read-only one keeps the look; typing reports each edit and Enter, Esc
//! does nothing; the edge turns `accent-text` with the focus and `danger` with an error, whose message adds a red line
//! under the grey help; a click on the label or the icon focuses the text; Tab out turns the keyboard flag on and the
//! next field shows its ring, in `focus` (`ink`); a disabled or read-only field takes no typing, a read-only text can be
//! selected (its `accent-soft` fill), the owner selects all or a part; the text starts at the padding, or after the
//! leading icon; a text longer than the box stays inside it and slides to show the caret; a label at the start sits
//! beside the box; a `small` field is `control-sm` tall; what a screen reader is told: the name (the label, else the
//! placeholder), the description (the error over the help), the placeholder, and the error as a polite live region.
//!
//! `DISKDOME_KIT_SHOTS=<folder>` also saves the window with the error and the ring, for a look.

use std::ops::Range;

use dome_ui_harness::design_system;
use dome_ui_harness::generated::{InputMode, KitTextFieldHarness};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{description, named, only};
use i_slint_backend_testing::{AccessibleLiveness, AccessibleRole};
use slint::ComponentHandle;
use slint::platform::Key;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;

// From the spec, in the dark theme and the normal density (the window's defaults).
/// `body` line (`docs/slint.md` › Typography): the label's height.
const LABEL: f32 = 18.0;
/// `field-gap` (4): between the label, the box and each message.
const GAP: f32 = 4.0;
/// `control` (`docs/slint.md` › Sizes and density): the box's height.
const BOX: f32 = 28.0;
/// `caption` line (`docs/slint.md` › Typography): one line of help or error.
const MESSAGE: f32 = 16.0;
/// `field-w` (240): the field's width in a row that does not stretch it.
const FIELD_W: f32 = 240.0;
/// `line`, `accent-text` (a focused edge) and `danger` in the dark theme (`docs/slint.md` › Colour, `docs/slint.md` ›
/// Borders and focus), as the edge pixel reads them (opaque).
const LINE: [u8; 4] = [0x28, 0x2a, 0x2d, 0xff];
/// `line-strong` in the dark theme: the edge under the pointer.
const LINE_STRONG: [u8; 4] = [0x6b, 0x6e, 0x73, 0xff];
const ACCENT_TEXT: [u8; 4] = [0x37, 0xc2, 0xbb, 0xff];
const DANGER: [u8; 4] = [0xf6, 0x6d, 0x67, 0xff];
/// The keyboard ring, `focus` (= `ink`) in the dark theme: not the edge's accent.
const RING: [u8; 4] = [0xe8, 0xea, 0xec, 0xff];
/// The window's ground, `bg` in the dark theme.
const BG: [u8; 4] = [0x0f, 0x11, 0x13, 0xff];
/// A selection's fill as the pixel reads it: `accent-soft` (#37c2bb at 0x38) blended over the field's own ground
/// (#1c1e20) in the dark theme, `SELECTION_TOLERANCE` per channel for the renderer's rounding.
const SELECTION: [u8; 3] = [0x22, 0x42, 0x42];
const SELECTION_TOLERANCE: u8 = 3;
/// The ring is 2 px wide (`border-focus`), 1 px outside the edge (`focus-gap`): its middle is 2 px left of the box.
const RING_OUT: f32 = 2.0;
/// Over the field's text, inside the box.
const TEXT_X: f32 = 60.0;
/// `field-pad-x`, the leading icon (`Size.icon`, normal density) and `field-icon-gap` after it
/// (`crates/dome-ui/ui/components/field/text-field.slint`).
const PAD_X: usize = 6;
const ICON: usize = 16;
const ICON_GAP: usize = 4;
/// `form-label-w` (150) and `label-gap` (6): a label at the start, then the box.
const FORM_LABEL: f32 = 150.0;
const LABEL_GAP: f32 = 6.0;
/// `control-sm`, normal density: a `small` field's box.
const BOX_SMALL: f32 = 24.0;
/// Past the box's right edge, where a text running out of it would be drawn: up to the second column (`field-w` × 2).
const PAST_BOX: Range<usize> = 258..470;
/// The box's first columns after its padding, left of `TEXT_X`, where a long text's first characters show until it
/// slides.
const START_W: usize = 30;
/// How far a selection's fill may stop short of a glyph's ink at the text's ends, in columns: the middle row crosses the
/// first and last glyphs, whose ink covers the fill there.
const SELECT_REACH: usize = 3;
/// The rows the text is read in, inside the box.
const INK_INSET: f32 = 4.0;
/// Inside the box, in its start padding: the field's ground.
const GROUND_X: usize = 3;
/// How far a centred child may be from the exact centre, in pixels.
const CENTRE_TOLERANCE: f32 = 0.5;
/// How far from the field's start the text is looked for, short of its end.
const READ_W: usize = 160;
/// `field-w-min` (80): the narrowest a field goes.
const FIELD_W_MIN: f32 = 80.0;
/// How far each side of a field's right edge a long label's row is read: the «…» before it, the ground after.
const CUT_SPAN: usize = 24;

/// Whether a pixel is the `danger` red of an error rather than the grey ink of a help: red well above green.
fn reddish(pixel: [u8; 4]) -> bool {
    i32::from(pixel[0]) - i32::from(pixel[1]) > 60
}

/// Whether any pixel of the rows `top..top + MESSAGE`, across the field from `left`, is reddish.
fn red_in(headless: &Headless, left: f32, top: f32) -> bool {
    (top as usize..(top + MESSAGE) as usize)
        .any(|y| (left as usize..(left + FIELD_W) as usize).any(|x| reddish(headless.pixel(x, y))))
}

/// The first and last inked column of the box at `left`, `top`, within `columns` of it (counted from `left`).
fn ink(
    headless: &Headless,
    left: usize,
    top: f32,
    columns: Range<usize>,
) -> Option<(usize, usize)> {
    let ground = headless.pixel(left + GROUND_X, (top + BOX / 2.0) as usize);
    headless
        .ink_columns(
            left + columns.start..left + columns.end,
            (top + INK_INSET) as usize..(top + BOX - INK_INSET) as usize,
            ground,
        )
        .map(|(first, last)| (first - left, last - left))
}

/// The prefix of this test's shots (`Headless::save_shot`).
const SHOTS: &str = "textfield";

/// Two turns of the loop, and a fresh frame: a change handler is seen in the next one.
fn settle_redrawn(headless: &mut Headless) {
    headless.frame();
    headless.request_redraw();
    headless.frame();
}

/// The test window shown and drawn.
fn open() -> (Headless, KitTextFieldHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitTextFieldHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    settle_redrawn(&mut headless);
    (headless, harness)
}

/// The middle height of the first field's box.
fn box_middle(harness: &KitTextFieldHarness) -> f32 {
    harness.get_field_y() + harness.get_field_box_y() + BOX / 2.0
}

/// The pixel of the first field's left edge.
fn edge(headless: &Headless, harness: &KitTextFieldHarness) -> [u8; 4] {
    headless.pixel(harness.get_inset() as usize, box_middle(harness) as usize)
}

/// The pixel where the keyboard ring would be, left of a box at height `y`.
fn ring(headless: &Headless, harness: &KitTextFieldHarness, y: f32) -> [u8; 4] {
    headless.pixel((harness.get_inset() - RING_OUT) as usize, y as usize)
}

/// A click in the first field's text, which gives it the focus.
fn click_field(headless: &mut Headless, harness: &KitTextFieldHarness) {
    headless.click(TEXT_X, box_middle(harness));
    settle_redrawn(headless);
}

/// The first field focused, with «ab» typed into it.
fn type_ab(headless: &mut Headless, harness: &KitTextFieldHarness) {
    click_field(headless, harness);
    headless.type_text("ab");
    settle_redrawn(headless);
}

/// The first field focused, with an error set.
fn focus_with_error(headless: &mut Headless, harness: &KitTextFieldHarness) {
    click_field(headless, harness);
    harness.set_error_text("Too long".into());
    settle_redrawn(headless);
}

/// The label above, the box under it, the help under the box.
#[test]
fn the_box_sits_between_its_label_and_its_help() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_field_box_y(),
        LABEL + GAP,
        "the box sits under its label"
    );
    assert_eq!(
        harness.get_field_box_height(),
        BOX,
        "the box is `control` tall"
    );
    assert_eq!(harness.get_field_width(), FIELD_W);
    assert_eq!(
        harness.get_field_height(),
        LABEL + GAP + BOX + GAP + MESSAGE,
        "label, box and one line of help"
    );
}

/// Without an icon the text starts at the padding (plus its first glyph's side bearing); with one, the icon sits there
/// and the same text moves by the icon and its gap.
#[test]
fn the_text_starts_at_the_padding_or_after_the_leading_icon() {
    let (headless, harness) = open();
    let x0 = harness.get_inset() as usize;
    let (plain_start, _) =
        ink(&headless, x0, harness.get_plain_y(), 0..READ_W).expect("the text is drawn");
    assert!(
        (PAD_X..PAD_X + 3).contains(&plain_start),
        "no icon: the text starts at the padding, not at {plain_start}"
    );
    let iconed_top = harness.get_iconed_y();
    let (icon_start, icon_end) =
        ink(&headless, x0, iconed_top, 0..PAD_X + ICON).expect("the icon is drawn");
    assert!(
        icon_start >= PAD_X && icon_end < PAD_X + ICON,
        "the icon in its slot"
    );
    let (text_start, _) =
        ink(&headless, x0, iconed_top, PAD_X + ICON..READ_W).expect("the text is drawn");
    assert_eq!(
        text_start,
        plain_start + ICON + ICON_GAP,
        "the text follows the icon"
    );
}

#[test]
fn the_edge_at_rest_is_line() {
    let (headless, harness) = open();
    assert_eq!(
        edge(&headless, &harness),
        LINE,
        "the edge at rest is `line`"
    );
}

#[test]
fn a_hidden_label_takes_no_room() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_hidden_box_y(),
        0.0,
        "a hidden label takes no room"
    );
}

/// Between words.
#[test]
fn a_long_help_wraps_at_the_fields_width() {
    let (_headless, harness) = open();
    assert_eq!(harness.get_wordy_width(), FIELD_W);
    assert!(
        harness.get_wordy_height() > harness.get_terse_height(),
        "a long help wraps onto more lines at the field's width"
    );
}

#[test]
fn a_long_label_is_cut_at_the_fields_edge_and_does_not_widen_it() {
    let (headless, harness) = open();
    assert_eq!(
        harness.get_long_label_width(),
        FIELD_W,
        "a long label does not widen the field"
    );
    // Cut at the field's edge: ink up to it, the ground past it.
    let label_mid = (harness.get_long_label_y() + LABEL / 2.0) as usize;
    let label_end = (harness.get_long_label_x() + FIELD_W) as usize;
    assert!(
        (label_end - CUT_SPAN..label_end).any(|x| headless.pixel(x, label_mid) != BG),
        "a long label runs to the field's edge"
    );
    assert!(
        (label_end + 1..label_end + CUT_SPAN).all(|x| headless.pixel(x, label_mid) == BG),
        "a long label is cut at the field's edge"
    );
}

#[test]
fn a_squeezed_field_keeps_field_w_min() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_narrow_width(),
        FIELD_W_MIN,
        "never under `field-w-min`"
    );
}

#[test]
fn a_field_fills_the_column_that_stretches_it() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_stretched_width(),
        harness.get_stretched_room(),
        "it stretches to fill its column"
    );
}

/// `field-pad-x` from the edge; shorter than the box, it is centred in it, not at its top (a small button is 24 px in
/// the 28 px box).
#[test]
fn a_child_sits_centred_at_the_boxs_end() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_end_x(),
        FIELD_W - PAD_X as f32 - harness.get_end_width(),
        "the child sits at the box's end"
    );
    assert!(
        harness.get_end_height() < harness.get_end_box_height(),
        "the child is shorter than the box, or the centring proves nothing"
    );
    assert!(
        (harness.get_end_y() - (harness.get_end_box_height() - harness.get_end_height()) / 2.0)
            .abs()
            <= CENTRE_TOLERANCE,
        "the child is centred in the box"
    );
}

/// The hint that the box takes text, as Windows' text box: the edge only, nothing moves.
#[test]
fn hover_turns_the_edge_line_strong() {
    let (mut headless, harness) = open();
    let x0 = harness.get_inset() as usize;
    let plain_middle = harness.get_plain_y() + BOX / 2.0;
    headless.hover(TEXT_X, plain_middle);
    settle_redrawn(&mut headless);
    assert_eq!(
        headless.pixel(x0, plain_middle as usize),
        LINE_STRONG,
        "under the pointer the edge is `line-strong`"
    );
}

#[test]
fn a_disabled_field_is_faded() {
    let (headless, harness) = open();
    let x0 = harness.get_inset() as usize;
    let faded = headless.pixel(x0, (harness.get_off_y() + BOX / 2.0) as usize);
    assert!(faded != LINE && faded != BG, "a disabled field is faded");
}

#[test]
fn a_read_only_field_keeps_the_look() {
    let (headless, harness) = open();
    let x0 = harness.get_inset() as usize;
    assert_eq!(
        headless.pixel(x0, (harness.get_fixed_y() + BOX / 2.0) as usize),
        LINE,
        "a read-only field keeps the look"
    );
}

/// No ring: the pointer brought the focus.
#[test]
fn a_click_focuses_the_text_with_an_accent_edge_and_no_ring() {
    let (mut headless, harness) = open();
    click_field(&mut headless, &harness);
    assert!(
        harness.get_field_focus(),
        "a click puts the focus in the text"
    );
    assert_eq!(
        edge(&headless, &harness),
        ACCENT_TEXT,
        "a focused edge is `accent-text`"
    );
    assert_eq!(
        ring(&headless, &harness, box_middle(&harness)),
        BG,
        "no ring after a click"
    );
}

#[test]
fn each_edit_is_reported_with_the_text_so_far() {
    let (mut headless, harness) = open();
    type_ab(&mut headless, &harness);
    assert_eq!(harness.get_field_text(), "ab");
    assert_eq!(harness.get_edits(), 2, "one edit per character");
    assert_eq!(harness.get_last_edit(), "ab");
}

#[test]
fn enter_reports_the_whole_text() {
    let (mut headless, harness) = open();
    type_ab(&mut headless, &harness);
    headless.press_key(Key::Return);
    assert_eq!(harness.get_accepts(), 1, "Enter accepts");
    assert_eq!(harness.get_last_accept(), "ab");
}

/// The field has no Esc of its own.
#[test]
fn esc_leaves_the_text_and_the_focus() {
    let (mut headless, harness) = open();
    type_ab(&mut headless, &harness);
    headless.press_key(Key::Escape);
    settle_redrawn(&mut headless);
    assert_eq!(harness.get_field_text(), "ab", "Esc leaves the text");
    assert!(harness.get_field_focus(), "Esc leaves the focus");
}

/// Over the focus, until the error is cleared.
#[test]
fn an_error_turns_the_focused_edge_danger() {
    let (mut headless, harness) = open();
    focus_with_error(&mut headless, &harness);
    assert_eq!(
        edge(&headless, &harness),
        DANGER,
        "an error's edge is `danger`"
    );
    harness.set_error_text("".into());
    settle_redrawn(&mut headless);
    assert_eq!(
        edge(&headless, &harness),
        ACCENT_TEXT,
        "no error, the focus edge again"
    );
}

/// The help first, in grey; the error under it, in red.
#[test]
fn an_error_adds_a_red_line_under_the_grey_help() {
    let (mut headless, harness) = open();
    focus_with_error(&mut headless, &harness);
    assert_eq!(
        harness.get_field_height(),
        LABEL + GAP + BOX + GAP + MESSAGE + GAP + MESSAGE,
        "the error adds a line under the help"
    );
    let left = harness.get_inset();
    let help_top = harness.get_field_y() + LABEL + GAP + BOX + GAP;
    assert!(!red_in(&headless, left, help_top), "the help is first");
    assert!(
        red_in(&headless, left, help_top + MESSAGE + GAP),
        "the error is under the help"
    );
    headless.save_shot(SHOTS, "error");
}

#[test]
fn tab_out_turns_the_keyboard_flag_on_and_the_next_field_shows_its_ring() {
    let (mut headless, harness) = open();
    click_field(&mut headless, &harness);
    headless.press_key(Key::Tab);
    settle_redrawn(&mut headless);
    assert!(harness.get_other_focus(), "Tab moves to the next field");
    assert!(
        harness.global::<InputMode>().get_keyboard(),
        "Tab out of a field is keyboard navigation"
    );
    let other_middle = harness.get_other_y() + BOX / 2.0;
    assert_eq!(
        ring(&headless, &harness, other_middle),
        RING,
        "the keyboard ring shows"
    );
    headless.save_shot(SHOTS, "ring");
}

/// The ring goes with the pointer.
#[test]
fn a_click_on_the_label_focuses_its_field_with_no_ring() {
    let (mut headless, harness) = open();
    // Tab out first, so the keyboard flag is on and the focus elsewhere.
    click_field(&mut headless, &harness);
    headless.press_key(Key::Tab);
    settle_redrawn(&mut headless);
    headless.click(TEXT_X, harness.get_field_y() + LABEL / 2.0);
    settle_redrawn(&mut headless);
    assert!(harness.get_field_focus(), "the label focuses its field");
    assert!(!harness.global::<InputMode>().get_keyboard());
    assert_eq!(
        ring(&headless, &harness, box_middle(&harness)),
        BG,
        "no ring after the label's click"
    );
}

#[test]
fn a_disabled_field_takes_no_typing() {
    let (mut headless, harness) = open();
    headless.click(TEXT_X, harness.get_off_y() + BOX / 2.0);
    headless.type_text("z");
    settle_redrawn(&mut headless);
    assert_eq!(harness.get_off_text(), "kept");
}

#[test]
fn a_read_only_field_takes_no_typing() {
    let (mut headless, harness) = open();
    headless.click(TEXT_X, harness.get_fixed_y() + BOX / 2.0);
    headless.type_text("z");
    settle_redrawn(&mut headless);
    assert_eq!(harness.get_fixed_text(), "fixed");
}

/// The columns of the middle row of the box at `top`, counted from `x0`, that show the selection's own fill: looked for
/// rather than any change of the row, which a drawn caret would make too.
fn selected_columns(headless: &Headless, x0: usize, top: f32) -> Vec<usize> {
    let middle = (top + BOX / 2.0) as usize;
    (x0..x0 + READ_W)
        .filter(|&x| {
            SELECTION
                .iter()
                .zip(headless.pixel(x, middle))
                .all(|(want, got)| want.abs_diff(got) <= SELECTION_TOLERANCE)
        })
        .collect()
}

/// A double click marks its word.
#[test]
fn a_read_only_text_can_be_selected() {
    let (mut headless, harness) = open();
    let x0 = harness.get_inset() as usize;
    let top = harness.get_fixed_y();
    // The focus is in the read-only text before the double click.
    headless.click(TEXT_X, top + BOX / 2.0);
    settle_redrawn(&mut headless);
    assert!(
        selected_columns(&headless, x0, top).is_empty(),
        "nothing is selected before"
    );
    headless.double_click(x0 as f32 + PAD_X as f32 + 4.0, top + BOX / 2.0);
    settle_redrawn(&mut headless);
    assert!(
        !selected_columns(&headless, x0, top).is_empty(),
        "a double click selects the read-only text: its `accent-soft` fill"
    );
}

/// The plain field («node») focused by a click, nothing selected.
fn focus_plain(headless: &mut Headless, harness: &KitTextFieldHarness) {
    headless.click(TEXT_X, harness.get_plain_y() + BOX / 2.0);
    settle_redrawn(headless);
}

/// Over the whole text: the fill starts at the text's first column and reaches its last.
#[test]
fn select_all_selects_the_whole_text() {
    let (mut headless, harness) = open();
    let x0 = harness.get_inset() as usize;
    let top = harness.get_plain_y();
    let (first, last) = ink(&headless, x0, top, 0..READ_W).expect("the text is drawn");
    focus_plain(&mut headless, &harness);
    harness.invoke_select_all_plain();
    settle_redrawn(&mut headless);
    let selected = selected_columns(&headless, x0, top);
    assert!(
        selected
            .first()
            .is_some_and(|&x| x - x0 <= first + SELECT_REACH),
        "the fill starts at the text's first glyph"
    );
    assert!(
        selected
            .last()
            .is_some_and(|&x| x - x0 + SELECT_REACH >= last),
        "the fill reaches the text's last glyph"
    );
}

/// «no» of «node»: the fill stops well before the text's end.
#[test]
fn select_range_selects_only_that_part() {
    let (mut headless, harness) = open();
    let x0 = harness.get_inset() as usize;
    let top = harness.get_plain_y();
    let (_, last) = ink(&headless, x0, top, 0..READ_W).expect("the text is drawn");
    focus_plain(&mut headless, &harness);
    harness.invoke_select_plain_start(2);
    settle_redrawn(&mut headless);
    let selected = selected_columns(&headless, x0, top);
    assert!(!selected.is_empty(), "the part is selected");
    assert!(
        selected
            .last()
            .is_some_and(|&x| x - x0 + SELECT_REACH < last),
        "only the first two letters are selected, not the whole text"
    );
}

/// Ink past the box's right edge would be the text running out of it.
#[test]
fn a_long_text_stays_inside_the_box() {
    let (headless, harness) = open();
    let middle = (harness.get_long_text_y() + BOX / 2.0) as usize;
    assert!(
        PAST_BOX.clone().all(|x| headless.pixel(x, middle) == BG),
        "nothing of the text is drawn past the box"
    );
}

/// The caret taken to the end of a text longer than the box: the text slides left, so the box's start shows other
/// characters than the path's first ones. Read away from the click, where the caret was drawn before.
#[test]
fn the_caret_at_the_end_of_a_long_text_stays_in_view() {
    let (mut headless, harness) = open();
    let x0 = harness.get_inset() as usize;
    let top = harness.get_long_text_y();
    let start = x0 + PAD_X..x0 + PAD_X + START_W;
    let rows = top as usize..(top + BOX) as usize;
    // The click puts the caret inside the text, which shows from its start.
    headless.click(TEXT_X, top + BOX / 2.0);
    settle_redrawn(&mut headless);
    let before = headless.pixels_in(start.clone(), rows.clone());
    headless.caret_to_end();
    settle_redrawn(&mut headless);
    assert_ne!(
        headless.pixels_in(start, rows),
        before,
        "the text slid to show the caret at its end"
    );
}

/// `form-label-w` wide, then `label-gap`, then the box: no label above it.
#[test]
fn a_label_at_the_start_sits_beside_the_box() {
    let (headless, harness) = open();
    let x0 = harness.get_inset();
    let middle = (harness.get_beside_y() + BOX / 2.0) as usize;
    assert_eq!(harness.get_beside_box_y(), 0.0, "no label above the box");
    assert_eq!(
        headless.pixel((x0 + FORM_LABEL + LABEL_GAP) as usize, middle),
        LINE,
        "the box's edge starts after the label's room"
    );
    assert!(
        (x0 as usize..(x0 + FORM_LABEL) as usize).any(|x| headless.pixel(x, middle) != BG),
        "the label is drawn in its room, level with the box"
    );
}

#[test]
fn a_small_field_is_control_sm_tall() {
    let (_headless, harness) = open();
    assert_eq!(harness.get_small_box_height(), BOX_SMALL);
}

/// Named by its label; a field with none by its placeholder.
#[test]
fn the_text_is_named_by_its_label_or_else_its_placeholder() {
    let (_headless, harness) = open();
    only(&harness, "Name", AccessibleRole::TextInput);
    only(&harness, "Other", AccessibleRole::TextInput);
}

#[test]
fn the_text_says_its_placeholder() {
    let (_headless, harness) = open();
    assert_eq!(
        only(&harness, "Name", AccessibleRole::TextInput)
            .accessible_placeholder_text()
            .as_deref(),
        Some("Folder name")
    );
}

/// The help, until an error replaces it in what is said after the name.
#[test]
fn the_text_is_described_by_the_error_over_the_help() {
    let (mut headless, harness) = open();
    assert_eq!(
        description(&harness, "Name", AccessibleRole::TextInput),
        "Shown in the list"
    );
    harness.set_error_text("Too long".into());
    settle_redrawn(&mut headless);
    assert_eq!(
        description(&harness, "Name", AccessibleRole::TextInput),
        "Too long"
    );
}

/// Narrator says it as it appears, the focus staying in the text.
#[test]
fn an_error_is_a_polite_live_region() {
    let (mut headless, harness) = open();
    focus_with_error(&mut headless, &harness);
    let messages = named(&harness, "Too long", AccessibleRole::Text);
    assert_eq!(messages.len(), 1, "the error's message is one text");
    assert_eq!(
        messages[0].accessible_live_region(),
        Some(AccessibleLiveness::Polite)
    );
}

#[test]
fn a_click_on_the_leading_icon_focuses_the_text() {
    let (mut headless, harness) = open();
    headless.click(
        harness.get_inset() + (PAD_X + ICON / 2) as f32,
        harness.get_iconed_y() + BOX / 2.0,
    );
    settle_redrawn(&mut headless);
    assert!(
        harness.get_iconed_focus(),
        "a click on the icon focuses the text"
    );
}
