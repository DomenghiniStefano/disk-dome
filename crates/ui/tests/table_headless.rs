//! The Table off screen (`crates/dome-ui/ui/components/table/table.slint`, § 6.1, § 6.2), on its test window
//! `KitTableHarness` over the Kit's fake rows: `row` tall rows under a `header-row` header; click, Ctrl+click and
//! Shift+click select through `dome_ui::table`; the arrows, PgUp / PgDn, Home / End, Space, Ctrl+A, Esc and Enter act
//! on the cursor (Ctrl moves it alone); the selected rows are `accent-soft` while the table has the focus and
//! `selected-inactive` without it; the wheel moves by the pixels it reports and the rows glide there from where they
//! were, a step mid-glide for its whole glide (at once with reduced motion); a right click selects the row and asks
//! for the menu; a sortable header under the pointer takes the veil and a click on it asks for its column's sort; 14
//! million rows reach the last one exactly.

#![cfg(feature = "kit")]

mod support;

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use diskdome_ui::generated::{
    KitTableHarness, Size, TableRow, TableSortDirection, Theme, ThemeMode,
};
use diskdome_ui::kit_table::{FakeRows, KIT_ROWS};
use diskdome_ui::table_columns::{harness_columns, wire_harness};
use dome_ui_headless::Headless;
use dome_ui_headless::access::description;
use dome_ui_headless::pixels::{near, over, rgba};
use dome_ui_headless::waits::PAST_FAST;
use i_slint_backend_testing::{AccessibleRole, ElementQuery};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, Model, ModelRc, ModelTracker, SharedString};
use support::table::{
    HEADER, INSET, ROW, harness, over_fake_rows, row_y, show, window_chords_go_on,
};

/// § 4.9: Name 300 in the File list, Size 100.
const NAME: f32 = 300.0;
const SIZE: f32 = 100.0;
/// `docs/slint.md` › Sizes and density: the scroll bar's thickness, the height of the sideways bar's band.
const SCROLLBAR: f32 = 10.0;
/// A table width that leaves Name, Size and Files (300, 100, 80) less than they need, and the harness's own, which
/// fits them with the 22 px of the Columns… button.
const NARROW: f32 = 300.0;
const FITS: f32 = 502.0;
/// The harness makes the table this many rows tall.
const PAGE: i32 = 10;
const ROWS: u32 = 1000;
/// Inside the 22 px after the last column (Files, 80), left of the scroll bar, where no text is drawn.
const FILL_X: f32 = INSET + NAME + SIZE + 80.0 + 5.0;
/// A point on a row's name.
const NAME_X: f32 = INSET + 40.0;
/// A point of the Name header past its title and short of its resize grip.
const HEADER_BLANK_X: f32 = INSET + NAME - 40.0;
/// The window's wheel step for one notch of a mouse wheel (Slint's winit backend: 60 px per line).
const NOTCH: f32 = 60.0;
/// The harness glides in `Motion.fast` × 10 (900 ms), so a debug build sees where the rows start; past it, with the
/// frame that shows its end.
const GLIDE_DONE: Duration = Duration::from_millis(1200);
/// A few frames of that glide, well before it ends.
const GLIDE_WATCH: Duration = Duration::from_millis(100);
/// More than half of that glide: two of them run past its end.
const GLIDE_PART: Duration = Duration::from_millis(500);

/// The test window over the fake rows, shown off screen.
fn open() -> (Headless, KitTableHarness, Rc<FakeRows>) {
    let (mut headless, harness, rows) = over_fake_rows(ROWS);
    show(&mut headless, &harness);
    (headless, harness, rows)
}

/// The colour under a row, read where only its fill is drawn, before anything is selected.
fn row_ground(headless: &Headless) -> [u8; 4] {
    headless.pixel(FILL_X as usize, row_y(5) as usize)
}

/// Row 2 clicked: one row selected, the table with the focus.
fn click_third_row(headless: &mut Headless) {
    headless.click(NAME_X, row_y(2));
    headless.settle();
}

/// Rows 4 to 6 selected from the anchor, row 4: a click, a Ctrl+click, a Shift+click.
fn select_rows_four_to_six(headless: &mut Headless) {
    click_third_row(headless);
    headless.click_with(Key::Control, NAME_X, row_y(4));
    headless.settle();
    headless.click_with(Key::Shift, NAME_X, row_y(6));
    headless.settle();
}

/// Ctrl+Shift+click on row 1, which adds the range from the anchor.
fn ctrl_shift_click_second_row(headless: &mut Headless, harness: &KitTableHarness) {
    let control = SharedString::from(Key::Control);
    harness.window().dispatch_event(WindowEvent::KeyPressed {
        text: control.clone(),
    });
    headless.click_with(Key::Shift, NAME_X, row_y(1));
    harness
        .window()
        .dispatch_event(WindowEvent::KeyReleased { text: control });
    headless.settle();
}

/// Row 6 clicked: it alone selected, the cursor and the anchor on it, the table with the focus.
fn click_row_six(headless: &mut Headless) {
    headless.click(NAME_X, row_y(6));
    headless.settle();
}

/// From row 6, ↓ and twice Shift+↓: rows 7 to 9 selected.
fn extend_to_row_nine(headless: &mut Headless) {
    headless.press_key(Key::DownArrow);
    headless.settle();
    headless.press_key_with(Key::Shift, Key::DownArrow);
    headless.press_key_with(Key::Shift, Key::DownArrow);
    headless.settle();
}

/// Then Ctrl+↓ and Ctrl+Space: row 10 added to them.
fn add_row_ten(headless: &mut Headless) {
    extend_to_row_nine(headless);
    headless.press_key_with(Key::Control, Key::DownArrow);
    headless.settle();
    headless.press_key_with(Key::Control, Key::Space);
    headless.settle();
}

/// Then Ctrl+↓ and Shift+Space: rows 10 and 11 selected.
fn extend_to_row_eleven(headless: &mut Headless) {
    add_row_ten(headless);
    headless.press_key_with(Key::Control, Key::DownArrow);
    headless.press_key_with(Key::Shift, Key::Space);
    headless.settle();
}

/// From row 6, End and Home: the cursor on row 0.
fn go_to_the_first_row(headless: &mut Headless) {
    click_row_six(headless);
    headless.press_key(Key::End);
    headless.settle();
    headless.press_key(Key::Home);
    headless.settle();
}

/// Then two PgDn and a PgUp: the cursor on row 9, the first in view, the last glide still to run.
fn go_to_row_nine(headless: &mut Headless) {
    go_to_the_first_row(headless);
    headless.press_key(Key::PageDown);
    headless.settle();
    headless.press_key(Key::PageDown);
    headless.settle();
    headless.press_key(Key::PageUp);
    headless.settle();
}

/// Every row selected and then none, the cursor on row 9.
fn select_all_and_clear(headless: &mut Headless) {
    headless.press_text_with(Key::Control, "a");
    headless.settle();
    headless.press_key(Key::Escape);
    headless.settle();
}

/// Once the glide to row 9 is over, a right click on row 12, fourth in view: it selected and with the cursor.
fn right_click_row_twelve(headless: &mut Headless) {
    go_to_row_nine(headless);
    headless.wait(GLIDE_DONE);
    headless.right_click(NAME_X, row_y(3));
    headless.settle();
}

/// Then row 13 added and a right click on row 12: both selected, the cursor on row 12, the first row in view 9.
fn right_click_two_rows(headless: &mut Headless) {
    right_click_row_twelve(headless);
    headless.click_with(Key::Control, NAME_X, row_y(4));
    headless.right_click(NAME_X, row_y(3));
    headless.settle();
}

/// One notch of the wheel down over the rows.
fn wheel_down(headless: &mut Headless) {
    headless.wheel(NAME_X, row_y(5), -NOTCH);
    headless.settle();
}

/// Three notches down, the last one during the second's glide, each glide then over.
fn wheel_down_three_notches(headless: &mut Headless) {
    wheel_down(headless);
    headless.wait(GLIDE_DONE);
    wheel_down(headless);
    headless.wait(GLIDE_PART);
    headless.wheel(NAME_X, row_y(5), -NOTCH);
    headless.wait(GLIDE_PART);
    headless.wait(GLIDE_DONE);
}

/// Where the harness put the table, from the tokens.
#[test]
fn the_table_is_laid_out_by_the_tokens() {
    let (_headless, harness, _rows) = open();
    assert_eq!(
        harness.get_inset(),
        INSET,
        "the harness's inset is `space-32`"
    );
    assert_eq!(harness.get_row_height(), ROW, "rows are `row` tall");
    assert_eq!(
        harness.get_header_height(),
        HEADER,
        "the header is `header-row` tall"
    );
    assert_eq!(harness.get_name_width(), NAME, "Name is 300 wide");
    assert_eq!(harness.get_size_width(), SIZE, "Size is 100 wide");
    assert_eq!(
        harness.get_page_rows(),
        PAGE,
        "a page is the rows wholly in view"
    );
}

/// The pointer (§ 6.1).
#[test]
fn a_click_selects_one_row_and_gives_the_table_the_focus() {
    let (mut headless, harness, rows) = open();
    click_third_row(&mut headless);
    assert_eq!(rows.selected(), 1, "a click selects one row");
    assert_eq!(harness.get_cursor_row(), 2, "the cursor follows the click");
    assert!(harness.get_focused(), "a click gives the table the focus");
}

#[test]
fn a_selected_row_is_accent_soft_while_the_table_has_the_focus() {
    let (mut headless, harness, _rows) = open();
    let ground = row_ground(&headless);
    click_third_row(&mut headless);
    assert!(
        near(
            headless.pixel(FILL_X as usize, row_y(2) as usize),
            over(rgba(harness.global::<Theme>().get_accent_soft()), ground)
        ),
        "a selected row is `accent-soft` while the table has the focus"
    );
}

#[test]
fn ctrl_click_adds_a_row() {
    let (mut headless, _harness, rows) = open();
    click_third_row(&mut headless);
    headless.click_with(Key::Control, NAME_X, row_y(4));
    headless.settle();
    assert_eq!(rows.selected(), 2, "Ctrl+click adds a row");
}

#[test]
fn shift_click_selects_from_the_anchor() {
    let (mut headless, _harness, rows) = open();
    select_rows_four_to_six(&mut headless);
    assert_eq!(
        rows.selected(),
        3,
        "Shift+click selects from the anchor (the Ctrl+clicked row 4) to row 6, instead"
    );
}

/// The range from the anchor (row 4) to row 1 is added to what is selected: rows 1 to 6.
#[test]
fn ctrl_shift_click_adds_the_range_from_the_anchor() {
    let (mut headless, harness, rows) = open();
    select_rows_four_to_six(&mut headless);
    ctrl_shift_click_second_row(&mut headless, &harness);
    assert_eq!(
        rows.selected(),
        6,
        "Ctrl+Shift+click adds the range from the anchor"
    );
}

#[test]
fn without_the_focus_a_selected_row_is_selected_inactive() {
    let (mut headless, harness, _rows) = open();
    select_rows_four_to_six(&mut headless);
    ctrl_shift_click_second_row(&mut headless, &harness);
    harness.invoke_blur();
    headless.settle();
    assert!(!harness.get_focused());
    assert!(
        near(
            headless.pixel(FILL_X as usize, row_y(5) as usize),
            rgba(harness.global::<Theme>().get_selected_inactive())
        ),
        "a selected row is `selected-inactive` while the focus is elsewhere"
    );
}

/// The keys (§ 6.2): plain arrows select, Shift extends, Ctrl moves the cursor alone.
#[test]
fn an_arrow_selects_the_cursors_row_only() {
    let (mut headless, harness, rows) = open();
    click_row_six(&mut headless);
    headless.press_key(Key::DownArrow);
    headless.settle();
    assert_eq!(harness.get_cursor_row(), 7);
    assert_eq!(rows.selected(), 1, "an arrow selects the cursor's row only");
}

#[test]
fn shift_arrows_extend_from_the_anchor() {
    let (mut headless, harness, rows) = open();
    click_row_six(&mut headless);
    extend_to_row_nine(&mut headless);
    assert_eq!(harness.get_cursor_row(), 9);
    assert_eq!(rows.selected(), 3, "Shift+arrows extend from the anchor");
}

#[test]
fn ctrl_arrow_moves_the_cursor_without_selecting() {
    let (mut headless, harness, rows) = open();
    click_row_six(&mut headless);
    extend_to_row_nine(&mut headless);
    headless.press_key_with(Key::Control, Key::DownArrow);
    headless.settle();
    assert_eq!(harness.get_cursor_row(), 10, "Ctrl+arrow moves the cursor");
    assert_eq!(rows.selected(), 3, "… without selecting");
}

#[test]
fn an_arrow_past_the_last_row_in_view_glides_the_cursor_into_view() {
    let (mut headless, harness, _rows) = open();
    click_row_six(&mut headless);
    extend_to_row_nine(&mut headless);
    headless.press_key_with(Key::Control, Key::DownArrow);
    headless.settle();
    assert_eq!(harness.get_first_row(), 1, "the cursor is kept in view");
    assert!(
        harness.get_glide() > 0.0,
        "a row away, the arrow glides the rows there"
    );
}

#[test]
fn ctrl_space_adds_the_cursors_row() {
    let (mut headless, _harness, rows) = open();
    click_row_six(&mut headless);
    add_row_ten(&mut headless);
    assert_eq!(rows.selected(), 4, "Ctrl+Space adds the cursor's row");
}

/// From the anchor (row 10, just toggled) to the cursor, one row further: rows 10 and 11.
#[test]
fn shift_space_extends_from_the_anchor_to_the_cursor() {
    let (mut headless, _harness, rows) = open();
    click_row_six(&mut headless);
    extend_to_row_eleven(&mut headless);
    assert_eq!(
        rows.selected(),
        2,
        "Shift+Space extends from the anchor to the cursor"
    );
}

/// Space alone on a third row, with two selected: that row only.
#[test]
fn space_replaces_the_selection_with_the_cursors_row() {
    let (mut headless, _harness, rows) = open();
    click_row_six(&mut headless);
    extend_to_row_eleven(&mut headless);
    headless.press_key_with(Key::Control, Key::DownArrow);
    headless.press_key(Key::Space);
    headless.settle();
    assert_eq!(rows.selected(), 1, "Space replaces the selection");
    assert!(
        rows.row_data(12).is_some_and(|row| row.selected),
        "… with the cursor's row"
    );
}

#[test]
fn end_jumps_to_the_last_row_at_once() {
    let (mut headless, harness, _rows) = open();
    click_row_six(&mut headless);
    headless.press_key(Key::End);
    headless.settle();
    assert_eq!(harness.get_cursor_row(), 999);
    assert_eq!(harness.get_first_row(), 990, "End shows the last page");
    assert_eq!(harness.get_glide(), 0.0, "End jumps there at once");
}

#[test]
fn home_goes_back_to_the_first_row() {
    let (mut headless, harness, _rows) = open();
    go_to_the_first_row(&mut headless);
    assert_eq!(harness.get_cursor_row(), 0);
    assert_eq!(harness.get_first_row(), 0);
}

#[test]
fn page_down_goes_to_the_last_row_in_view_and_then_a_page_further() {
    let (mut headless, harness, _rows) = open();
    go_to_the_first_row(&mut headless);
    headless.press_key(Key::PageDown);
    headless.settle();
    assert_eq!(
        harness.get_cursor_row(),
        9,
        "PgDn first goes to the last row in view"
    );
    assert_eq!(harness.get_first_row(), 0);
    headless.press_key(Key::PageDown);
    headless.settle();
    assert_eq!(harness.get_cursor_row(), 18, "… then a page further");
    assert_eq!(harness.get_first_row(), 9);
    assert!(harness.get_glide() > 0.0, "a page away, PgDn glides");
}

#[test]
fn page_up_first_goes_to_the_first_row_in_view() {
    let (mut headless, harness, _rows) = open();
    go_to_row_nine(&mut headless);
    assert_eq!(
        harness.get_cursor_row(),
        9,
        "PgUp first goes to the first row in view"
    );
}

/// § 6.1: Ctrl+A selects the cursor's level, and a flat list is one level: every row (a tree asks for its level,
/// `table_tree_headless.rs`).
#[test]
fn ctrl_a_in_a_flat_list_selects_every_row() {
    let (mut headless, _harness, rows) = open();
    go_to_row_nine(&mut headless);
    headless.press_text_with(Key::Control, "a");
    headless.settle();
    assert_eq!(rows.selected(), u64::from(ROWS), "Ctrl+A selects every row");
}

#[test]
fn escape_clears_the_selection() {
    let (mut headless, _harness, rows) = open();
    go_to_row_nine(&mut headless);
    headless.press_text_with(Key::Control, "a");
    headless.settle();
    headless.press_key(Key::Escape);
    headless.settle();
    assert_eq!(rows.selected(), 0, "Esc clears the selection");
}

/// `docs/slint.md` › Layers and collisions: Esc closes the top layer only. With nothing selected the table has nothing
/// to close, and the Esc goes on to the window (where it closes the notice).
#[test]
fn escape_with_nothing_selected_goes_on_to_the_window() {
    let (mut headless, harness, rows) = open();
    headless.click(NAME_X, row_y(0));
    headless.settle();
    headless.key(Key::Escape);
    assert_eq!(
        (rows.selected(), harness.get_window_keys()),
        (0, 0),
        "the first Esc is the table's: it clears the selection"
    );
    headless.key(Key::Escape);
    assert_eq!(
        harness.get_window_keys(),
        1,
        "the next goes on to the window"
    );
}

/// § 6.2: the window's own chords go on from the rows to the window, which takes each: Ctrl+Tab does not move the keys
/// to the header, Alt+Enter opens no row, Alt+← → leave the cursor.
#[test]
fn the_windows_chords_go_on_from_the_rows() {
    let (mut headless, harness, _rows) = open();
    headless.click(NAME_X, row_y(0));
    headless.settle();
    window_chords_go_on(&mut headless, &harness);
    assert_eq!(
        (
            harness.get_header_cursor(),
            harness.get_opened_row(),
            harness.get_cursor_row()
        ),
        (-1, -1, 0),
        "the keys stay on the cursor's row, and no row opens"
    );
}

/// Space acts on the cursor's row and brings it into view, as every key that uses the cursor does: after a wheel
/// scroll it never selects a row out of sight.
#[test]
fn space_brings_the_cursors_row_into_view() {
    let (mut headless, harness, _rows) = open();
    headless.click(NAME_X, row_y(0));
    headless.wheel_burst(NAME_X, row_y(5), -NOTCH, 3);
    headless.wait(GLIDE_DONE);
    assert!(
        harness.get_first_row() > 0,
        "the wheel scrolled the cursor's row away"
    );
    headless.key(Key::Space);
    assert_eq!(harness.get_first_row(), 0, "Space brings it back into view");
}

/// How wide the first row's size («1.82 TB») is drawn, from its number's first ink to its unit's last: the padding
/// that changes with the density moves both ends alike.
fn size_text_width(headless: &Headless, harness: &KitTableHarness) -> usize {
    let top = INSET + harness.get_header_height();
    let rows = (top as usize + 1)..((top + harness.get_row_height()) as usize - 1);
    let ground = headless.pixel(FILL_X as usize, rows.start);
    let size = ((INSET + NAME) as usize)..((INSET + NAME + SIZE) as usize);
    let (first, last) = headless
        .ink_columns(size, rows, ground)
        .expect("the first row shows its size");
    last - first
}

/// `docs/slint.md` › Sizes and density: table cells are `body` in normal density and the smaller `caption` in compact,
/// so the same figure is drawn narrower.
#[test]
fn compact_cells_are_drawn_in_the_smaller_step() {
    let (mut headless, harness, _rows) = open();
    let normal = size_text_width(&headless, &harness);
    harness.global::<Size>().set_compact(true);
    headless.wait(PAST_FAST);
    let compact = size_text_width(&headless, &harness);
    assert!(
        compact < normal,
        "a compact cell's text is narrower: {compact} against {normal}"
    );
}

#[test]
fn space_selects_the_cursors_row() {
    let (mut headless, _harness, rows) = open();
    go_to_row_nine(&mut headless);
    select_all_and_clear(&mut headless);
    headless.press_key(Key::Space);
    headless.settle();
    assert_eq!(rows.selected(), 1, "Space selects the cursor's row");
}

#[test]
fn enter_opens_the_cursors_row() {
    let (mut headless, harness, _rows) = open();
    go_to_row_nine(&mut headless);
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(harness.get_opened_row(), 9, "Enter opens the cursor's row");
}

#[test]
fn the_menu_key_asks_for_the_cursors_menu() {
    let (mut headless, harness, _rows) = open();
    go_to_row_nine(&mut headless);
    headless.press_key(Key::Menu);
    headless.settle();
    assert_eq!(
        harness.get_menu_row(),
        9,
        "the Menu key asks for the cursor's menu"
    );
    assert_eq!(
        harness.get_menu_y(),
        HEADER + ROW,
        "… under the cursor's row (row 9 is the first in view)"
    );
}

/// The keys glide there; once the glide is over the rows are where the pointer expects them.
#[test]
fn a_glide_ends() {
    let (mut headless, harness, _rows) = open();
    go_to_row_nine(&mut headless);
    headless.wait(GLIDE_DONE);
    assert_eq!(harness.get_glide(), 0.0, "a glide ends");
}

#[test]
fn a_right_click_on_an_unselected_row_selects_it_and_asks_for_its_menu() {
    let (mut headless, harness, rows) = open();
    right_click_row_twelve(&mut headless);
    assert_eq!(harness.get_menu_row(), 12);
    assert_eq!(rows.selected(), 1, "a right click selects the row it is on");
    assert_eq!(harness.get_cursor_row(), 12);
}

/// Row 13 added, a right click on row 12 leaves both.
#[test]
fn a_right_click_on_a_selected_row_keeps_the_selection() {
    let (mut headless, harness, rows) = open();
    right_click_row_twelve(&mut headless);
    headless.click_with(Key::Control, NAME_X, row_y(4));
    let asked = harness.get_menu_requests();
    headless.right_click(NAME_X, row_y(3));
    headless.settle();
    assert_eq!(
        rows.selected(),
        2,
        "a right click on a selected row keeps the selection"
    );
    assert_eq!(
        harness.get_menu_requests(),
        asked + 1,
        "… and its release asks for the menu"
    );
    assert_eq!(harness.get_menu_row(), 12);
}

/// 60 px is 2 rows of 22 and 16 px into the next one.
#[test]
fn the_wheel_moves_by_the_pixels_it_reports() {
    let (mut headless, harness, _rows) = open();
    right_click_two_rows(&mut headless);
    wheel_down(&mut headless);
    assert_eq!(harness.get_first_row(), 9 + 2);
    assert_eq!(harness.get_row_offset(), 16.0, "the wheel moves by pixels");
    headless.wait(GLIDE_DONE);
    wheel_down(&mut headless);
    assert_eq!(harness.get_first_row(), 9 + 5, "120 px is 5 rows and 10 px");
    assert_eq!(harness.get_row_offset(), 10.0);
}

/// The rows start from where they were (row 12, selected, still on the fourth line) and glide there.
#[test]
fn a_wheel_step_glides_the_rows_from_where_they_were() {
    let (mut headless, harness, _rows) = open();
    let ground = row_ground(&headless);
    right_click_two_rows(&mut headless);
    wheel_down(&mut headless);
    let glide = harness.get_glide();
    assert!(
        glide > 0.0 && glide <= NOTCH,
        "the rows glide from where they were: {glide}"
    );
    // Row 12 is drawn `glide - NOTCH` below its place on the fourth line: the glide runs on the clock, so the sample
    // follows the row rather than a fixed pixel (a slow machine has already moved it up).
    let selected_fill = over(rgba(harness.global::<Theme>().get_accent_soft()), ground);
    let row_centre = row_y(3) + glide - NOTCH;
    assert!(
        near(
            headless.pixel(FILL_X as usize, row_centre as usize),
            selected_fill
        ),
        "as the glide runs, row 12 is still drawn where the glide puts it"
    );
    headless.wait(GLIDE_DONE);
    assert_eq!(harness.get_glide(), 0.0, "… and stop there");
    assert!(
        !near(
            headless.pixel(FILL_X as usize, row_y(3) as usize),
            selected_fill
        ),
        "after the glide row 12 has moved up"
    );
}

/// A step during a glide glides for its own whole duration, not for what was left of the first one's.
#[test]
fn a_wheel_step_mid_glide_glides_for_its_whole_duration() {
    let (mut headless, harness, _rows) = open();
    right_click_two_rows(&mut headless);
    wheel_down(&mut headless);
    headless.wait(GLIDE_DONE);
    wheel_down(&mut headless);
    headless.wait(GLIDE_PART);
    headless.wheel(NAME_X, row_y(5), -NOTCH);
    headless.wait(GLIDE_PART);
    assert!(
        harness.get_glide() > 0.0,
        "a step mid-glide still glides past the first glide's end"
    );
    headless.wait(GLIDE_DONE);
    assert_eq!(harness.get_first_row(), 9 + 8, "180 px is 8 rows and 4 px");
}

/// With Windows' «Animation effects» off.
#[test]
fn with_reduced_motion_the_wheel_moves_the_rows_at_once() {
    let (mut headless, harness, _rows) = open();
    right_click_two_rows(&mut headless);
    wheel_down_three_notches(&mut headless);
    harness.set_reduced(true);
    headless.settle();
    headless.wheel(NAME_X, row_y(5), NOTCH);
    headless.settle();
    assert_eq!(harness.get_first_row(), 9 + 5, "60 px back up");
    assert_eq!(harness.get_row_offset(), 10.0);
    assert_eq!(harness.get_glide(), 0.0, "no glide with reduced motion");
}

#[test]
fn the_wheel_leaves_the_cursor() {
    let (mut headless, harness, _rows) = open();
    right_click_two_rows(&mut headless);
    wheel_down_three_notches(&mut headless);
    assert_eq!(harness.get_cursor_row(), 12, "the wheel leaves the cursor");
}

/// The hover says a click sorts. In the light theme, where the veil and the rows' `hover` are far apart (dark, on `bg`,
/// they are within the rounding).
#[test]
fn a_hovered_sortable_header_takes_the_veil() {
    let (mut headless, harness, _rows) = open();
    let theme = harness.global::<Theme>();
    theme.set_mode(ThemeMode::Light);
    headless.settle();
    let header_blank = (HEADER_BLANK_X as usize, (INSET + 2.0) as usize);
    let header_ground = headless.pixel(header_blank.0, header_blank.1);
    headless.hover(NAME_X, INSET + HEADER / 2.0);
    headless.settle();
    assert!(
        near(
            headless.pixel(header_blank.0, header_blank.1),
            over(rgba(theme.get_state_hover()), header_ground)
        ),
        "a hovered sortable header is `state-hover` over its ground"
    );
}

/// A header click asks for its column's sort (§ 4.3): Name ascending first.
#[test]
fn a_header_click_asks_for_its_columns_sort() {
    let (mut headless, harness, _rows) = open();
    headless.click(NAME_X, INSET + HEADER / 2.0);
    headless.settle();
    assert_eq!(harness.get_sorted_column(), 0);
    assert_eq!(
        harness.get_sorted_direction(),
        TableSortDirection::Ascending
    );
}

/// Size is sorted largest first to begin with.
#[test]
fn a_click_on_the_sorted_column_reverses_it() {
    let (mut headless, harness, _rows) = open();
    headless.click(INSET + NAME + SIZE / 2.0, INSET + HEADER / 2.0);
    headless.settle();
    assert_eq!(harness.get_sorted_column(), 1);
    assert_eq!(
        harness.get_sorted_direction(),
        TableSortDirection::Ascending,
        "a click on the sorted column reverses it"
    );
}

/// What a screen reader hears (§ 4.3): text reads A to Z, numbers largest first; the other header says no sort.
#[test]
fn a_screen_reader_hears_which_column_is_sorted_and_how() {
    let (mut headless, harness, _rows) = open();
    // English, whatever the OS says.
    slint::select_bundled_translation("en").expect("English is bundled");
    let (name, size) = (("Name", "Size"), ("Size", "Name"));
    for (column, (sorted, other), direction, said) in [
        (0, name, TableSortDirection::Ascending, "sorted A to Z"),
        (0, name, TableSortDirection::Descending, "sorted Z to A"),
        (
            1,
            size,
            TableSortDirection::Descending,
            "sorted largest first",
        ),
        (
            1,
            size,
            TableSortDirection::Ascending,
            "sorted smallest first",
        ),
    ] {
        harness.set_sort_column(column);
        harness.set_sort_direction(direction);
        headless.settle();
        assert_eq!(description(&harness, sorted, AccessibleRole::Button), said);
        assert_eq!(
            description(&harness, other, AccessibleRole::Button),
            "",
            "{other} is not sorted"
        );
    }
}

/// The sideways bar has a band of its own under the rows while the columns overflow
/// (`crates/dome-ui/ui/components/table/table.slint`), and gives it back when they fit: the three columns fit the
/// window's table; at 300 wide Name is at its minimum and they overflow. The window is as tall as the rows plus the
/// band while it shows, so the rows are the same height either way.
#[test]
fn the_sideways_bar_has_a_band_of_its_own_while_the_columns_overflow() {
    let (mut headless, harness, _rows) = open();
    assert!(!harness.get_scrolls_sideways());
    assert_eq!(harness.get_rows_height(), PAGE as f32 * ROW);
    harness.set_table_width(NARROW);
    headless.settle();
    assert!(harness.get_scrolls_sideways());
    assert_eq!(
        harness.get_rows_height(),
        PAGE as f32 * ROW,
        "the band is not taken from the rows' height twice: they stop above it"
    );
    assert_eq!(
        harness.get_table_height(),
        HEADER + PAGE as f32 * ROW + SCROLLBAR,
        "the table is the rows and the band under them"
    );
    assert_eq!(
        harness.get_page_rows(),
        PAGE,
        "a page counts the rows above the band"
    );
    harness.set_table_width(FITS);
    headless.settle();
}

/// Millions of rows: End shows the very last ones.
#[test]
fn end_reaches_the_last_of_millions_of_rows() {
    let (mut headless, harness, _rows) = open();
    click_row_six(&mut headless);
    let many = FakeRows::new(KIT_ROWS, &harness_columns());
    harness.set_rows(ModelRc::from(many));
    headless.settle();
    headless.press_key(Key::End);
    headless.settle();
    let last = i32::try_from(KIT_ROWS).expect("the Kit's rows fit an i32") - 1;
    assert_eq!(harness.get_cursor_row(), last);
    assert_eq!(harness.get_first_row(), last + 1 - PAGE);
}

// The fake rows, counting how many times the table asks for a row, and the furthest row it asked for.
struct CountingRows {
    rows: Rc<FakeRows>,
    asked: Rc<Cell<usize>>,
    furthest: Rc<Cell<usize>>,
}

impl Model for CountingRows {
    type Data = TableRow;

    fn row_count(&self) -> usize {
        self.rows.row_count()
    }

    fn row_data(&self, row: usize) -> Option<TableRow> {
        self.asked.set(self.asked.get() + 1);
        self.furthest.set(self.furthest.get().max(row));
        self.rows.row_data(row)
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        self.rows.model_tracker()
    }
}

/// `crates/dome-ui/ui/components/table/table.slint`: 14 million rows scroll as smoothly as 10. Only the rows in view
/// are read: of 14 million, the first page (rows 0 to 9). A wheel step asks the model for the rows it brings into view;
/// the frames of the glide after it only move them, and ask for none (they took 4× a still frame when they did).
#[test]
fn a_glide_asks_the_model_for_no_row_between_steps() {
    let (mut headless, harness) = harness();
    let asked = Rc::new(Cell::new(0));
    let furthest = Rc::new(Cell::new(0));
    let columns = harness_columns();
    harness.set_rows(ModelRc::new(CountingRows {
        rows: FakeRows::new(KIT_ROWS, &columns),
        asked: asked.clone(),
        furthest: furthest.clone(),
    }));
    wire_harness(&harness, &columns);
    show(&mut headless, &harness);
    assert_eq!(
        furthest.get(),
        PAGE as usize - 1,
        "only the rows in view are read"
    );

    headless.wheel(NAME_X, row_y(5), -NOTCH);
    headless.settle();
    assert!(harness.get_glide() > 0.0, "the rows are gliding");
    asked.set(0);
    headless.wait(GLIDE_WATCH);
    assert!(harness.get_glide() > 0.0, "the rows are still gliding");
    assert_eq!(asked.get(), 0, "the glide's frames ask for no row");
}

/// `crates/dome-ui/ui/components/table/table.slint`, accessibility: the table is a `table` named by its `label`; each
/// row a `list-item` named by its first cell, then its kind and its other cells, with its index, the row count and
/// whether it is selected.
#[test]
fn a_screen_reader_hears_a_table_of_rows() {
    let (mut headless, harness, _rows) = over_fake_rows(ROWS);
    show(&mut headless, &harness);

    let tables = ElementQuery::from_root(&harness)
        .match_accessible_role(AccessibleRole::Table)
        .match_accessible_label("Test rows")
        .find_all();
    assert!(!tables.is_empty(), "a table named by its label");

    headless.click(NAME_X, row_y(2));
    headless.settle();
    // Slint's test API may give several handles for one element; the row's own answers its place. A row is named by its
    // name first, then its kind and its other cells (Table 2 of the component QA; the whole name is checked in
    // `table_tree_headless.rs`), so it is found by the start of its name.
    let row = |name: &str| {
        let start = format!("{name}, ");
        ElementQuery::from_root(&harness)
            .match_accessible_role(AccessibleRole::ListItem)
            .match_predicate(move |item| {
                item.accessible_item_index().is_some()
                    && item
                        .accessible_label()
                        .is_some_and(|label| label.starts_with(&start))
            })
            .find_first()
            .unwrap_or_else(|| panic!("a list item named {name}"))
    };
    let third = row("file-00000002.dat");
    assert_eq!(
        (
            third.accessible_item_index(),
            third.accessible_item_count(),
            third.accessible_item_selected()
        ),
        (Some(2), Some(ROWS as usize), Some(true)),
        "the clicked row: its place, the row count, selected"
    );
    assert_eq!(
        row("file-00000003.dat").accessible_item_selected(),
        Some(false),
        "the next row is not selected"
    );
}
