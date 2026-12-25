//! The ScrollArea off screen (`crates/dome-ui/ui/components/scroll-area/scroll-area.slint`), on its test window
//! `KitScrollAreaHarness`: a burst of the wheel scrolls the content by what the wheel reports, a drag of the bar's thumb
//! with many moves scrolls it by the content's length over the bar's, and a content that fits draws no bar.

use dome_ui_harness::design_system;
use dome_ui_harness::generated::{KitScrollAreaHarness, Theme};
use dome_ui_headless::Headless;
use dome_ui_headless::pixels::rgba;
use dome_ui_headless::waits::PAST_BASE;
use slint::ComponentHandle;
use slint::platform::Key;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;

// The harness's geometry, from the tokens it is built with (normal density).
/// `space-48`: the areas' top and the long one's left edge.
const MARGIN: f32 = 48.0;
/// `dialog-sm` / 2.
const AREA_W: f32 = 200.0;
/// The rows, each `row` tall; the area shows a quarter of them.
const ROWS: i32 = 40;
const ROW: f32 = 22.0;
const CONTENT: f32 = ROW * ROWS as f32;
const AREA_H: f32 = CONTENT / 4.0;
/// `scrollbar`: the bar's thickness.
const BAR: f32 = 10.0;

// The vertical bar of the long area (`crates/dome-ui/ui/components/scroll-bar/scroll-bar.slint`, no arrows): the thumb
// is the bar × visible / content, and the content moves by content / bar for each pixel the thumb moves.
const THUMB: f32 = AREA_H * AREA_H / CONTENT;
const RATIO: f32 = CONTENT / AREA_H;

/// What one notch of the wheel reports in the test: a Flickable moves by it.
const NOTCH: f32 = -40.0;
const NOTCHES: u32 = 3;
/// A thumb drag as the real pointer sends it: many small moves.
const DRAG: f32 = 40.0;
const DRAG_STEPS: u32 = 20;

fn open(headless: &mut Headless) -> KitScrollAreaHarness {
    let harness = KitScrollAreaHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.frame();
    headless.frame();
    assert_eq!(harness.get_margin(), MARGIN);
    assert_eq!(harness.get_area_width(), AREA_W);
    assert_eq!(harness.get_rows(), ROWS);
    assert_eq!(harness.get_area_height(), AREA_H);
    assert_eq!(harness.get_thickness(), BAR);
    assert_eq!(
        harness.get_long_height(),
        CONTENT,
        "the content is its rows' height"
    );
    harness
}

#[test]
fn a_wheel_burst_scrolls_the_content() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = open(&mut headless);

    headless.wheel_burst(MARGIN + AREA_W / 2.0, MARGIN + AREA_H / 2.0, NOTCH, NOTCHES);
    assert_eq!(
        harness.get_long_y(),
        NOTCH * NOTCHES as f32,
        "each notch scrolls by what the wheel reports"
    );
}

#[test]
fn a_thumb_drag_scrolls_the_content() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = open(&mut headless);

    let x = MARGIN + AREA_W - BAR / 2.0;
    let from = (x, MARGIN + THUMB / 2.0);
    headless.drag(from, (x, from.1 + DRAG), DRAG_STEPS);
    let moved = harness.get_long_y();
    assert!(
        (moved + DRAG * RATIO).abs() <= 1.0,
        "the content moves by content / bar for each pixel of the thumb ({moved})"
    );
}

#[test]
fn content_that_fits_draws_no_bar() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let _harness = open(&mut headless);

    // Along the fitting area's single row, the bar's columns are drawn as its middle is: the row alone.
    let left = MARGIN * 2.0 + AREA_W;
    let row = (MARGIN + ROW / 2.0) as usize;
    let middle = headless.pixel((left + AREA_W / 2.0) as usize, row);
    let bar = (left + AREA_W - BAR) as usize..(left + AREA_W) as usize;
    assert!(
        bar.clone()
            .all(|column| headless.pixel(column, row) == middle),
        "no bar over content that fits"
    );
    // The long area, by the same reading, draws its bar there.
    let long_middle = headless.pixel((MARGIN + AREA_W / 2.0) as usize, row);
    let long_bar = (MARGIN + AREA_W - BAR) as usize..(MARGIN + AREA_W) as usize;
    assert!(
        long_bar
            .into_iter()
            .any(|column| headless.pixel(column, row) != long_middle),
        "a bar over content that overflows"
    );
}

// The second row of areas and the third column, `space-48` apart: the focusable area (its rows end with a `small`
// button, `control-sm` 24 tall), the horizontal one, the one scrolling both ways and the disabled one.
const THIRD_X: f32 = MARGIN * 3.0 + AREA_W * 2.0;
const SECOND_X: f32 = MARGIN * 2.0 + AREA_W;
const LOWER: f32 = MARGIN * 2.0 + AREA_H;
const BUTTON: f32 = 24.0;
const KEYED_RANGE: f32 = CONTENT + BUTTON - AREA_H;
/// `scroll-step`: one table row.
const STEP: f32 = ROW;

/// The focusable area's offset after `key`, the keyboard focus on it.
fn keyed_after(headless: &mut Headless, harness: &KitScrollAreaHarness, key: Key) -> f32 {
    harness.invoke_focus_keyed();
    headless.settle();
    headless.key(key);
    harness.get_keyed_y()
}

#[test]
fn a_focusable_areas_arrows_scroll_it_by_a_step() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = open(&mut headless);
    assert_eq!(
        keyed_after(&mut headless, &harness, Key::DownArrow),
        -STEP,
        "↓ one step"
    );
    assert_eq!(
        keyed_after(&mut headless, &harness, Key::UpArrow),
        0.0,
        "↑ back"
    );
}

#[test]
fn a_focusable_areas_page_keys_scroll_it_by_its_length() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = open(&mut headless);
    assert_eq!(
        keyed_after(&mut headless, &harness, Key::PageDown),
        -AREA_H,
        "PgDn a page"
    );
    assert_eq!(
        keyed_after(&mut headless, &harness, Key::PageUp),
        0.0,
        "PgUp back"
    );
}

#[test]
fn a_focusable_areas_home_and_end_go_to_its_ends() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = open(&mut headless);
    assert_eq!(
        keyed_after(&mut headless, &harness, Key::End),
        -KEYED_RANGE,
        "End: the last row"
    );
    assert_eq!(
        keyed_after(&mut headless, &harness, Key::Home),
        0.0,
        "Home: the first"
    );
}

/// Its focus is a frame inside its edge, so what holds it (a dialog's body) cannot cut it.
#[test]
fn a_focused_area_draws_its_focus_inside_its_edge() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = open(&mut headless);
    let focus = rgba(harness.global::<Theme>().get_focus());

    keyed_after(&mut headless, &harness, Key::DownArrow);
    assert_eq!(
        headless.pixel(THIRD_X as usize, (MARGIN + AREA_H / 2.0) as usize),
        focus,
        "the frame inside the left edge"
    );
}

/// A horizontal area lays a line out at its own width, not at its eliding minimum: the line scrolls, whole.
#[test]
fn a_horizontal_area_lays_an_eliding_line_out_whole() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = open(&mut headless);
    assert!(
        harness.get_wide_content_width() > AREA_W,
        "the line is wider than the area: {}",
        harness.get_wide_content_width()
    );
}

#[test]
fn a_focusable_horizontal_areas_side_arrows_scroll_it() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = open(&mut headless);
    harness.invoke_focus_wide();
    headless.settle();
    headless.key(Key::RightArrow);
    assert_eq!(harness.get_wide_x(), -STEP, "→ one step");
}

/// Where both axes overflow, the bars stop short of each other: the corner square shows the content. At rest only a
/// thumb is drawn (the track shows while the bar is widened), so the content is scrolled to its end first: the vertical
/// thumb then sits at its bar's end, which is just above the corner.
#[test]
fn both_bars_stop_short_of_the_corner() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = open(&mut headless);
    let range = CONTENT - AREA_H;
    let notches = (range / -NOTCH).ceil() as u32 + 1;
    headless.wheel_burst(
        SECOND_X + AREA_W / 2.0,
        LOWER + AREA_H / 2.0,
        NOTCH,
        notches,
    );
    assert_eq!(harness.get_both_y(), -range, "scrolled to the end");

    let corner = (SECOND_X + AREA_W - BAR / 2.0, LOWER + AREA_H - BAR / 2.0);
    let beside = headless.pixel((corner.0 - BAR * 3.0) as usize, corner.1 as usize);
    assert_eq!(
        headless.pixel(corner.0 as usize, corner.1 as usize),
        beside,
        "the corner is the content's"
    );
    let above = (corner.0, corner.1 - BAR);
    assert_ne!(
        headless.pixel(above.0 as usize, above.1 as usize),
        headless.pixel((above.0 - BAR * 3.0) as usize, above.1 as usize),
        "the vertical thumb ends just above it"
    );
}

#[test]
fn a_disabled_areas_bar_takes_no_drag() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = open(&mut headless);
    let x = THIRD_X + AREA_W - BAR / 2.0;
    let from = (x, LOWER + THUMB / 2.0);
    headless.drag(from, (x, from.1 + DRAG), DRAG_STEPS);
    assert_eq!(harness.get_off_y(), 0.0, "a disabled area does not scroll");
}

/// Its owner brings a part into view by writing the offset (a menu's highlighted row): row 1, `raised`, at the top.
#[test]
fn an_offset_written_by_the_owner_scrolls_the_content() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = open(&mut headless);
    let top = (
        (MARGIN + AREA_W / 2.0) as usize,
        (MARGIN + ROW / 2.0) as usize,
    );
    harness.set_long_y(-ROW);
    headless.settle();
    assert_eq!(
        headless.pixel(top.0, top.1),
        rgba(harness.global::<Theme>().get_raised()),
        "the second row at the top"
    );
}

/// The keyboard focus moving to a control out of view scrolls it into view (Slint's own), and the offset says so.
#[test]
fn a_focused_child_is_brought_into_view() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = open(&mut headless);
    harness.invoke_focus_far_button();
    // Slint scrolls a focused element into view smoothly (a spring, not a token): past its glide, the button is in view.
    headless.wait(PAST_BASE);
    assert!(
        harness.get_keyed_y() <= -(KEYED_RANGE - 1.0),
        "scrolled to the button at the end: {}",
        harness.get_keyed_y()
    );
}
