//! The Table inside a page that scrolls (`crates/dome-ui/ui/components/table/table.slint`,
//! `crates/dome-ui/ui/components/scroll-bar/scroll-bar.slint`), as the Kit's sections sit in the Kit's page: the test
//! window `KitTableHarness` with its page larger than the window both ways. A grip drag resizes the column and a scroll
//! bar drag scrolls the rows, move after move, and the page stays where it is; the wheel over the rows or its scroll
//! bar scrolls the table, and the page only once the table is at its end.

#![cfg(feature = "kit")]

mod support;

use std::time::Duration;

use diskdome_ui::generated::{KitColumns, KitTableHarness};
use dome_ui_headless::Headless;
use slint::platform::Key;
use slint::{ComponentHandle, Model};
use support::table::{HEADER, INSET, ROW, over_fake_rows, show};

const ROWS: u32 = 1000;
/// A page twice as large as the window both ways: it can scroll down and sideways, as the Kit's does when its window
/// is narrower than its widest section.
const PAGE: f32 = 2000.0;
/// Ten rows in view (`support::table`: the table at x = y = `space-32`, header 24, rows 22).
const PAGE_ROWS: f32 = 10.0;
const HEADER_Y: f32 = INSET + HEADER / 2.0;
/// § 4.9: Name 300 in the File list, Size 100. `crates/dome-ui/ui/components/table/table.slint`: a grip is the 6 px on
/// a column's right edge, and a press 3 px inside it is on it.
const NAME: f32 = 300.0;
const SIZE: f32 = 100.0;
const GRIP_INSET: f32 = 3.0;
/// The harness's table is Name, Size and Files (80) and the 22 px of the Columns… button: the vertical bar
/// (`crates/dome-ui/ui/components/scroll-bar/scroll-bar.slint`, `scrollbar` 10) is its last 10 px, under the header, as
/// tall as the ten rows.
const TABLE_WIDTH: f32 = NAME + SIZE + 80.0 + 22.0;
const SCROLL_BAR: f32 = 10.0;
const BAR_X: f32 = INSET + TABLE_WIDTH - SCROLL_BAR / 2.0;
const BAR_TOP: f32 = INSET + HEADER;
const BAR_LENGTH: f32 = PAGE_ROWS * ROW;
/// `crates/dome-ui/ui/components/scroll-bar/scroll-bar.slint`: on 1000 rows the thumb is at its shortest,
/// `scroll-thumb-min` (24), so it travels the bar less that.
const THUMB: f32 = 24.0;
const TRAVEL: f32 = BAR_LENGTH - THUMB;
/// A drag as the real pointer sends it: a move every 2 px with a frame between them. The page takes a drag over
/// 8 px (Slint's `DISTANCE_THRESHOLD`), so ten moves are well past it.
const STEP: f32 = 2.0;
const GRIP_STEPS: u32 = 10;
/// Half the thumb's travel: the rows go half way, to row (1000 − 10) / 2.
const THUMB_STEPS: u32 = 49;
const HALF_WAY: i32 = 495;
/// A hand rests a moment on the thumb or the grip before it moves; past the 100 ms a scrolling page holds a press
/// back (Slint's `FORWARD_DELAY`), well within the 500 ms it watches a drag (`DURATION_THRESHOLD`).
const REST: Duration = Duration::from_millis(150);
/// One notch of a mouse wheel (Slint's winit backend: 60 px per line), and time for the page to scroll.
const NOTCH: f32 = 60.0;
const SETTLE: Duration = Duration::from_millis(500);
/// A point over the rows: the sixth in view.
const ROWS_Y: f32 = BAR_TOP + ROW * 5.5;

fn width_of(harness: &KitTableHarness, title: &str) -> f32 {
    harness
        .global::<KitColumns>()
        .get_columns()
        .iter()
        .find(|column| column.title == title)
        .map_or(-1.0, |column| column.width)
}

/// Presses at a point, rests, moves `steps` times by `step` along x or y with a frame between moves, and lets go.
fn drag(headless: &mut Headless, from: (f32, f32), step: (f32, f32), steps: u32) {
    headless.press(from.0, from.1);
    headless.wait(REST);
    let at = |n: u32| (from.0 + n as f32 * step.0, from.1 + n as f32 * step.1);
    for n in 1..=steps {
        headless.hover(at(n).0, at(n).1);
        headless.frame();
    }
    headless.release(at(steps).0, at(steps).1);
    headless.settle();
}

/// The test window in a page larger than itself both ways, shown off screen.
fn open() -> (Headless, KitTableHarness) {
    let (mut headless, harness, _rows) = over_fake_rows(ROWS);
    harness.set_page_width(PAGE);
    harness.set_page_height(PAGE);
    show(&mut headless, &harness);
    assert_eq!(harness.get_table_width(), TABLE_WIDTH);
    assert_eq!(width_of(&harness, "Size"), SIZE);
    (headless, harness)
}

/// The thumb, grabbed in its middle and dragged down half its travel.
fn drag_thumb_half_way(headless: &mut Headless) {
    drag(
        headless,
        (BAR_X, BAR_TOP + THUMB / 2.0),
        (0.0, STEP),
        THUMB_STEPS,
    );
}

/// A notch of the wheel down at `x` over the rows, and time for what it scrolls.
fn wheel_down(headless: &mut Headless, x: f32) {
    headless.wheel(x, ROWS_Y, -NOTCH);
    headless.wait(SETTLE);
}

/// End on the rows, after a click there.
fn go_to_the_end(headless: &mut Headless) {
    headless.click(INSET + NAME / 2.0, ROWS_Y);
    headless.press_key(Key::End);
    headless.wait(SETTLE);
}

/// The grip on Size's right edge, dragged 20 px to the right: Size follows to 120.
#[test]
fn a_grip_drag_resizes_the_column_and_leaves_the_page() {
    let (mut headless, harness) = open();
    let grip = INSET + NAME + SIZE - GRIP_INSET;
    drag(&mut headless, (grip, HEADER_Y), (STEP, 0.0), GRIP_STEPS);
    assert_eq!(
        width_of(&harness, "Size"),
        SIZE + GRIP_STEPS as f32 * STEP,
        "the grip keeps the drag"
    );
    assert_eq!(
        (harness.get_page_x(), harness.get_page_y()),
        (0.0, 0.0),
        "a grip drag leaves the page"
    );
}

/// The thumb dragged down half its travel: the rows go half way.
#[test]
fn a_thumb_drag_scrolls_the_rows_and_leaves_the_page() {
    let (mut headless, harness) = open();
    assert_eq!(THUMB_STEPS as f32 * STEP, TRAVEL / 2.0);
    drag_thumb_half_way(&mut headless);
    assert_eq!(
        (harness.get_first_row(), harness.get_row_offset()),
        (HALF_WAY, 0.0),
        "the thumb keeps the drag"
    );
    assert_eq!(
        (harness.get_page_x(), harness.get_page_y()),
        (0.0, 0.0),
        "a thumb drag leaves the page"
    );
}

/// A notch of the wheel scrolls the table by its 60 px: two rows and 16 px of the third.
#[test]
fn the_wheel_over_the_rows_scrolls_the_table_and_not_the_page() {
    let (mut headless, harness) = open();
    drag_thumb_half_way(&mut headless);
    wheel_down(&mut headless, INSET + NAME / 2.0);
    assert_eq!(
        (harness.get_first_row(), harness.get_row_offset()),
        (HALF_WAY + 2, NOTCH - 2.0 * ROW),
        "the wheel scrolls the table"
    );
    assert_eq!(
        harness.get_page_y(),
        0.0,
        "the page stays while the table scrolls"
    );
}

#[test]
fn past_the_tables_end_the_wheel_scrolls_the_page() {
    let (mut headless, harness) = open();
    go_to_the_end(&mut headless);
    let end = (harness.get_first_row(), harness.get_row_offset());
    assert_eq!(end, (ROWS as i32 - PAGE_ROWS as i32, 0.0));
    wheel_down(&mut headless, INSET + NAME / 2.0);
    assert_eq!((harness.get_first_row(), harness.get_row_offset()), end);
    assert!(
        harness.get_page_y() < 0.0,
        "past the table's end the wheel scrolls the page, at {}",
        harness.get_page_y()
    );
}

/// Over the table's scroll bar too.
#[test]
fn past_the_tables_end_the_wheel_over_its_bar_scrolls_the_page() {
    let (mut headless, harness) = open();
    // The page has already scrolled once over the rows, so the bar's notch must take it further.
    go_to_the_end(&mut headless);
    let end = (harness.get_first_row(), harness.get_row_offset());
    wheel_down(&mut headless, INSET + NAME / 2.0);
    let page_y = harness.get_page_y();
    wheel_down(&mut headless, BAR_X);
    assert_eq!((harness.get_first_row(), harness.get_row_offset()), end);
    assert!(
        harness.get_page_y() < page_y,
        "past the table's end the wheel over its bar scrolls the page, at {} from {page_y}",
        harness.get_page_y()
    );
}
