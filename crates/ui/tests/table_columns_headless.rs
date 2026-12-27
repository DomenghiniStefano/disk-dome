//! The Table's header off screen (`crates/dome-ui/ui/components/table/table.slint`): on the test window
//! `KitTableHarness` with the columns the Rust state gives (`src/table_columns.rs`). A grip drag resizes a column and
//! never below its minimum; Tab from the rows reaches the header, ← → move the frame, Ctrl+← → moves a column (Name
//! stays first), Shift+← → resizes it by 8 px, Enter sorts, Shift+F10 opens «Columns…» and Esc closes it; a header drag
//! moves a column and Esc cancels it; a header drag cannot move Name; the columns wider than the table scroll sideways;
//! a column's kind (or its own `min-width`) sets how narrow it goes and how its first click sorts; a grip's double
//! click and «Fit the column widths» fit columns to their content in view, and a column with an action's id is ticked
//! like any other; the header's keys scroll the column they
//! reach into view; every cell says its tooltip on hover.

#![cfg(feature = "kit")]

mod support;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use diskdome_ui::generated::{
    InkTone, KitColumns, KitTableHarness, MenuEntry, MenuEntryKind, TableCell, TableColumn,
    TableColumnKind, TableRow, TableSortDirection,
};
use diskdome_ui::kit_table::FakeRows;
use diskdome_ui::kit_table::flat_row;
use diskdome_ui::table_cells;
use diskdome_ui::table_columns::{harness_columns, section_columns};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{bubble, description, named};
use dome_ui_headless::waits::{PAST_FAST, PAST_TOOLTIP_DELAY};
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::platform::Key;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use support::table::{
    HEADER, HEIGHT, INSET, ROW, WIDTH, over_fake_rows, show, window_chords_go_on,
};

const ROWS: u32 = 1000;
/// The middle of the header, and the row drawn first under it.
const HEADER_Y: f32 = INSET + HEADER / 2.0;
const FIRST_ROW_Y: f32 = INSET + HEADER + ROW / 2.0;
/// `crates/dome-ui/ui/components/table/table.slint`: a grip is a 6 px handle on the right edge; a press 3 px inside the
/// edge is on it.
const GRIP_INSET: f32 = 3.0;
/// `crates/dome-ui/ui/components/table/table.slint`: numbers never narrower than 72.
const NUMBER_MIN: f32 = 72.0;
/// `crates/dome-ui/ui/components/table/table.slint`: Shift+← and Shift+→ move a column by 8 px.
const KEY_STEP: f32 = 8.0;
/// The Name's width at the start (§ 4.9, the File list): the room less Size and Files.
const NAME: f32 = 300.0;
/// The room the harness's three columns have (Name 300, Size 100, Files 80), and Files' width.
const ROOM: f32 = 480.0;
const COUNT: f32 = 80.0;
/// § 4.9: the Name's minimum in the File list, and a table width that leaves the columns less than they need.
const NAME_MIN: f32 = 160.0;
const NARROW: f32 = 300.0;
/// `crates/dome-ui/ui/components/table/table.slint`: counts never narrower than 48 (the column declares it), dates 88;
/// a percent 116 (its 56 px bar, the 4 px gap, the 44 px slot of «100,0 %» and the 6 px cell padding on each side),
/// flags take a text's 72, which is a number's.
const COUNT_MIN: f32 = 48.0;
const DATE_MIN: f32 = 88.0;
const PERCENT_MIN: f32 = 116.0;
/// A table wide enough for the five columns of the last part, none scrolled.
const KINDS_TABLE: f32 = 800.0;
/// `crates/dome-ui/ui/components/table/table.slint`: the Columns… button is 22 px; the vertical scroll bar 10.
const PICKER: f32 = 22.0;
const SCROLL_BAR: f32 = 10.0;
/// Where the test window's horizontal scroll bar is drawn: in its own 10 px band under the ten rows.
const TABLE_HEIGHT: f32 = HEADER + 10.0 * ROW;
const SCROLL_BAR_Y: f32 = INSET + TABLE_HEIGHT + 5.0;
/// How much of Size's header, from its left edge, stays bare: «↓ Size» (a 12 px arrow, its 4 px gap, the caption
/// title, the cell padding) takes under 50 px at its right end.
const BARE_HEADER: usize = 40;
/// Every drag as the real pointer sends it: ten moves with a frame after each; the grip drag moves 2 px at a time.
const DRAG_STEPS: u32 = 10;
const DRAG_STEP: f32 = 2.0;
/// The percent test's columns: a Name, and a percent at its default 120
/// (`crates/dome-ui/ui/components/table/table.slint`); § 4.2: the bar is 56 px.
const PERCENT_NAME: f32 = 200.0;
const PERCENT_WIDTH: f32 = 120.0;
const BAR_W: f32 = 56.0;
/// § 4.1, `crates/dome-ui/ui/components/table/table.slint`: a size's unit sits in a 24 px slot inside the 6 px cell
/// padding, 4 px after its number (pending design: a space in `body`).
const CELL_PAD: f32 = 6.0;
const UNIT_SLOT: f32 = 24.0;
const UNIT_GAP: f32 = 4.0;

/// The columns as the table draws them: the title and the width of each.
fn shape(harness: &KitTableHarness) -> Vec<(String, f32)> {
    harness
        .global::<KitColumns>()
        .get_columns()
        .iter()
        .map(|column| (column.title.to_string(), column.width))
        .collect()
}

fn titles(harness: &KitTableHarness) -> Vec<String> {
    shape(harness).into_iter().map(|(title, _)| title).collect()
}

fn width_of(harness: &KitTableHarness, title: &str) -> f32 {
    shape(harness)
        .into_iter()
        .find(|(name, _)| name == title)
        .map_or(-1.0, |(_, width)| width)
}

/// The test window over the fake rows, its columns wired to the Rust state, shown off screen.
fn open() -> (Headless, KitTableHarness) {
    let (mut headless, harness, _rows) = over_fake_rows(ROWS);
    show(&mut headless, &harness);
    (headless, harness)
}

/// Resize by the grip: Size's right edge is at 32 + 300 + 100; a drag 70 px left would take it to 30.
fn drag_size_past_its_minimum(headless: &mut Headless) {
    let grip = INSET + NAME + 100.0 - GRIP_INSET;
    headless.drag((grip, HEADER_Y), (grip - 70.0, HEADER_Y), DRAG_STEPS);
    headless.settle();
}

/// Size, at its minimum, widened by 10 px from its new edge.
fn widen_size_from_its_minimum(headless: &mut Headless, harness: &KitTableHarness) {
    let grip = INSET + width_of(harness, "Name") + NUMBER_MIN - GRIP_INSET;
    headless.drag((grip, HEADER_Y), (grip + 10.0, HEADER_Y), DRAG_STEPS);
    headless.settle();
}

/// The window after the two grip drags: Size 82 wide, the Name taking the rest.
fn open_resized() -> (Headless, KitTableHarness) {
    let (mut headless, harness) = open();
    drag_size_past_its_minimum(&mut headless);
    widen_size_from_its_minimum(&mut headless, &harness);
    (headless, harness)
}

/// Where the drags press Size. The Columns… button covers the header's right end (the last 22 px of the table), so the
/// presses stay in the left part of the columns.
fn size_press_x(harness: &KitTableHarness) -> f32 {
    INSET + width_of(harness, "Name") + 8.0
}

/// Size pressed and dragged 200 px right, past Files, without letting go; where the pointer is then.
fn sweep_size_past_files(headless: &mut Headless, harness: &KitTableHarness) -> f32 {
    let size_at = size_press_x(harness);
    headless.press(size_at, HEADER_Y);
    headless.settle();
    headless.sweep((size_at, HEADER_Y), (size_at + 200.0, HEADER_Y), DRAG_STEPS);
    headless.settle();
    size_at + 200.0
}

/// The window with Size dragged past Files: Name, Files, Size.
fn open_with_files_before_size() -> (Headless, KitTableHarness) {
    let (mut headless, harness) = open_resized();
    let to = sweep_size_past_files(&mut headless, &harness);
    headless.release(to, HEADER_Y);
    headless.settle();
    (headless, harness)
}

/// A drag that starts on the Name.
fn drag_the_name(headless: &mut Headless) {
    headless.drag(
        (INSET + 20.0, HEADER_Y),
        (INSET + 300.0, HEADER_Y),
        DRAG_STEPS,
    );
    headless.settle();
}

/// Tab from a clicked row to the header.
fn tab_to_the_header(headless: &mut Headless) {
    headless.click(INSET + 40.0, FIRST_ROW_Y);
    headless.settle();
    headless.press_key(Key::Tab);
    headless.settle();
}

/// The Columns… menu opened by the keys and closed again.
fn open_and_close_the_columns_menu_by_keys(headless: &mut Headless) {
    tab_to_the_header(headless);
    headless.press_key_with(Key::Shift, Key::F10);
    headless.settle();
    headless.press_key(Key::Escape);
    headless.settle();
}

/// A right click on a header opens «Columns…»; ↓ past the disabled Name to Files, Enter ticks it.
fn tick_files(headless: &mut Headless) {
    headless.right_click(INSET + 40.0, HEADER_Y);
    headless.settle();
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Return);
    headless.settle();
}

/// A click away from the menu.
fn click_outside(headless: &mut Headless) {
    headless.click(WIDTH as f32 - INSET, HEIGHT as f32 - INSET);
    headless.settle();
}

/// A table 300 wide leaves 278 for the columns: less than they need.
fn open_narrow() -> (Headless, KitTableHarness) {
    let (mut headless, harness) = open();
    harness.set_table_width(NARROW);
    headless.settle();
    (headless, harness)
}

/// A table wide enough for the five columns of the kinds, none scrolled.
fn open_wide() -> (Headless, KitTableHarness) {
    let (mut headless, harness) = open();
    harness.set_table_width(KINDS_TABLE);
    headless.settle();
    (headless, harness)
}

/// The middle of the Columns… button in a table `KINDS_TABLE` wide.
const PICKER_BUTTON: (f32, f32) = (INSET + KINDS_TABLE - PICKER / 2.0, INSET + PICKER / 2.0);

/// The button's corner of the header, and the corner's own colour.
fn picker_corner(headless: &Headless) -> ((usize, usize), [u8; 4]) {
    let corner = (
        (PICKER_BUTTON.0 - PICKER / 2.0) as usize,
        (INSET + 2.0) as usize,
    );
    (corner, headless.pixel(corner.0, corner.1))
}

/// The button's icon is the only ink in the right part of its corner of the header, read against the corner's own
/// colour; the first 8 px of the corner are where the last header's text ends when the button is off.
fn picker_icon_drawn(headless: &Headless, corner: (usize, usize), ground: [u8; 4]) -> bool {
    headless
        .ink_columns(
            corner.0 + 8..corner.0 + PICKER as usize,
            corner.1..corner.1 + PICKER as usize - 4,
            ground,
        )
        .is_some()
}

/// The wide table with `column-picker` turned off.
fn open_without_picker() -> (Headless, KitTableHarness) {
    let (mut headless, harness) = open_wide();
    harness.set_column_picker(false);
    headless.settle();
    (headless, harness)
}

/// The widths of the columns of `open_with_five_kinds`.
const FIVE_WIDTHS: [f32; 5] = [200.0, 80.0, 128.0, 100.0, 140.0];

/// The wide table with the columns the test gives: a count that declares its own 48, a date, flags and a percent.
fn open_with_five_kinds() -> (Headless, KitTableHarness) {
    let (mut headless, harness) = open_wide();
    let column = |title: &str, width: f32, kind, min_width| TableColumn {
        title: title.into(),
        width,
        kind,
        min_width,
        inline_actions: 0,
    };
    let widths = FIVE_WIDTHS;
    harness
        .global::<KitColumns>()
        .set_columns(ModelRc::new(VecModel::from(vec![
            column("Name", widths[0], TableColumnKind::Text, NAME_MIN),
            column("Count", widths[1], TableColumnKind::Number, COUNT_MIN),
            column("Date", widths[2], TableColumnKind::Date, 0.0),
            column("Flags", widths[3], TableColumnKind::Flags, 0.0),
            column("Share", widths[4], TableColumnKind::Percent, 0.0),
        ])));
    harness
        .global::<KitColumns>()
        .set_columns_width(widths.iter().sum());
    headless.settle();
    (headless, harness)
}

/// The middle of the header of column `column` of `FIVE_WIDTHS`.
fn five_middle(column: usize) -> f32 {
    INSET + FIVE_WIDTHS[..column].iter().sum::<f32>() + FIVE_WIDTHS[column] / 2.0
}

/// The columns as Rust gave them: Name 300, Size 100, Files 80 (§ 4.9 defaults).
#[test]
fn the_columns_start_at_their_default_widths() {
    let (_headless, harness) = open();
    assert_eq!(
        shape(&harness),
        [
            ("Name".to_owned(), NAME),
            ("Size".to_owned(), 100.0),
            ("Files".to_owned(), 80.0),
        ]
    );
}

/// It stops at its minimum of 72 (`crates/dome-ui/ui/components/table/table.slint`).
#[test]
fn a_grip_drag_stops_a_number_column_at_its_minimum() {
    let (mut headless, harness) = open();
    drag_size_past_its_minimum(&mut headless);
    assert_eq!(
        width_of(&harness, "Size"),
        NUMBER_MIN,
        "a number column stops at 72"
    );
    assert_eq!(
        width_of(&harness, "Name"),
        ROOM - NUMBER_MIN - COUNT,
        "Name, the stretch column, takes what Size gave up"
    );
}

#[test]
fn a_grip_follows_the_pointer_from_its_columns_new_edge() {
    let (mut headless, harness) = open();
    drag_size_past_its_minimum(&mut headless);
    widen_size_from_its_minimum(&mut headless, &harness);
    assert_eq!(
        width_of(&harness, "Size"),
        NUMBER_MIN + 10.0,
        "the grip follows the pointer"
    );
}

/// Keys (`crates/dome-ui/ui/components/table/table.slint`): Tab from the rows reaches the header; ← → move the frame.
#[test]
fn tab_reaches_the_header_and_the_arrows_move_along_it() {
    let (mut headless, harness) = open();
    headless.click(INSET + 40.0, FIRST_ROW_Y);
    headless.settle();
    assert_eq!(
        harness.get_header_cursor(),
        -1,
        "a click on a row leaves the header"
    );
    headless.press_key(Key::Tab);
    headless.settle();
    assert_eq!(
        harness.get_header_cursor(),
        0,
        "Tab from the rows reaches the header"
    );
    headless.press_key(Key::RightArrow);
    headless.settle();
    assert_eq!(harness.get_header_cursor(), 1, "→ moves to the next column");
}

#[test]
fn shift_arrows_resize_the_headers_column_by_8_px() {
    let (mut headless, harness) = open();
    header_keys_on_size(&mut headless);
    // Shift+→ widens Size by 8 px, Shift+← takes them back.
    let before = width_of(&harness, "Size");
    headless.press_key_with(Key::Shift, Key::RightArrow);
    headless.settle();
    assert_eq!(
        width_of(&harness, "Size"),
        before + KEY_STEP,
        "Shift+→ widens by 8 px"
    );
    headless.press_key_with(Key::Shift, Key::LeftArrow);
    headless.settle();
    assert_eq!(
        width_of(&harness, "Size"),
        before,
        "Shift+← narrows by 8 px"
    );
}

/// Ctrl+→ moves Size after Files, and the frame follows it; Ctrl+← brings it back.
#[test]
fn ctrl_arrows_move_the_headers_column_and_the_frame_follows() {
    let (mut headless, harness) = open();
    header_keys_on_size(&mut headless);
    headless.press_key_with(Key::Control, Key::RightArrow);
    headless.settle();
    assert_eq!(
        titles(&harness),
        ["Name", "Files", "Size"],
        "Ctrl+→ moves the column right"
    );
    assert_eq!(
        harness.get_header_cursor(),
        2,
        "the frame follows the column"
    );
    headless.press_key_with(Key::Control, Key::LeftArrow);
    headless.settle();
    assert_eq!(
        titles(&harness),
        ["Name", "Size", "Files"],
        "Ctrl+← moves it back"
    );
    assert_eq!(harness.get_header_cursor(), 1);
}

/// Size is sorted largest first to begin with, so Enter reverses it.
#[test]
fn enter_and_space_sort_the_headers_column() {
    let (mut headless, harness) = open();
    header_keys_on_size(&mut headless);
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(
        harness.get_sorted_column(),
        1,
        "Enter sorts the header's column"
    );
    assert_eq!(
        harness.get_sorted_direction(),
        TableSortDirection::Ascending,
        "a second sort reverses it"
    );
    // Space sorts too: with Size sorted smallest first, it asks for largest first.
    harness.set_sort_direction(TableSortDirection::Ascending);
    headless.settle();
    headless.press_key(Key::Space);
    headless.settle();
    assert_eq!(
        harness.get_sorted_direction(),
        TableSortDirection::Descending,
        "Space sorts the header's column too"
    );
}

#[test]
fn escape_leaves_the_header_for_the_rows() {
    let (mut headless, harness) = open();
    header_keys_on_size(&mut headless);
    headless.press_key(Key::Escape);
    headless.settle();
    assert_eq!(
        harness.get_header_cursor(),
        -1,
        "Esc leaves the header for the rows"
    );
}

#[test]
fn a_header_dragged_past_the_others_lands_after_them() {
    let (mut headless, harness) = open_resized();
    let size_at = size_press_x(&harness);
    headless.press(size_at, HEADER_Y);
    headless.settle();
    assert_eq!(harness.get_pressed_index(), 1, "the press lands on Size");
    headless.sweep((size_at, HEADER_Y), (size_at + 200.0, HEADER_Y), DRAG_STEPS);
    headless.settle();
    assert_eq!(
        harness.get_dragged_from(),
        1,
        "a move past 4 px starts the drag"
    );
    assert_eq!(
        harness.get_dropped_slot(),
        3,
        "dropped past Files: the slot after Files"
    );
    headless.release(size_at + 200.0, HEADER_Y);
    headless.settle();
    assert_eq!(
        titles(&harness),
        ["Name", "Files", "Size"],
        "a header dragged past the others lands after them"
    );
}

/// The copy following the pointer is drawn only: a screen reader still finds one Size header, not two.
#[test]
fn a_dragged_columns_copy_is_no_second_button() {
    let (mut headless, harness) = open_resized();
    sweep_size_past_files(&mut headless, &harness);
    assert_eq!(
        named(&harness, "Size", AccessibleRole::Button).len(),
        1,
        "the dragged column's copy is no second button"
    );
}

#[test]
fn a_header_drag_cannot_move_the_name() {
    let (mut headless, harness) = open_with_files_before_size();
    drag_the_name(&mut headless);
    assert_eq!(titles(&harness)[0], "Name", "Name stays first");
}

/// Files (now right after Name) is dragged and Esc is pressed before the release: the column stays where it was.
#[test]
fn escape_cancels_a_header_drag() {
    let (mut headless, harness) = open_with_files_before_size();
    drag_the_name(&mut headless);
    let files_at = INSET + width_of(&harness, "Name") + 8.0;
    headless.press(files_at, HEADER_Y);
    headless.sweep(
        (files_at, HEADER_Y),
        (files_at - 150.0, HEADER_Y),
        DRAG_STEPS,
    );
    headless.press_key(Key::Escape);
    // After Esc the pointer goes past Size: a drag that went on would land Files after it.
    headless.sweep(
        (files_at - 150.0, HEADER_Y),
        (files_at + 250.0, HEADER_Y),
        DRAG_STEPS,
    );
    headless.release(files_at + 250.0, HEADER_Y);
    headless.settle();
    assert_eq!(
        titles(&harness),
        ["Name", "Files", "Size"],
        "Esc cancels the drag: the column does not move"
    );
}

/// Windows' rule, as a header drag and the Splitter: Esc during a grip's drag puts the column back as wide as the press
/// found it, and the pointer's later moves resize nothing.
#[test]
fn escape_cancels_a_grip_resize() {
    let (mut headless, harness) = open();
    let grip = INSET + NAME + 100.0 - GRIP_INSET;
    headless.press(grip, HEADER_Y);
    headless.sweep((grip, HEADER_Y), (grip - 20.0, HEADER_Y), DRAG_STEPS);
    assert_eq!(
        width_of(&harness, "Size"),
        80.0,
        "the grip resizes as it moves"
    );
    headless.press_key(Key::Escape);
    headless.sweep((grip - 20.0, HEADER_Y), (grip + 30.0, HEADER_Y), DRAG_STEPS);
    headless.release(grip + 30.0, HEADER_Y);
    headless.settle();
    assert_eq!(
        width_of(&harness, "Size"),
        100.0,
        "Esc puts the column back, and it stays"
    );
}

/// § 6.2: the window's own chords go on from the header to the window, which takes each: the keys stay on Size, and
/// no column moves, resizes or sorts.
#[test]
fn the_windows_chords_go_on_from_the_header() {
    let (mut headless, harness) = open();
    header_keys_on_size(&mut headless);
    let before = shape(&harness);
    window_chords_go_on(&mut headless, &harness);
    assert_eq!(harness.get_header_cursor(), 1, "the keys stay on Size");
    assert_eq!(shape(&harness), before, "no column moved or resized");
    assert_eq!(harness.get_sorted_column(), -1, "Alt+Enter sorts nothing");
}

/// Shift+Tab arrives as `Backtab` from some platforms (`FocusKeys`): from the header it leaves the header as Tab does,
/// so the next focus on the table lands on the rows.
#[test]
fn backtab_leaves_the_header() {
    let (mut headless, harness) = open();
    tab_to_the_header(&mut headless);
    headless.key(Key::Backtab);
    assert_eq!(harness.get_header_cursor(), -1, "Backtab leaves the header");
}

#[test]
fn shift_f10_on_the_header_opens_the_columns_menu_and_escape_closes_it() {
    let (mut headless, harness) = open();
    tab_to_the_header(&mut headless);
    headless.press_key_with(Key::Shift, Key::F10);
    headless.settle();
    assert!(
        harness.get_columns_menu_open(),
        "Shift+F10 on the header opens «Columns…»"
    );
    headless.press_key(Key::Escape);
    headless.settle();
    assert!(!harness.get_columns_menu_open(), "Esc closes «Columns…»");
}

#[test]
fn the_menu_key_on_the_header_opens_the_columns_menu() {
    let (mut headless, harness) = open();
    open_and_close_the_columns_menu_by_keys(&mut headless);
    headless.press_key(Key::Menu);
    headless.settle();
    assert!(
        harness.get_columns_menu_open(),
        "the Menu key on the header opens «Columns…»"
    );
}

/// A right click on a header opens the menu; a tick on a column hides it and the menu stays open.
#[test]
fn ticking_a_column_hides_it_and_the_menu_stays_open() {
    let (mut headless, harness) = open_with_files_before_size();
    tick_files(&mut headless);
    assert_eq!(titles(&harness), ["Name", "Size"], "the tick hides Files");
    assert!(
        harness.get_columns_menu_open(),
        "«Columns…» stays open while columns are ticked"
    );
}

#[test]
fn a_click_outside_closes_the_columns_menu() {
    let (mut headless, harness) = open_with_files_before_size();
    tick_files(&mut headless);
    click_outside(&mut headless);
    assert!(
        !harness.get_columns_menu_open(),
        "a click outside closes «Columns…»"
    );
}

/// Files, hidden while it was before Size, comes back at the right end.
#[test]
fn a_column_ticked_again_comes_back_at_the_right_end() {
    let (mut headless, harness) = open_with_files_before_size();
    tick_files(&mut headless);
    click_outside(&mut headless);
    headless.wait(PAST_FAST);
    tick_files(&mut headless);
    headless.press_key(Key::Escape);
    headless.settle();
    headless.wait(PAST_FAST);
    assert_eq!(titles(&harness), ["Name", "Size", "Files"]);
}

/// Name is down to its 160 and the columns are 340 wide in the 278 the table leaves them.
#[test]
fn the_name_shrinks_first_in_a_narrow_table() {
    let (_headless, harness) = open_narrow();
    assert_eq!(width_of(&harness, "Name"), NAME_MIN, "Name shrinks first");
}

/// The table scrolls sideways; the bar's thumb moves it.
#[test]
fn the_columns_scroll_sideways_by_the_bars_thumb() {
    let (mut headless, harness) = open_narrow();
    headless.click(INSET + 40.0, FIRST_ROW_Y);
    headless.settle();
    assert_eq!(harness.get_scroll_x(), 0.0, "the table starts at the left");
    headless.drag(
        (INSET + 60.0, SCROLL_BAR_Y),
        (INSET + 160.0, SCROLL_BAR_Y),
        DRAG_STEPS,
    );
    headless.settle();
    assert!(
        harness.get_scroll_x() > 0.0,
        "the columns scroll sideways when the table is narrower than them"
    );
}

/// `column-picker` (on in the test window, as in DiskDome): the columns keep 22 px at the right end for the button.
#[test]
fn the_columns_button_is_drawn_and_keeps_its_room() {
    let (headless, harness) = open_wide();
    let (corner, ground) = picker_corner(&headless);
    assert!(
        picker_icon_drawn(&headless, corner, ground),
        "the picker's button is drawn"
    );
    assert_eq!(harness.get_room(), KINDS_TABLE - PICKER);
}

#[test]
fn a_click_on_the_columns_button_opens_the_menu() {
    let (mut headless, harness) = open_wide();
    headless.click(PICKER_BUTTON.0, PICKER_BUTTON.1);
    headless.settle();
    assert!(
        harness.get_columns_menu_open(),
        "the button opens «Columns…»"
    );
}

/// The wide table, turned off.
fn open_disabled() -> (Headless, KitTableHarness) {
    let (mut headless, harness) = open_wide();
    harness.set_table_enabled(false);
    headless.settle();
    (headless, harness)
}

/// Table 1 of the component QA, round 2: the faded table's own button is off with it.
#[test]
fn a_disabled_tables_columns_button_opens_no_menu() {
    let (mut headless, harness) = open_disabled();
    headless.click(PICKER_BUTTON.0, PICKER_BUTTON.1);
    headless.settle();
    assert!(
        !harness.get_columns_menu_open(),
        "a disabled table opens no «Columns…»"
    );
}

/// Nor is it a Tab stop: with the table off, a Tab from the stop before the table (the test window's `elsewhere`) comes
/// back round to it; one that reached the button would show its tooltip, as a keyboard focus does.
#[test]
fn a_disabled_tables_columns_button_is_no_tab_stop() {
    let (mut headless, harness) = open_disabled();
    harness.invoke_blur();
    headless.settle();
    headless.key(Key::Tab);
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert_eq!(bubble(&harness), None, "the Tab finds no stop");
}

/// Off: the columns have the whole width less the vertical bar's 10 px while the rows overflow.
#[test]
fn without_the_picker_the_columns_stop_at_the_vertical_bar() {
    let (_headless, harness) = open_without_picker();
    assert_eq!(harness.get_room(), KINDS_TABLE - SCROLL_BAR);
}

#[test]
fn without_the_picker_no_button_is_drawn() {
    let (mut headless, harness) = open_wide();
    let (corner, ground) = picker_corner(&headless);
    // The button is used once, so the pointer is over its corner when it goes.
    headless.click(PICKER_BUTTON.0, PICKER_BUTTON.1);
    headless.settle();
    headless.press_key(Key::Escape);
    headless.settle();
    headless.wait(PAST_FAST);
    harness.set_column_picker(false);
    headless.settle();
    // The pointer leaves the corner, or the header cell it was over would be lit there.
    headless.hover(INSET + 40.0, FIRST_ROW_Y);
    headless.settle();
    assert!(
        !picker_icon_drawn(&headless, corner, ground),
        "no button without the picker"
    );
}

#[test]
fn without_the_picker_a_right_click_on_a_header_opens_no_menu() {
    let (mut headless, harness) = open_without_picker();
    headless.right_click(INSET + 40.0, HEADER_Y);
    headless.settle();
    assert!(
        !harness.get_columns_menu_open(),
        "without the picker a right click on a header opens no menu"
    );
}

#[test]
fn without_the_picker_shift_f10_on_a_header_opens_no_menu() {
    let (mut headless, harness) = open_without_picker();
    headless.click(INSET + 40.0, FIRST_ROW_Y);
    headless.press_key(Key::Tab);
    headless.press_key_with(Key::Shift, Key::F10);
    headless.settle();
    assert_eq!(harness.get_header_cursor(), 0, "the keys are on the header");
    assert!(
        !harness.get_columns_menu_open(),
        "without the picker Shift+F10 on a header opens no menu"
    );
}

/// And all of it when the rows fit.
#[test]
fn without_the_picker_rows_that_fit_leave_the_columns_the_whole_width() {
    let (mut headless, harness) = open_without_picker();
    harness.set_rows(ModelRc::from(FakeRows::new(3, &section_columns())));
    headless.settle();
    assert_eq!(
        harness.get_room(),
        KINDS_TABLE,
        "no band when nothing needs one"
    );
}

/// What a column's kind decides (`crates/dome-ui/ui/components/table/table.slint`), on columns the test gives: a grip
/// dragged far to the left stops at the kind's minimum, or at the column's own.
#[test]
fn a_grip_drag_stops_each_kind_at_its_minimum() {
    let (mut headless, harness) = open_with_five_kinds();
    let widths = FIVE_WIDTHS;
    let asked = Rc::new(Cell::new((-1, 0.0)));
    let recorder = asked.clone();
    harness
        .global::<KitColumns>()
        .on_column_resized(move |column, width| recorder.set((column, width)));
    headless.settle();
    for (column, minimum) in [
        (1, COUNT_MIN),
        (2, DATE_MIN),
        (3, NUMBER_MIN),
        (4, PERCENT_MIN),
    ] {
        let edge = INSET + widths[..=column].iter().sum::<f32>() - GRIP_INSET;
        headless.drag((edge, HEADER_Y), (edge - 150.0, HEADER_Y), DRAG_STEPS);
        headless.settle();
        assert_eq!(
            asked.get(),
            (i32::try_from(column).expect("a small index"), minimum),
            "column {column} stops at its minimum"
        );
    }
}

/// A date sorts the way a number goes, largest first.
#[test]
fn a_first_click_on_a_date_header_sorts_newest_first() {
    let (mut headless, harness) = open_with_five_kinds();
    headless.click(five_middle(2), HEADER_Y);
    headless.settle();
    assert_eq!(harness.get_sorted_column(), 2);
    assert_eq!(
        harness.get_sorted_direction(),
        TableSortDirection::Descending,
        "a date sorts newest first"
    );
}

#[test]
fn a_click_on_a_flags_header_asks_for_no_sort() {
    let (mut headless, harness) = open_with_five_kinds();
    // A date sorted first: the sort asked for stays there.
    headless.click(five_middle(2), HEADER_Y);
    headless.settle();
    headless.click(five_middle(3), HEADER_Y);
    headless.settle();
    assert_eq!(
        harness.get_sorted_column(),
        2,
        "a flags column asks for no sort"
    );
}

// The header rows between its top and its bottom line, where titles and arrows are drawn.
fn header_rows() -> std::ops::Range<usize> {
    (INSET + 2.0) as usize..(INSET + HEADER - 2.0) as usize
}

/// Card 91: the Name is pinned, so the scrolling part of the header draws no Name of its own. Size is a figure column:
/// its arrow and title sit at its right end (§ 4.3), so the left part of its header is bare, sorted on Size or on Name.
#[test]
fn the_scrolling_header_draws_no_name_of_its_own() {
    let (mut headless, harness) = open();
    let size_left = (INSET + NAME) as usize;
    // Past the 1 px edge line, and well left of where «↓ Size» starts in a 100 px column.
    let bare = size_left + 2..size_left + BARE_HEADER;
    for (column, direction) in [
        (1, TableSortDirection::Descending),
        (0, TableSortDirection::Ascending),
    ] {
        harness.set_sort_column(column);
        harness.set_sort_direction(direction);
        headless.settle();
        let ground = headless.pixel(size_left + 2, (INSET + 1.0) as usize);
        assert_eq!(
            headless.ink_columns(bare.clone(), header_rows(), ground),
            None,
            "nothing is drawn at the start of Size's header, sorted on column {column}"
        );
    }
}

/// `crates/dome-ui/ui/components/table/table.slint`: the grip follows the pointer for the whole drag. The real pointer
/// sends a move every pixel or two, with a frame between them; the column answers each one.
#[test]
fn a_grip_drag_follows_the_pointer_move_after_move() {
    let (mut headless, harness) = open();
    let grip = INSET + NAME + 100.0 - GRIP_INSET;
    let to = grip + DRAG_STEPS as f32 * DRAG_STEP;
    headless.drag((grip, HEADER_Y), (to, HEADER_Y), DRAG_STEPS);
    headless.settle();
    assert_eq!(
        width_of(&harness, "Size"),
        100.0 + DRAG_STEPS as f32 * DRAG_STEP,
        "every move widens Size, not only the first"
    );
}

/// Presses at `x` on the header, moves `by` in ten steps with a frame between them, and lets go.
fn header_drag(headless: &mut Headless, x: f32, by: f32) {
    headless.press(x, HEADER_Y);
    for step in 1..=DRAG_STEPS {
        headless.hover(x + by * step as f32 / DRAG_STEPS as f32, HEADER_Y);
        headless.frame();
    }
    headless.release(x + by, HEADER_Y);
    headless.settle();
}

/// The Tab stop of the header from the rows, on Size: the keys of `crates/dome-ui/ui/components/table/table.slint` act
/// on it.
fn header_keys_on_size(headless: &mut Headless) {
    headless.click(INSET + 40.0, FIRST_ROW_Y);
    headless.press_key(Key::Tab);
    headless.press_key(Key::RightArrow);
    headless.settle();
}

/// The grip's drag every feature test makes: ten moves of 2 px to the right.
fn widen_size_by_its_grip(headless: &mut Headless) {
    let grip = INSET + NAME + 100.0 - GRIP_INSET;
    header_drag(headless, grip, DRAG_STEPS as f32 * DRAG_STEP);
}

/// Card 94, point 1: a table can turn off column resize, column reorder and header sort, each on its own; on by
/// default. Off, the grip and Shift+→ resize nothing; on again, the grip resizes.
#[test]
fn column_resize_turns_off_and_on() {
    let (mut headless, harness) = open();
    let shape_before = shape(&harness);

    harness.set_column_resize(false);
    headless.settle();
    widen_size_by_its_grip(&mut headless);
    header_keys_on_size(&mut headless);
    headless.press_key_with(Key::Shift, Key::RightArrow);
    headless.press_key(Key::Escape);
    headless.settle();
    assert_eq!(
        shape(&harness),
        shape_before,
        "resize off: no grip, no Shift+→"
    );
    harness.set_column_resize(true);
    headless.settle();
    widen_size_by_its_grip(&mut headless);
    assert_eq!(
        width_of(&harness, "Size"),
        100.0 + DRAG_STEPS as f32 * DRAG_STEP,
        "resize on: the grip resizes"
    );
}

/// Off, a header drag and Ctrl+→ move nothing (and show no dragged column); on again, the drag moves.
#[test]
fn column_reorder_turns_off_and_on() {
    let (mut headless, harness) = open();
    widen_size_by_its_grip(&mut headless);
    let size_middle = INSET + NAME + 50.0;

    // Size dragged past Files: off, no dragged column shows and nothing moves, and the drag is no click either.
    harness.set_column_reorder(false);
    headless.settle();
    headless.press(size_middle, HEADER_Y);
    for step in 1..=DRAG_STEPS {
        headless.hover(
            size_middle + step as f32 * 2.0 * COUNT / DRAG_STEPS as f32,
            HEADER_Y,
        );
        headless.frame();
    }
    assert_eq!(
        harness.get_dragged_from(),
        -1,
        "reorder off: no dragged column"
    );
    headless.release(size_middle + 2.0 * COUNT, HEADER_Y);
    header_keys_on_size(&mut headless);
    headless.press_key_with(Key::Control, Key::RightArrow);
    headless.press_key(Key::Escape);
    headless.settle();
    assert_eq!(
        titles(&harness),
        ["Name", "Size", "Files"],
        "reorder off: no drag, no Ctrl+→"
    );
    assert_eq!(harness.get_sorted_column(), -1, "a drag is not a click");
    harness.set_column_reorder(true);
    headless.settle();
    header_drag(&mut headless, size_middle, 2.0 * COUNT);
    assert_eq!(
        titles(&harness),
        ["Name", "Files", "Size"],
        "reorder on: the drag moves Size"
    );
}

/// Off, a header click and Enter sort nothing and the header shows no hover; on again, each works.
#[test]
fn header_sort_turns_off_and_on() {
    let (mut headless, harness) = open();
    // Size widened and dragged after Files, as after the other two features.
    widen_size_by_its_grip(&mut headless);
    header_drag(&mut headless, INSET + NAME + 50.0, 2.0 * COUNT);

    // Files is now second, after Name: its header from 332 to 412, bare on its left, where the hover fill shows.
    let files_middle = INSET + NAME + COUNT / 2.0;
    let fill_spot = ((INSET + NAME) as usize + 4, (INSET + 2.0) as usize);
    harness.set_column_sort(false);
    headless.settle();
    headless.hover(INSET / 2.0, INSET / 2.0);
    headless.settle();
    let bare = headless.pixel(fill_spot.0, fill_spot.1);
    headless.hover(files_middle, HEADER_Y);
    headless.settle();
    assert_eq!(
        headless.pixel(fill_spot.0, fill_spot.1),
        bare,
        "sort off: no hover fill"
    );
    let files_buttons =
        |harness: &KitTableHarness| named(harness, "Files", AccessibleRole::Button).len();
    assert_eq!(
        files_buttons(&harness),
        0,
        "sort off: a screen reader hears the title, not a button"
    );
    headless.click(files_middle, HEADER_Y);
    header_keys_on_size(&mut headless);
    headless.press_key(Key::Return);
    headless.press_key(Key::Escape);
    headless.settle();
    assert_eq!(
        harness.get_sorted_column(),
        -1,
        "sort off: no click, no Enter"
    );
    harness.set_column_sort(true);
    headless.settle();
    headless.hover(files_middle, HEADER_Y);
    headless.settle();
    assert_ne!(
        headless.pixel(fill_spot.0, fill_spot.1),
        bare,
        "sort on: the hover fill"
    );
    assert_eq!(
        files_buttons(&harness),
        1,
        "sort on: the header is a button"
    );
    headless.click(files_middle, HEADER_Y);
    headless.settle();
    assert_eq!(harness.get_sorted_column(), 1, "sort on: the click sorts");
}

// § 4.1: a size reads «1.40 GB», a space between the number and its unit, also where the unit sits in its 24 px slot:
/// the number's ink ends more than the 4 px gap (`table-unit-gap`) before the unit's starts, in every row in view.
#[test]
fn a_size_keeps_a_space_before_its_unit() {
    let (headless, _harness) = open();
    // Size's right edge less its 6 px padding is where the slot ends; the slot starts 24 px before.
    let slot = (INSET + NAME + 100.0 - CELL_PAD - UNIT_SLOT) as usize;
    let left = (INSET + NAME) as usize;
    let right = (INSET + NAME + 100.0) as usize;
    for row in 0..10 {
        let top = (INSET + HEADER + row as f32 * ROW) as usize + 1;
        let lines = top..top + ROW as usize - 2;
        let ground = headless.pixel(left + 1, top + 1);
        let number = headless.ink_columns(left..slot, lines.clone(), ground);
        let unit = headless.ink_columns(slot..right, lines, ground);
        let (Some((_, number_end)), Some((unit_start, _))) = (number, unit) else {
            panic!("row {row} has a number and a unit");
        };
        assert!(
            unit_start - number_end > UNIT_GAP as usize,
            "row {row}: the number ends at {number_end}, its unit starts at {unit_start}"
        );
    }
}

/// `crates/dome-ui/ui/components/table/table.slint`: without the Columns… button the columns keep the vertical bar's 10
/// px whenever it shows, also when it shows only because the sideways bar's band took its height from the rows. Ten
/// rows fill the table's ten-row height exactly; at 300 wide the columns overflow, the band leaves the rows nine rows'
/// height, so they overflow too.
#[test]
fn the_columns_stop_at_the_vertical_bar_the_sideways_band_brings() {
    let (mut headless, harness) = open();
    harness.set_column_picker(false);
    harness.set_page_above_band(false);
    let rows = |count| ModelRc::from(FakeRows::new(count, &harness_columns()));
    harness.set_rows(rows(10));
    headless.settle();
    assert!(!harness.get_scrolls_sideways());
    assert_eq!(harness.get_page_rows(), 10, "ten rows fit: no vertical bar");
    assert_eq!(
        harness.get_room(),
        ROOM + PICKER,
        "no band at the right end"
    );

    harness.set_table_width(NARROW);
    headless.settle();
    assert!(harness.get_scrolls_sideways());
    assert_eq!(
        harness.get_page_rows(),
        9,
        "the band leaves nine rows: the vertical bar shows"
    );
    assert_eq!(
        harness.get_room(),
        NARROW - SCROLL_BAR,
        "the columns stop short of the vertical bar"
    );

    harness.set_rows(rows(9));
    headless.settle();
    assert_eq!(
        harness.get_room(),
        NARROW,
        "nine rows fit above the band: no vertical bar, no band at the right end"
    );
}

/// A cell of `text`, with the `unit` of a size and the `share` of a percent.
fn cell(text: &str, unit: &str, share: f32) -> TableCell {
    TableCell {
        unit: SharedString::from(unit),
        share,
        ..table_cells::cell(text.to_owned(), InkTone::Normal)
    }
}

/// A row whose Name is followed by one percent cell (§ 4.2).
fn percent_row(text: &str, share: f32) -> TableRow {
    file_row("file.dat", vec![cell(text, "", share)])
}

/// A file row: its `name`, then these cells.
fn file_row(name: &str, after_name: Vec<TableCell>) -> TableRow {
    let mut cells = vec![cell(name, "", 0.0)];
    cells.extend(after_name);
    flat_row(ModelRc::new(VecModel::from(cells)), false)
}

/// How far, over the four channels, a pixel must be from the ground to be the bar: the track is a near shade of it.
const BAR_DISTANCE: u32 = 8;

/// § 4.2: the bar keeps its place and its 56 px in every row, whatever the width of its number; the numbers end on
/// the cell padding (`crates/dome-ui/ui/components/table/table.slint`, figures on the end).
#[test]
fn a_percent_bar_keeps_its_place_whatever_its_number() {
    let (mut headless, harness) = open();
    // The new room is answered by Rust with its own columns: let it come before the test gives its own.
    harness.set_table_width(KINDS_TABLE);
    headless.settle();
    let percents = [
        ("2.5%", 0.025),
        ("22.5%", 0.225),
        ("97.5%", 0.975),
        ("100%", 1.0),
    ];
    harness.set_rows(ModelRc::new(VecModel::from(
        percents
            .iter()
            .map(|&(text, share)| percent_row(text, share))
            .collect::<Vec<_>>(),
    )));
    let column = |title: &str, width: f32, kind| TableColumn {
        title: title.into(),
        width,
        kind,
        min_width: 0.0,
        inline_actions: 0,
    };
    harness
        .global::<KitColumns>()
        .set_columns(ModelRc::new(VecModel::from(vec![
            column("Name", PERCENT_NAME, TableColumnKind::Text),
            column("Share", PERCENT_WIDTH, TableColumnKind::Percent),
        ])));
    harness
        .global::<KitColumns>()
        .set_columns_width(PERCENT_NAME + PERCENT_WIDTH);
    headless.settle();

    let left = (INSET + PERCENT_NAME) as usize;
    let right = left + PERCENT_WIDTH as usize;
    let differs = |a: [u8; 4], b: [u8; 4]| {
        a.iter()
            .zip(b)
            .map(|(x, y)| u32::from(x.abs_diff(y)))
            .sum::<u32>()
            > BAR_DISTANCE
    };
    let mut bars = Vec::new();
    let mut ends = Vec::new();
    for slot in 0..percents.len() {
        let middle = (INSET + HEADER + slot as f32 * ROW + ROW / 2.0) as usize;
        let ground = headless.pixel(left + 1, middle);
        let start = (left..right)
            .find(|&x| differs(headless.pixel(x, middle), ground))
            .expect("a bar in the cell");
        let width = (start..right)
            .take_while(|&x| differs(headless.pixel(x, middle), ground))
            .count();
        bars.push((start, width));
        let top = middle - (ROW / 2.0) as usize + 1;
        ends.push(
            headless
                .ink_columns(start + width..right, top..top + ROW as usize - 2, ground)
                .map_or(0, |(_, last)| last),
        );
    }
    let expected = (bars[0].0, BAR_W as usize);
    for (slot, bar) in bars.iter().enumerate() {
        assert_eq!(
            *bar, expected,
            "the bar of {} starts where the others do and is 56 px",
            percents[slot].0
        );
    }
    for (slot, end) in ends.iter().enumerate() {
        assert!(
            end.abs_diff(ends[0]) <= 1,
            "the number {} ends where the others do",
            percents[slot].0
        );
    }
}

/// The fit test's names and Type cells, the widest second, and its Size cells, the widest number first.
const NAMES: [&str; 3] = [
    "notes.txt",
    "Quarterly report, final version, signed by everyone.pdf",
    "logo.png",
];
const TYPES: [&str; 3] = ["Text document", "Compressed (zipped) folder", "PNG image"];
const SIZES: [(&str, &str); 3] = [("1,234,567.89", "GB"), ("2.40", "MB"), ("310", "KB")];
/// The fit test's columns start wider than their content, so nothing is cut: Name, Type, Size. The Name starts at
/// 200 and is fitted last, from 400.
const FIT_WIDTHS: [f32; 3] = [200.0, 300.0, 260.0];
const WIDE_NAME: f32 = 400.0;
/// A Type title wider than every Type cell, though in the header's smaller `caption`.
const LONG_TITLE: &str = "The type of the file, as Windows names it";
/// How far a text's ink may sit inside the width it is laid out in: the side bearings of its first and last glyph.
const BEARING: usize = 2;
/// Lucide's arrows are drawn from 5 to 19 of their 24 px box: at the header's 12 px, 2.5 px in from its end.
const ARROW_INSET: usize = 3;

/// The fit test's three columns: Name (its own 160 minimum), Type and Size, at `widths`.
fn set_fit_columns(harness: &KitTableHarness, type_title: &str, widths: [f32; 3]) {
    let column = |title: &str, width, kind, min_width| TableColumn {
        title: title.into(),
        width,
        kind,
        min_width,
        inline_actions: 0,
    };
    harness
        .global::<KitColumns>()
        .set_columns(ModelRc::new(VecModel::from(vec![
            column("Name", widths[0], TableColumnKind::Text, NAME_MIN),
            column(type_title, widths[1], TableColumnKind::Text, 0.0),
            column("Size", widths[2], TableColumnKind::Size, 0.0),
        ])));
    harness
        .global::<KitColumns>()
        .set_columns_width(widths.iter().sum());
}

/// The first and last pixel columns with ink inside the cells from `left` to `right` (their edges left out), in the
/// rows in view or, with `rows` 0, in the header.
fn ink_between(headless: &Headless, left: f32, right: f32, rows: usize) -> Option<(usize, usize)> {
    let lines = |top: usize| top..top + ROW as usize - 2;
    let bands: Vec<std::ops::Range<usize>> = if rows == 0 {
        vec![header_rows()]
    } else {
        (0..rows)
            .map(|row| lines((INSET + HEADER + row as f32 * ROW) as usize + 1))
            .collect()
    };
    bands
        .into_iter()
        .filter_map(|band| {
            let ground = headless.pixel(left as usize + 1, band.start);
            headless.ink_columns(left as usize + 1..right as usize - 1, band, ground)
        })
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

/// The rows of the fit and tooltip tests: a Name, a Type and a Size.
fn set_name_type_size_rows(harness: &KitTableHarness) {
    harness.set_rows(ModelRc::new(VecModel::from(
        NAMES
            .iter()
            .zip(TYPES)
            .zip(SIZES)
            .map(|((name, kind), (size, unit))| {
                file_row(name, vec![cell(kind, "", 0.0), cell(size, unit, 0.0)])
            })
            .collect::<Vec<_>>(),
    )));
}

/// The resizes the table asked for.
type Asked = Rc<RefCell<Vec<(i32, f32)>>>;

/// The wide table over the fit's rows and columns, the resizes it asks for recorded.
fn open_fit() -> (Headless, KitTableHarness, Asked) {
    let (mut headless, harness) = open_wide();
    set_name_type_size_rows(&harness);
    let asked = Rc::new(RefCell::new(Vec::new()));
    let recorder = asked.clone();
    harness
        .global::<KitColumns>()
        .on_column_resized(move |column, width| recorder.borrow_mut().push((column, width)));
    set_fit_columns(&harness, "Type", FIT_WIDTHS);
    headless.settle();
    (headless, harness, asked)
}

/// The left edge of the Type column.
const TYPE_LEFT: f32 = INSET + FIT_WIDTHS[0];

/// A double click on the grip at `grip_x`, and the resizes it asked for.
fn grip_fit(headless: &mut Headless, asked: &Asked, grip_x: f32) -> Vec<(i32, f32)> {
    asked.borrow_mut().clear();
    headless.double_click(grip_x, HEADER_Y);
    headless.settle();
    asked.borrow().clone()
}

/// The fit columns at these widths, the pointer off the header.
fn show_fit_columns(
    headless: &mut Headless,
    harness: &KitTableHarness,
    type_title: &str,
    widths: [f32; 3],
) {
    set_fit_columns(harness, type_title, widths);
    headless.hover(INSET / 2.0, INSET / 2.0);
    headless.settle();
}

/// Type fitted by its grip and shown so; its width.
fn fit_type(headless: &mut Headless, harness: &KitTableHarness, asked: &Asked) -> f32 {
    let [name, wide_type, wide_size] = FIT_WIDTHS;
    let fitted = grip_fit(headless, asked, TYPE_LEFT + wide_type - GRIP_INSET);
    let [(1, type_width)] = fitted[..] else {
        panic!("one fit, of Type: {fitted:?}");
    };
    show_fit_columns(headless, harness, "Type", [name, type_width, wide_size]);
    type_width
}

/// Size fitted by its grip after Type and shown so; its width.
fn fit_size(
    headless: &mut Headless,
    harness: &KitTableHarness,
    asked: &Asked,
    type_width: f32,
) -> f32 {
    let [name, _, wide_size] = FIT_WIDTHS;
    let size_left = TYPE_LEFT + type_width;
    let fitted = grip_fit(headless, asked, size_left + wide_size - GRIP_INSET);
    let [(2, size_width)] = fitted[..] else {
        panic!("one fit, of Size: {fitted:?}");
    };
    show_fit_columns(headless, harness, "Type", [name, type_width, size_width]);
    size_width
}

/// Type, the sorted column, given a title wider than its cells, at its wide start again.
fn show_long_title(headless: &mut Headless, harness: &KitTableHarness, size_width: f32) {
    let [name, wide_type, _] = FIT_WIDTHS;
    harness.set_sort_column(1);
    show_fit_columns(headless, harness, LONG_TITLE, [name, wide_type, size_width]);
}

/// The long title's column fitted by its grip and shown so; its width.
fn fit_long_title(
    headless: &mut Headless,
    harness: &KitTableHarness,
    asked: &Asked,
    size_width: f32,
) -> f32 {
    let [name, wide_type, _] = FIT_WIDTHS;
    let fitted = grip_fit(headless, asked, TYPE_LEFT + wide_type - GRIP_INSET);
    let [(1, title_width)] = fitted[..] else {
        panic!("one fit, of Type: {fitted:?}");
    };
    show_fit_columns(
        headless,
        harness,
        LONG_TITLE,
        [name, title_width, size_width],
    );
    title_width
}

/// `crates/dome-ui/ui/components/table/table.slint`: a double click on a column's grip fits it to the widest of its
/// header and its cells in view, measured as they are drawn: a text starts at the cell padding and ends at it, uncut.
#[test]
fn a_grip_double_click_fits_a_text_column_to_its_widest_text() {
    let (mut headless, harness, asked) = open_fit();
    let rows = TYPES.len();
    let wide_type = FIT_WIDTHS[1];
    let type_left = TYPE_LEFT;
    let uncut =
        ink_between(&headless, type_left, type_left + wide_type, rows).expect("Type has text");

    let type_width = fit_type(&mut headless, &harness, &asked);
    let (start, end) =
        ink_between(&headless, type_left, type_left + type_width, rows).expect("Type has text");
    assert_eq!((start, end), uncut, "the widest Type is not cut");
    assert!(
        start - (type_left + CELL_PAD) as usize <= BEARING,
        "the text starts at the padding: {start}"
    );
    let padding_end = (type_left + type_width - CELL_PAD) as usize;
    assert!(
        end < padding_end && padding_end - end <= BEARING,
        "the widest text ends at the padding: {end}, {type_width} wide"
    );
}

/// A size's widest number starts at the padding, uncut, the unit slot after it as in every size cell.
#[test]
fn a_grip_double_click_fits_a_size_column_to_its_widest_number() {
    let (mut headless, harness, asked) = open_fit();
    let type_width = fit_type(&mut headless, &harness, &asked);
    let wide_size = FIT_WIDTHS[2];
    let size_left = TYPE_LEFT + type_width;
    let number = |headless: &Headless, width: f32| {
        ink_between(
            headless,
            size_left,
            size_left + width - CELL_PAD - UNIT_SLOT,
            1,
        )
        .expect("Size has a number")
    };
    let (wide_start, wide_end) = number(&headless, wide_size);
    let size_width = fit_size(&mut headless, &harness, &asked, type_width);
    let (start, end) = number(&headless, size_width);
    assert_eq!(
        end - start,
        wide_end - wide_start,
        "the widest number is not cut"
    );
    assert!(
        start >= (size_left + CELL_PAD) as usize
            && start - (size_left + CELL_PAD) as usize <= BEARING,
        "the widest number starts at the padding: {start}, {size_width} wide"
    );
}

/// A title wider than the cells: the column takes the title and its arrow (Type is the sorted column).
#[test]
fn a_grip_double_click_fits_a_column_to_a_title_wider_than_its_cells() {
    let (mut headless, harness, asked) = open_fit();
    let type_width = fit_type(&mut headless, &harness, &asked);
    let size_width = fit_size(&mut headless, &harness, &asked, type_width);
    let wide_type = FIT_WIDTHS[1];
    let type_left = TYPE_LEFT;
    show_long_title(&mut headless, &harness, size_width);
    let whole = ink_between(&headless, type_left, type_left + wide_type, 0)
        .expect("the header has a title");
    let title_width = fit_long_title(&mut headless, &harness, &asked, size_width);
    let (start, end) = ink_between(&headless, type_left, type_left + title_width, 0)
        .expect("the header has a title");
    assert_eq!((start, end), whole, "the title is not cut");
    let padding_end = (type_left + title_width - CELL_PAD) as usize;
    assert!(
        start - (type_left + CELL_PAD) as usize <= BEARING
            && end < padding_end
            && padding_end - end <= ARROW_INSET,
        "the title and its arrow fill the column inside its padding: {start}..{end}, {title_width} wide"
    );
}

/// The Name's widest name, after the chevron's slot and the icon, ends at the padding, uncut.
#[test]
fn a_grip_double_click_fits_the_name_to_its_widest_name() {
    let (mut headless, harness, asked) = open_fit();
    let type_width = fit_type(&mut headless, &harness, &asked);
    let size_width = fit_size(&mut headless, &harness, &asked, type_width);
    show_long_title(&mut headless, &harness, size_width);
    let title_width = fit_long_title(&mut headless, &harness, &asked, size_width);
    let rows = TYPES.len();

    show_fit_columns(
        &mut headless,
        &harness,
        LONG_TITLE,
        [WIDE_NAME, title_width, size_width],
    );
    let whole =
        ink_between(&headless, INSET, INSET + WIDE_NAME, rows).expect("the rows have names");
    let fitted = grip_fit(&mut headless, &asked, INSET + WIDE_NAME - GRIP_INSET);
    let [(0, name_width)] = fitted[..] else {
        panic!("one fit, of the Name: {fitted:?}");
    };
    show_fit_columns(
        &mut headless,
        &harness,
        LONG_TITLE,
        [name_width, title_width, size_width],
    );
    let (start, end) =
        ink_between(&headless, INSET, INSET + name_width, rows).expect("the rows have names");
    assert_eq!((start, end), whole, "the widest name is not cut");
    let padding_end = (INSET + name_width - CELL_PAD) as usize;
    assert!(
        end < padding_end && padding_end - end <= BEARING,
        "the widest name ends at the padding: {end}, {name_width} wide"
    );
}

/// The window in English: the menu's items are found by their English names, read from the open menu's accessibility
/// tree, whatever the PC's language.
fn open_in_english() -> (Headless, KitTableHarness) {
    let (headless, harness) = open();
    slint::select_bundled_translation("en").expect("English is the source");
    (headless, harness)
}

/// Whether the Columns… menu opened at `picker_x` lists «Fit the column widths»; the menu is closed again.
fn menu_has_fit(headless: &mut Headless, harness: &KitTableHarness, picker_x: f32) -> bool {
    headless.click(picker_x, INSET + PICKER / 2.0);
    headless.settle();
    let found = ElementHandle::find_by_accessible_label(harness, "Fit the column widths")
        .next()
        .is_some();
    headless.press_key(Key::Escape);
    headless.settle();
    headless.wait(PAST_FAST);
    found
}

/// The middle of the Columns… button in the table as the window opens it.
const PICKER_AT_ROOM: (f32, f32) = (INSET + ROOM + PICKER / 2.0, INSET + PICKER / 2.0);

/// An item of the Columns… menu picked from its end: the last is «Restore the default columns», the one before it the
/// fit, `ups` items up from the last.
fn pick_from_the_menus_end(headless: &mut Headless, ups: u32) {
    headless.click(PICKER_AT_ROOM.0, PICKER_AT_ROOM.1);
    headless.settle();
    headless.press_key(Key::End);
    for _ in 0..ups {
        headless.press_key(Key::UpArrow);
    }
    headless.press_key(Key::Return);
    headless.wait(PAST_FAST);
    headless.settle();
}

/// `crates/dome-ui/ui/components/table/table.slint`: «Fit the column widths» fits every shown column: each content
/// narrower than its column's minimum, Size stops at a number's 72 and Files at a count's 48, and the Name, the elastic
/// column, takes the rest.
#[test]
fn fit_the_column_widths_fits_every_column() {
    let (mut headless, harness) = open_in_english();
    assert!(
        menu_has_fit(&mut headless, &harness, INSET + ROOM + PICKER / 2.0),
        "the menu fits while the columns resize"
    );
    pick_from_the_menus_end(&mut headless, 1);
    assert_eq!(
        shape(&harness),
        [
            ("Name".to_owned(), ROOM - NUMBER_MIN - COUNT_MIN),
            ("Size".to_owned(), NUMBER_MIN),
            ("Files".to_owned(), COUNT_MIN),
        ],
        "every column fitted, the Name taking the rest"
    );
}

/// «Restore the default columns», the last item, brings back widths a fit changed.
#[test]
fn restore_the_default_columns_brings_back_the_widths() {
    let (mut headless, harness) = open_in_english();
    pick_from_the_menus_end(&mut headless, 1);
    headless.wait(PAST_FAST);
    pick_from_the_menus_end(&mut headless, 0);
    assert_eq!(
        width_of(&harness, "Size"),
        100.0,
        "the default widths are back"
    );
}

/// A table whose columns do not resize has no fit item in its menu and its grips fit nothing.
#[test]
fn without_column_resize_there_is_no_fit() {
    let (mut headless, harness) = open_in_english();
    harness.set_column_resize(false);
    harness.set_table_width(KINDS_TABLE);
    headless.settle();
    headless.wait(PAST_FAST);
    assert!(
        !menu_has_fit(&mut headless, &harness, INSET + KINDS_TABLE - PICKER / 2.0),
        "no fit in the menu without resize"
    );
    let before = shape(&harness);
    headless.double_click(
        INSET + width_of(&harness, "Name") + NUMBER_MIN - GRIP_INSET,
        HEADER_Y,
    );
    headless.settle();
    assert_eq!(shape(&harness), before, "no grip without resize");
}

/// `crates/dome-ui/ui/components/table/table.slint`: the Columns… menu tells its own actions apart by their place, never
/// by an id: columns whose ids are `fit` and `restore` are ticked like any other, and nothing is fitted or restored.
#[test]
fn a_column_with_an_action_s_id_is_ticked() {
    let (mut headless, harness) = open();
    let ticked = Rc::new(RefCell::new(Vec::<String>::new()));
    let t = ticked.clone();
    harness
        .global::<KitColumns>()
        .on_column_toggled(move |id| t.borrow_mut().push(id.to_string()));
    let restored = Rc::new(Cell::new(false));
    let r = restored.clone();
    harness
        .global::<KitColumns>()
        .on_columns_restore_requested(move || r.set(true));
    let column = |id: &str| MenuEntry {
        id: SharedString::from(id),
        kind: MenuEntryKind::Checkbox,
        label: SharedString::from(id),
        ..Default::default()
    };
    harness
        .global::<KitColumns>()
        .set_columns_menu(ModelRc::new(VecModel::from(vec![
            MenuEntry {
                kind: MenuEntryKind::Section,
                label: SharedString::from("Table columns"),
                ..Default::default()
            },
            column("fit"),
            column("restore"),
        ])));
    headless.settle();
    let before = shape(&harness);
    // The button opens the menu; ↓ and Enter tick its first column, then its second (the menu stays open).
    headless.click(INSET + ROOM + PICKER / 2.0, INSET + PICKER / 2.0);
    headless.settle();
    for _ in 0..2 {
        headless.press_key(Key::DownArrow);
        headless.press_key(Key::Return);
        headless.settle();
    }
    headless.press_key(Key::Escape);
    headless.settle();
    headless.wait(PAST_FAST);
    headless.settle();
    assert_eq!(
        *ticked.borrow(),
        ["fit", "restore"],
        "both columns are ticked"
    );
    assert_eq!(shape(&harness), before, "no column is fitted");
    assert!(!restored.get(), "the columns are not restored");
}

/// How far the table must scroll to show Files whole.
fn files_shown(harness: &KitTableHarness) -> f32 {
    100.0 + COUNT - (harness.get_room() - NAME_MIN)
}

/// `crates/dome-ui/ui/components/table/table.slint`: the header's keys bring the column they reach into view, scrolled
/// just enough to show it whole: in a table 300 wide the Name keeps its 160 and Size's 100 fit beside it, Files (80
/// after Size) does not; ← back to Size scrolls back to the start.
#[test]
fn the_header_arrows_bring_their_column_into_view() {
    let (mut headless, harness) = open_narrow();
    let files_shown = files_shown(&harness);
    header_keys_on_size(&mut headless);
    assert_eq!(harness.get_header_cursor(), 1);
    assert_eq!(harness.get_scroll_x(), 0.0, "Size is in view: no scroll");
    headless.press_key(Key::RightArrow);
    headless.settle();
    assert_eq!(harness.get_header_cursor(), 2);
    assert_eq!(
        harness.get_scroll_x(),
        files_shown,
        "→ scrolls Files just into view"
    );
    headless.press_key(Key::LeftArrow);
    headless.settle();
    assert_eq!(harness.get_scroll_x(), 0.0, "← scrolls back to Size");
    headless.press_key(Key::LeftArrow);
    headless.settle();
    assert_eq!(harness.get_header_cursor(), 0);
    assert_eq!(harness.get_scroll_x(), 0.0, "the Name is always in view");
}

/// Ctrl+← moving Files before Size scrolls back to the start; Ctrl+→ taking it back to the end shows it again.
#[test]
fn ctrl_arrows_keep_the_moved_column_in_view() {
    let (mut headless, harness) = open_narrow();
    let files_shown = files_shown(&harness);
    header_keys_on_size(&mut headless);
    headless.press_key(Key::RightArrow);
    headless.settle();
    assert_eq!(harness.get_scroll_x(), files_shown);
    headless.press_key_with(Key::Control, Key::LeftArrow);
    headless.settle();
    assert_eq!(titles(&harness), ["Name", "Files", "Size"]);
    assert_eq!(
        harness.get_scroll_x(),
        0.0,
        "Ctrl+← follows Files to the start"
    );
    headless.press_key_with(Key::Control, Key::RightArrow);
    headless.settle();
    assert_eq!(titles(&harness), ["Name", "Size", "Files"]);
    assert_eq!(
        harness.get_scroll_x(),
        files_shown,
        "Ctrl+→ follows it to the end"
    );
}

/// The middle of row `slot`'s cell from `left`, `width` wide.
fn cell_middle(left: f32, width: f32, slot: usize) -> (f32, f32) {
    (left + width / 2.0, FIRST_ROW_Y + slot as f32 * ROW)
}

/// Type's width in the cut-cell tests: it cuts its first two texts, not «PNG image»; the Name at 200 cuts the long
/// name.
const CUT_TYPE: f32 = 80.0;

/// The wide table over the fit's rows, Type cut, a row's Name clicked: a click puts away only a tooltip under it, so
/// the row's other cells still say theirs.
fn open_cut_cells() -> (Headless, KitTableHarness) {
    let (mut headless, harness) = open_wide();
    set_name_type_size_rows(&harness);
    set_fit_columns(&harness, "Type", [FIT_WIDTHS[0], CUT_TYPE, FIT_WIDTHS[2]]);
    headless.settle();
    headless.click(INSET + 40.0, FIRST_ROW_Y + ROW);
    headless.settle();
    (headless, harness)
}

/// The pointer brought to a point from elsewhere, and left there past the tooltip's delay.
fn hover_anew(headless: &mut Headless, (x, y): (f32, f32)) {
    headless.hover(INSET / 2.0, INSET / 2.0);
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.hover(x, y);
    headless.wait(PAST_TOOLTIP_DELAY);
}

/// `crates/dome-ui/ui/components/table/table.slint`: every cell says its tooltip on hover, one mechanism for all: the
/// screen's words when it gives some (a size's exact bytes), else the whole text of a cut cell (the Name's too),
/// nothing for a whole one. The Kit's first fake row is 2 TB: its size cell gives the bytes.
#[test]
fn a_size_cell_says_its_bytes() {
    let (mut headless, harness) = open();
    let (x, y) = cell_middle(INSET + NAME, 100.0, 0);
    headless.hover(x, y);
    headless.wait(PAST_TOOLTIP_DELAY);
    assert_eq!(
        bubble(&harness).as_deref(),
        Some("2,000,000,000,000 bytes"),
        "a size says its bytes"
    );
}

#[test]
fn a_press_puts_the_tooltip_away() {
    let (mut headless, harness) = open();
    let (x, y) = cell_middle(INSET + NAME, 100.0, 0);
    headless.hover(x, y);
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.press(x, y);
    headless.wait(PAST_TOOLTIP_DELAY);
    assert_eq!(bubble(&harness), None, "a press puts it away");
    headless.release(x, y);
}

#[test]
fn a_cut_text_says_itself_whole_and_a_whole_one_nothing() {
    let (mut headless, harness) = open_cut_cells();
    let type_left = INSET + FIT_WIDTHS[0];
    for (slot, expected) in [(1, Some(TYPES[1])), (2, None)] {
        hover_anew(&mut headless, cell_middle(type_left, CUT_TYPE, slot));
        assert_eq!(
            bubble(&harness).as_deref(),
            expected,
            "row {slot}: a cut text says itself whole, a whole one nothing"
        );
    }
}

#[test]
fn a_cut_name_says_itself_whole() {
    let (mut headless, harness) = open_cut_cells();
    hover_anew(&mut headless, cell_middle(INSET, FIT_WIDTHS[0], 1));
    assert_eq!(
        bubble(&harness).as_deref(),
        Some(NAMES[1]),
        "a cut name says itself whole"
    );
}

/// `docs/slint.md` › Typography: a header title cut with «…» (a column at its minimum, a long Italian title) says
/// itself whole in its tooltip, as the cells do; a whole title says nothing.
#[test]
fn a_cut_header_title_says_itself_whole() {
    let (mut headless, harness) = open_cut_cells();
    set_fit_columns(
        &harness,
        LONG_TITLE,
        [FIT_WIDTHS[0], CUT_TYPE, FIT_WIDTHS[2]],
    );
    headless.settle();
    let type_left = INSET + FIT_WIDTHS[0];
    for (left, width, expected) in [
        (type_left, CUT_TYPE, Some(LONG_TITLE)),
        (type_left + CUT_TYPE, FIT_WIDTHS[2], None),
    ] {
        hover_anew(&mut headless, (left + width / 2.0, HEADER_Y));
        assert_eq!(
            bubble(&harness).as_deref(),
            expected,
            "a cut title says itself whole, a whole one nothing"
        );
    }
}

/// Size at a number's 72 cuts «1,234,567.89 GB»: its tooltip says the number with its unit.
#[test]
fn a_cut_size_says_itself_whole_with_its_unit() {
    let (mut headless, harness) = open_cut_cells();
    let type_left = INSET + FIT_WIDTHS[0];
    set_fit_columns(&harness, "Type", [FIT_WIDTHS[0], CUT_TYPE, NUMBER_MIN]);
    hover_anew(
        &mut headless,
        cell_middle(type_left + CUT_TYPE, NUMBER_MIN, 0),
    );
    assert_eq!(
        bubble(&harness).as_deref(),
        Some("1,234,567.89 GB"),
        "a cut size says itself whole, with its unit"
    );
}

/// `crates/dome-ui/ui/components/table/table.slint`: a fit never takes more than the room the table shows a column in:
/// a column after the Name all the room the Name leaves (778 less 200), the Name all of it but one column's 72 (778
/// less 72), whatever its content's width.
#[test]
fn a_fit_never_takes_more_than_the_room_shows() {
    let (mut headless, harness) = open();
    harness.set_table_width(KINDS_TABLE);
    headless.settle();
    let long = "a long name ".repeat(20);
    harness.set_rows(ModelRc::new(VecModel::from(vec![file_row(
        &long,
        vec![cell(&long, "", 0.0), cell("1", "KB", 0.0)],
    )])));
    let asked = Rc::new(std::cell::RefCell::new(Vec::new()));
    let recorder = asked.clone();
    harness
        .global::<KitColumns>()
        .on_column_resized(move |column, width| recorder.borrow_mut().push((column, width)));
    set_fit_columns(&harness, "Type", FIT_WIDTHS);
    headless.settle();
    let room = KINDS_TABLE - PICKER;
    let [name, wide_type, _] = FIT_WIDTHS;

    headless.double_click(INSET + name + wide_type - GRIP_INSET, HEADER_Y);
    headless.settle();
    headless.wait(std::time::Duration::from_millis(600));
    headless.double_click(INSET + name - GRIP_INSET, HEADER_Y);
    headless.settle();
    assert_eq!(
        asked.borrow()[..],
        [(1, room - name), (0, room - NUMBER_MIN)],
        "a column after the Name at most the room it leaves, the Name at most the room less 72"
    );
}

/// The kinds test's columns: a Name, then one column of each kind, at these widths (760 of the table's 778).
const KINDS: [(&str, TableColumnKind, f32); 8] = [
    ("Name", TableColumnKind::Text, 100.0),
    ("Type", TableColumnKind::Text, 100.0),
    ("Count", TableColumnKind::Number, 90.0),
    ("Size", TableColumnKind::Size, 90.0),
    ("Share", TableColumnKind::Percent, 120.0),
    ("Date", TableColumnKind::Date, 100.0),
    ("Flags", TableColumnKind::Flags, 80.0),
    ("Actions", TableColumnKind::Actions, 80.0),
];
/// `crates/dome-ui/ui/components/table/table.slint`, column kinds: a text column never narrower than 72, nor an actions
/// one.
const TEXT_MIN: f32 = 72.0;
const ACTIONS_MIN: f32 = 72.0;

/// `crates/dome-ui/ui/components/table/table.slint`, column kinds: the wide table over one row with a cell of each kind,
/// its columns those of `KINDS`, nothing sorted, in English.
fn open_kinds() -> (Headless, KitTableHarness) {
    let (mut headless, harness) = open();
    slint::select_bundled_translation("en").expect("English is bundled");
    harness.set_table_width(KINDS_TABLE);
    headless.settle();
    harness.set_rows(ModelRc::new(VecModel::from(vec![file_row(
        "a",
        vec![
            cell("RHA", "", 0.0),
            cell("12", "", 0.0),
            cell("12", "KB", 0.0),
            cell("12%", "", 0.12),
            cell("12", "", 0.0),
            cell("RHA", "", 0.0),
            cell("", "", 0.0),
        ],
    )])));
    harness
        .global::<KitColumns>()
        .set_columns(ModelRc::new(VecModel::from(
            KINDS
                .iter()
                .map(|&(title, kind, width)| TableColumn {
                    title: title.into(),
                    width,
                    kind,
                    min_width: 0.0,
                    inline_actions: 0,
                })
                .collect::<Vec<_>>(),
        )));
    harness
        .global::<KitColumns>()
        .set_columns_width(KINDS.iter().map(|&(_, _, width)| width).sum());
    harness.set_sort_column(-1);
    headless.settle();
    (headless, harness)
}

/// The left edge of column `column` of `KINDS`.
fn kind_left(column: usize) -> f32 {
    INSET + KINDS[..column].iter().map(|&(_, _, w)| w).sum::<f32>()
}

fn kind_right(column: usize) -> f32 {
    kind_left(column) + KINDS[column].2
}

/// The first and last inked pixel columns of the first row's cell in column `column`.
fn kind_ink(headless: &Headless, column: usize) -> (usize, usize) {
    ink_between(headless, kind_left(column), kind_right(column), 1).expect("the cell has a text")
}

/// The side: text and flags at the start, on the cell padding; figures and dates at the end, on it.
#[test]
fn a_columns_kind_decides_the_side_its_cells_sit_on() {
    let (headless, _harness) = open_kinds();
    for (column, what) in [(1, "a text"), (6, "flags")] {
        let start = kind_ink(&headless, column).0;
        let padding = (kind_left(column) + CELL_PAD) as usize;
        assert!(
            start >= padding && start - padding <= BEARING,
            "{what} starts at the padding: {start}"
        );
    }
    for (column, what) in [(2, "a number"), (5, "a date")] {
        let end = kind_ink(&headless, column).1;
        let padding = (kind_right(column) - CELL_PAD) as usize;
        assert!(
            end < padding && padding - end <= BEARING,
            "{what} ends at the padding: {end}"
        );
    }
}

/// The cells' type: flags in `caption`, smaller than a text's `body`.
#[test]
fn flags_are_written_in_caption() {
    let (headless, _harness) = open_kinds();
    let width = |(start, end): (usize, usize)| end - start;
    assert!(
        width(kind_ink(&headless, 6)) < width(kind_ink(&headless, 1)),
        "flags are `caption`, narrower than the same letters in a text's `body`"
    );
}

/// The way a first click sorts a column (text ascending, figures and dates descending, flags and actions not at all),
/// nothing sorted before it, and what a screen reader then hears.
#[test]
fn a_columns_kind_decides_its_first_sort_and_what_a_screen_reader_hears() {
    let (mut headless, harness) = open_kinds();
    for (column, direction, said) in [
        (1, TableSortDirection::Ascending, "sorted A to Z"),
        (2, TableSortDirection::Descending, "sorted largest first"),
        (3, TableSortDirection::Descending, "sorted largest first"),
        (4, TableSortDirection::Descending, "sorted largest first"),
        (5, TableSortDirection::Descending, "sorted largest first"),
    ] {
        harness.set_sort_column(-1);
        harness.set_sort_direction(TableSortDirection::None);
        headless.settle();
        headless.click((kind_left(column) + kind_right(column)) / 2.0, HEADER_Y);
        headless.settle();
        let title = KINDS[column].0;
        assert_eq!(
            (harness.get_sorted_column(), harness.get_sorted_direction()),
            (i32::try_from(column).expect("a small index"), direction),
            "{title}: the first click's way"
        );
        harness.set_sort_column(i32::try_from(column).expect("a small index"));
        harness.set_sort_direction(direction);
        headless.settle();
        assert_eq!(
            description(&harness, title, AccessibleRole::Button),
            said,
            "{title}"
        );
    }
    for column in [6, 7] {
        headless.click((kind_left(column) + kind_right(column)) / 2.0, HEADER_Y);
        headless.settle();
        assert_eq!(
            harness.get_sorted_column(),
            5,
            "{} does not sort",
            KINDS[column].0
        );
    }
}

/// The narrowest width: a text's 72, an actions column's 72. A grip dragged far to the left stops there.
#[test]
fn a_columns_kind_decides_its_narrowest() {
    let (mut headless, harness) = open_kinds();
    let asked = Rc::new(Cell::new((-1, 0.0)));
    let recorder = asked.clone();
    harness
        .global::<KitColumns>()
        .on_column_resized(move |column, width| recorder.set((column, width)));
    headless.settle();
    for (column, minimum) in [(1, TEXT_MIN), (7, ACTIONS_MIN)] {
        let edge = kind_right(column) - GRIP_INSET;
        headless.drag((edge, HEADER_Y), (edge - 150.0, HEADER_Y), DRAG_STEPS);
        headless.settle();
        assert_eq!(
            asked.get(),
            (i32::try_from(column).expect("a small index"), minimum),
            "{} stops at its minimum",
            KINDS[column].0
        );
    }
}
