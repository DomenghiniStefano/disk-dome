//! The ScrollArea off screen (`crates/dome-ui/ui/components/scroll-area/scroll-area.slint`), on its test window
//! `KitScrollAreaHarness`: a burst of the wheel scrolls the content by what the wheel reports, a drag of the bar's thumb
//! with many moves scrolls it by the content's length over the bar's, and a content that fits draws no bar.

use dome_ui_harness::design_system;
use dome_ui_harness::generated::KitScrollAreaHarness;
use dome_ui_headless::Headless;
use slint::ComponentHandle;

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
