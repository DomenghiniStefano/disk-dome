//! The FormRow off screen (`crates/dome-ui/ui/components/field/form-row.slint`), on its test window
//! `KitFormRowHarness`: the control starts `label-gap` after a `form-label-w` label column, or at the row's start with
//! no label; the label stays level with a tall control's first line; a long description wraps inside the label's
//! column, under the label; a long label is cut at its column's edge; a click on the label is reported, not on a
//! disabled row's; a cut label says its whole text in its tooltip.

use std::ops::Range;

dome_ui_harness::test_window!("kit-form-row-harness");

use crate::generated::{KitFormRowHarness, Theme};
use dome_ui_headless::Headless;
use dome_ui_headless::access::bubble;
use dome_ui_headless::pixels::rgba;
use dome_ui_headless::waits::PAST_TOOLTIP_DELAY;
use slint::ComponentHandle;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;

// From the spec, in the dark theme and the normal density (the window's defaults).
/// `form-label-w` (150) and `label-gap` (6): the label's column, then the control.
const FORM_LABEL: f32 = 150.0;
const LABEL_GAP: f32 = 6.0;
/// `control` (28): the first line of a control a label is centred on by default.
const CONTROL: f32 = 28.0;
/// `choice-h` (24): the described row's first line.
const CHOICE: f32 = 24.0;
/// `caption`'s line (16): one line of a description. A description of three lines or more is taller than two.
const CAPTION_LINE: f32 = 16.0;
/// The long row's label (`kit-form-row-harness.slint`): it cannot fit in `form-label-w` in any font.
const LONG_LABEL: &str = "A label much longer than the column it sits in at the row's start";

/// The test window shown and drawn.
fn open() -> (Headless, KitFormRowHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitFormRowHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

/// The label's column of a row: from the row's start to the column's edge.
fn label_columns(harness: &KitFormRowHarness) -> Range<usize> {
    let x0 = harness.get_inset();
    x0 as usize..(x0 + FORM_LABEL) as usize
}

/// The columns between the label's column and the control: nothing of the label is drawn there.
fn gap_columns(harness: &KitFormRowHarness) -> Range<usize> {
    let edge = harness.get_inset() + FORM_LABEL;
    edge as usize..(edge + LABEL_GAP) as usize
}

#[test]
fn the_control_starts_after_the_label_column_and_its_gap() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_plain_control_x(),
        harness.get_inset() + FORM_LABEL + LABEL_GAP
    );
}

#[test]
fn with_no_label_the_control_takes_the_whole_row() {
    let (_headless, harness) = open();
    assert_eq!(harness.get_bare_control_x(), harness.get_inset());
}

/// A control four lines tall: the label is drawn within its first `control` line, not in its middle.
#[test]
fn the_label_stays_level_with_a_tall_controls_first_line() {
    let (headless, harness) = open();
    let bg = rgba(harness.global::<Theme>().get_bg());
    let top = harness.get_tall_y();
    assert_eq!(
        harness.get_tall_height(),
        4.0 * CONTROL,
        "the control is four lines tall"
    );
    let (first, last) = headless
        .ink_rows(
            label_columns(&harness),
            top as usize..(top + 4.0 * CONTROL) as usize,
            bg,
        )
        .expect("the label is drawn");
    assert!(
        first > top as usize && last < (top + CONTROL) as usize,
        "the label's ink, rows {first} to {last}, is inside the first line, {top} to {}",
        top + CONTROL
    );
}

/// The description sits under the label, in the label's column: more than two lines, nothing in the gap.
#[test]
fn a_long_description_wraps_under_the_label_in_its_column() {
    let (headless, harness) = open();
    let bg = rgba(harness.global::<Theme>().get_bg());
    let top = harness.get_described_y();
    let under = (top + CHOICE) as usize..(top + harness.get_described_height()) as usize;
    let (first, last) = headless
        .ink_rows(label_columns(&harness), under.clone(), bg)
        .expect("the description is drawn under the label");
    assert!(
        (last - first) as f32 > 2.0 * CAPTION_LINE,
        "the description wraps onto three lines or more (rows {first} to {last})"
    );
    assert_eq!(
        headless.ink_rows(gap_columns(&harness), under, bg),
        None,
        "the description never runs out of the label's column"
    );
}

#[test]
fn a_long_label_is_cut_at_its_columns_edge() {
    let (headless, harness) = open();
    let bg = rgba(harness.global::<Theme>().get_bg());
    let top = harness.get_long_label_y();
    let line = top as usize..(top + CONTROL) as usize;
    assert!(
        headless
            .ink_rows(label_columns(&harness), line.clone(), bg)
            .is_some(),
        "the label is drawn"
    );
    assert_eq!(
        headless.ink_rows(gap_columns(&harness), line, bg),
        None,
        "nothing of the label is drawn past its column"
    );
}

/// The pointer resting on the cut label: its tooltip says the whole text (`docs/slint.md` › Components).
#[test]
fn a_cut_label_says_its_whole_text_in_its_tooltip() {
    let (mut headless, harness) = open();
    headless.hover(
        harness.get_inset() + FORM_LABEL / 2.0,
        harness.get_long_label_y() + CONTROL / 2.0,
    );
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert_eq!(bubble(&harness).as_deref(), Some(LONG_LABEL));
}

/// A label that fits says nothing more on hover.
#[test]
fn a_label_that_fits_has_no_tooltip() {
    let (mut headless, harness) = open();
    headless.hover(
        harness.get_inset() + FORM_LABEL / 2.0,
        harness.get_plain_y() + CONTROL / 2.0,
    );
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert_eq!(bubble(&harness), None);
}

#[test]
fn a_click_on_the_label_is_reported() {
    let (mut headless, harness) = open();
    headless.click(
        harness.get_inset() + FORM_LABEL / 2.0,
        harness.get_plain_y() + CONTROL / 2.0,
    );
    assert_eq!(harness.get_plain_clicks(), 1);
}

#[test]
fn a_disabled_rows_label_takes_no_click() {
    let (mut headless, harness) = open();
    headless.click(
        harness.get_inset() + FORM_LABEL / 2.0,
        harness.get_off_y() + CONTROL / 2.0,
    );
    assert_eq!(harness.get_off_clicks(), 0);
}
