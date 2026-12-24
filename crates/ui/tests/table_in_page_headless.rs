//! The Table inside a page that scrolls (`crates/dome-ui/ui/components/table/table.slint`,
//! `crates/dome-ui/ui/components/scroll-bar/scroll-bar.slint`), as the Kit's sections sit in the Kit's page: the test
//! window `KitTableHarness` with its page larger than the window both ways. A grip drag resizes the column and a scroll
//! bar drag scrolls the rows, move after move, and the page stays where it is; the wheel over the rows or its scroll
//! bar scrolls the table, and the page only once the table is at its end.

#![cfg(feature = "kit")]

use std::time::Duration;

use diskdome_ui::design_system;
use diskdome_ui::generated::KitTableHarness;
use diskdome_ui::kit_table::FakeRows;
use diskdome_ui::table_columns::{harness_columns, wire_harness};
use dome_ui_headless::Headless;
use slint::platform::Key;
use slint::{ComponentHandle, Model, ModelRc};

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
const ROWS: u32 = 1000;
/// A page twice as large as the window both ways: it can scroll down and sideways, as the Kit's does when its window
/// is narrower than its widest section.
const PAGE: f32 = 2000.0;
/// The harness puts the table at x = y = `space-32`; `docs/slint.md` › Sizes and density, normal density: header 24,
/// rows 22, ten rows in view.
const INSET: f32 = 32.0;
const HEADER: f32 = 24.0;
const ROW: f32 = 22.0;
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

fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}

fn width_of(harness: &KitTableHarness, title: &str) -> f32 {
    harness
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
    settle(headless);
}

#[test]
fn drags_and_the_wheel_stay_with_the_table_inside_a_scrolling_page() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitTableHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    let columns = harness_columns();
    let rows = FakeRows::new(ROWS, &columns);
    harness.set_rows(ModelRc::from(rows.clone()));
    let selecting = rows.clone();
    harness.on_select(move |row, gesture| selecting.select(row, gesture));
    wire_harness(&harness, &columns);
    harness.set_page_width(PAGE);
    harness.set_page_height(PAGE);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);
    assert_eq!(harness.get_table_width(), TABLE_WIDTH);
    assert_eq!(width_of(&harness, "Size"), SIZE);

    // The grip on Size's right edge, dragged 20 px to the right: Size follows to 120 and the page does not move.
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

    // The thumb, grabbed in its middle and dragged down half its travel: the rows go half way.
    assert_eq!(THUMB_STEPS as f32 * STEP, TRAVEL / 2.0);
    drag(
        &mut headless,
        (BAR_X, BAR_TOP + THUMB / 2.0),
        (0.0, STEP),
        THUMB_STEPS,
    );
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

    // A notch of the wheel over the rows scrolls the table by its 60 px: two rows and 16 px of the third.
    let rows_y = BAR_TOP + ROW * 5.5;
    headless.wheel(INSET + NAME / 2.0, rows_y, -NOTCH);
    headless.wait(SETTLE);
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

    // At the table's end (End on its rows), the wheel goes on to the page.
    headless.click(INSET + NAME / 2.0, rows_y);
    headless.press_key(Key::End);
    headless.wait(SETTLE);
    let end = (harness.get_first_row(), harness.get_row_offset());
    assert_eq!(end, (ROWS as i32 - PAGE_ROWS as i32, 0.0));
    headless.wheel(INSET + NAME / 2.0, rows_y, -NOTCH);
    headless.wait(SETTLE);
    assert_eq!((harness.get_first_row(), harness.get_row_offset()), end);
    assert!(
        harness.get_page_y() < 0.0,
        "past the table's end the wheel scrolls the page, at {}",
        harness.get_page_y()
    );
    // Over the table's scroll bar too.
    let page_y = harness.get_page_y();
    headless.wheel(BAR_X, rows_y, -NOTCH);
    headless.wait(SETTLE);
    assert_eq!((harness.get_first_row(), harness.get_row_offset()), end);
    assert!(
        harness.get_page_y() < page_y,
        "past the table's end the wheel over its bar scrolls the page, at {} from {page_y}",
        harness.get_page_y()
    );
}
