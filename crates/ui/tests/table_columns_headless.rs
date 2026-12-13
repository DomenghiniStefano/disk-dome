//! The Table's header off screen (`docs/design-system.md` § 5.10): on the test window `KitTableHarness` with the columns
//! the Rust state gives (`src/table_columns.rs`). A grip drag resizes a column and never below its minimum; Tab from the
//! rows reaches the header, ← → move the frame, Ctrl+← → moves a column (Name stays first), Shift+← → resizes it by
//! 8 px, Enter sorts, Shift+F10 opens «Columns…» and Esc closes it; a header drag moves a column and Esc cancels it;
//! a header drag cannot move Name; the columns wider than the table scroll sideways; a column's kind (or its own
//! `min-width`) sets how narrow it goes and how its first click sorts.

#![cfg(feature = "kit")]

use std::cell::Cell;
use std::rc::Rc;

use diskdome_ui::design_system;
use diskdome_ui::generated::{KitTableHarness, TableColumn, TableColumnKind, TableSortDirection};
use diskdome_ui::kit_table::FakeRows;
use diskdome_ui::table_columns::{harness_columns, wire_harness};
use dome_ui_headless::Headless;
use slint::platform::Key;
use slint::{ComponentHandle, Model, ModelRc, VecModel};

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
const ROWS: u32 = 1000;
/// The harness puts the table at x = y = `space-32`; its header is `header-row` (24) tall.
const INSET: f32 = 32.0;
const HEADER: f32 = 24.0;
const ROW: f32 = 22.0;
/// The middle of the header, and the row drawn first under it.
const HEADER_Y: f32 = INSET + HEADER / 2.0;
const FIRST_ROW_Y: f32 = INSET + HEADER + ROW / 2.0;
/// § 5.10: a grip is a 6 px handle on the right edge; a press 3 px inside the edge is on it.
const GRIP_INSET: f32 = 3.0;
/// § 5.10: numbers never narrower than 72.
const NUMBER_MIN: f32 = 72.0;
/// § 5.10: Shift+← and Shift+→ move a column by 8 px.
const KEY_STEP: f32 = 8.0;
/// The Name's width at the start (§ 5.10, the File list): the room less Size and Files.
const NAME: f32 = 300.0;
/// The room the harness's three columns have (Name 300, Size 100, Files 80), and Files' width.
const ROOM: f32 = 480.0;
const COUNT: f32 = 80.0;
/// § 5.10: the Name's minimum in the File list, and a table width that leaves the columns less than they need.
const NAME_MIN: f32 = 160.0;
const NARROW: f32 = 300.0;
/// § 5.10: counts never narrower than 48 (the column declares it), dates 88; a percent's is the token's (a bar, its
/// gap and «100%»), flags take a text's 72, which is a number's.
const COUNT_MIN: f32 = 48.0;
const DATE_MIN: f32 = 88.0;
const PERCENT_MIN: f32 = 104.0;
/// A table wide enough for the five columns of the last part, none scrolled.
const KINDS_TABLE: f32 = 800.0;
/// § 5.10: the Columns… button is 22 px; the vertical scroll bar 10.
const PICKER: f32 = 22.0;
const SCROLL_BAR: f32 = 10.0;
/// Where the test window's horizontal scroll bar is drawn: in its own 10 px band under the ten rows.
const TABLE_HEIGHT: f32 = HEADER + 10.0 * ROW;
const SCROLL_BAR_Y: f32 = INSET + TABLE_HEIGHT + 5.0;

fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}

/// The columns as the table draws them: the title and the width of each.
fn shape(harness: &KitTableHarness) -> Vec<(String, f32)> {
    harness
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

/// One test: the headless platform is installed once per thread.
#[test]
fn the_header_resizes_reorders_and_scrolls_by_pointer_and_keys() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitTableHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    let rows = FakeRows::new(ROWS);
    harness.set_rows(ModelRc::from(rows.clone()));
    let selecting = rows.clone();
    harness.on_select(move |row, gesture| selecting.select(row, gesture));
    wire_harness(&harness, &harness_columns());
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);

    // The columns as Rust gave them: Name 300, Size 100, Files 80 (§ 5.10 defaults).
    assert_eq!(
        shape(&harness),
        [
            ("Name".to_owned(), NAME),
            ("Size".to_owned(), 100.0),
            ("Files".to_owned(), 80.0),
        ]
    );

    // Resize by the grip: Size's right edge is at 32 + 300 + 100; a drag 49 px left would take it to 51, and it stops
    // at its minimum of 72 (§ 5.10).
    let grip = INSET + NAME + 100.0 - GRIP_INSET;
    headless.press(grip, HEADER_Y);
    headless.hover(grip - 49.0, HEADER_Y);
    headless.hover(grip - 70.0, HEADER_Y);
    headless.release(grip - 70.0, HEADER_Y);
    settle(&mut headless);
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

    // Widen it again by 10 px from its new edge.
    let grip = INSET + width_of(&harness, "Name") + NUMBER_MIN - GRIP_INSET;
    headless.press(grip, HEADER_Y);
    headless.hover(grip + 10.0, HEADER_Y);
    headless.release(grip + 10.0, HEADER_Y);
    settle(&mut headless);
    assert_eq!(
        width_of(&harness, "Size"),
        NUMBER_MIN + 10.0,
        "the grip follows the pointer"
    );

    // Keys (§ 5.10): Tab from the rows reaches the header; ← → move the frame.
    headless.click(INSET + 40.0, FIRST_ROW_Y);
    settle(&mut headless);
    assert_eq!(
        harness.get_header_cursor(),
        -1,
        "a click on a row leaves the header"
    );
    headless.press_key(Key::Tab);
    settle(&mut headless);
    assert_eq!(
        harness.get_header_cursor(),
        0,
        "Tab from the rows reaches the header"
    );
    headless.press_key(Key::RightArrow);
    settle(&mut headless);
    assert_eq!(harness.get_header_cursor(), 1, "→ moves to the next column");

    // Shift+→ widens Size by 8 px, Shift+← takes them back.
    let before = width_of(&harness, "Size");
    headless.press_key_with(Key::Shift, Key::RightArrow);
    settle(&mut headless);
    assert_eq!(
        width_of(&harness, "Size"),
        before + KEY_STEP,
        "Shift+→ widens by 8 px"
    );
    headless.press_key_with(Key::Shift, Key::LeftArrow);
    settle(&mut headless);
    assert_eq!(
        width_of(&harness, "Size"),
        before,
        "Shift+← narrows by 8 px"
    );

    // Ctrl+→ moves Size after Files, and the frame follows it; Ctrl+← brings it back.
    headless.press_key_with(Key::Control, Key::RightArrow);
    settle(&mut headless);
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
    settle(&mut headless);
    assert_eq!(
        titles(&harness),
        ["Name", "Size", "Files"],
        "Ctrl+← moves it back"
    );
    assert_eq!(harness.get_header_cursor(), 1);

    // Enter sorts the cursor's column: Size is sorted largest first to begin with, so Enter reverses it.
    headless.press_key(Key::Return);
    settle(&mut headless);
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
    headless.press_key(Key::Escape);
    settle(&mut headless);
    assert_eq!(
        harness.get_header_cursor(),
        -1,
        "Esc leaves the header for the rows"
    );

    // A header drag moves a column; Name cannot be dragged, and Esc cancels a drag.
    // The Columns… button covers the header's right end (the last 22 px of the table), so the presses stay in the
    // left part of the columns.
    let size_at = INSET + width_of(&harness, "Name") + 8.0;
    headless.press(size_at, HEADER_Y);
    settle(&mut headless);
    assert_eq!(harness.get_pressed_index(), 1, "the press lands on Size");
    headless.hover(size_at + 200.0, HEADER_Y);
    settle(&mut headless);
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
    settle(&mut headless);
    assert_eq!(
        titles(&harness),
        ["Name", "Files", "Size"],
        "a header dragged past the others lands after them"
    );

    headless.press(INSET + 20.0, HEADER_Y);
    headless.hover(INSET + 300.0, HEADER_Y);
    headless.release(INSET + 300.0, HEADER_Y);
    settle(&mut headless);
    assert_eq!(titles(&harness)[0], "Name", "Name stays first");

    // Files (now right after Name) is dragged and Esc is pressed before the release: the column stays where it was.
    let files_at = INSET + width_of(&harness, "Name") + 8.0;
    headless.press(files_at, HEADER_Y);
    headless.hover(files_at - 150.0, HEADER_Y);
    headless.press_key(Key::Escape);
    // After Esc the pointer goes past Size: a drag that went on would land Files after it.
    headless.hover(files_at + 250.0, HEADER_Y);
    headless.release(files_at + 250.0, HEADER_Y);
    settle(&mut headless);
    assert_eq!(
        titles(&harness),
        ["Name", "Files", "Size"],
        "Esc cancels the drag: the column does not move"
    );

    // Shift+F10 on the header opens «Columns…»; Esc closes it.
    headless.click(INSET + 40.0, FIRST_ROW_Y);
    settle(&mut headless);
    headless.press_key(Key::Tab);
    settle(&mut headless);
    headless.press_key_with(Key::Shift, Key::F10);
    settle(&mut headless);
    assert!(
        harness.get_columns_menu_open(),
        "Shift+F10 on the header opens «Columns…»"
    );
    headless.press_key(Key::Escape);
    settle(&mut headless);
    assert!(!harness.get_columns_menu_open(), "Esc closes «Columns…»");

    // Sideways: a table 300 wide leaves 278 for the columns, Name is down to its 160 and they are 340 wide, so the
    // table scrolls; the bar's thumb moves it.
    harness.set_table_width(NARROW);
    settle(&mut headless);
    assert_eq!(width_of(&harness, "Name"), NAME_MIN, "Name shrinks first");
    headless.click(INSET + 40.0, FIRST_ROW_Y);
    settle(&mut headless);
    assert_eq!(harness.get_scroll_x(), 0.0, "the table starts at the left");
    headless.press(INSET + 60.0, SCROLL_BAR_Y);
    headless.hover(INSET + 160.0, SCROLL_BAR_Y);
    headless.release(INSET + 160.0, SCROLL_BAR_Y);
    settle(&mut headless);
    assert!(
        harness.get_scroll_x() > 0.0,
        "the columns scroll sideways when the table is narrower than them"
    );

    // What a column's kind decides (§ 5.10), on columns the test gives: a count that declares its own 48, a date, flags
    // and a percent. A grip dragged far to the left stops at the kind's minimum, or at the column's own.
    harness.set_table_width(KINDS_TABLE);
    settle(&mut headless);

    // `column-picker` (on in the test window, as in DiskDome): the columns keep 22 px at the right end, and a click on
    // the button there opens «Columns…». Off: no button and no menu, and the columns have the whole width less the
    // vertical bar's 10 px while the rows overflow, and all of it when they fit.
    let button = (INSET + KINDS_TABLE - PICKER / 2.0, INSET + PICKER / 2.0);
    // The button's icon is the only ink in the right part of its corner of the header, read against the corner's own
    // colour; the first 8 px of the corner are where the last header's text ends when the button is off.
    let corner = ((button.0 - PICKER / 2.0) as usize, (INSET + 2.0) as usize);
    let ground = headless.pixel(corner.0, corner.1);
    let icon_drawn = |headless: &Headless| {
        headless
            .ink_columns(
                corner.0 + 8..corner.0 + PICKER as usize,
                corner.1..corner.1 + PICKER as usize - 4,
                ground,
            )
            .is_some()
    };
    assert!(icon_drawn(&headless), "the picker's button is drawn");
    assert_eq!(harness.get_room(), KINDS_TABLE - PICKER);
    headless.click(button.0, button.1);
    settle(&mut headless);
    assert!(
        harness.get_columns_menu_open(),
        "the button opens «Columns…»"
    );
    headless.press_key(Key::Escape);
    settle(&mut headless);
    harness.set_column_picker(false);
    settle(&mut headless);
    assert_eq!(harness.get_room(), KINDS_TABLE - SCROLL_BAR);
    // The pointer leaves the corner, or the header cell it was over would be lit there.
    headless.hover(INSET + 40.0, FIRST_ROW_Y);
    settle(&mut headless);
    assert!(!icon_drawn(&headless), "no button without the picker");
    // A right click on a header, and Shift+F10 with the keys on the header, open the menu only with the picker.
    headless.right_click(INSET + 40.0, HEADER_Y);
    settle(&mut headless);
    assert!(
        !harness.get_columns_menu_open(),
        "without the picker a right click on a header opens no menu"
    );
    headless.click(INSET + 40.0, FIRST_ROW_Y);
    headless.press_key(Key::Tab);
    headless.press_key_with(Key::Shift, Key::F10);
    settle(&mut headless);
    assert_eq!(harness.get_header_cursor(), 0, "the keys are on the header");
    assert!(
        !harness.get_columns_menu_open(),
        "without the picker Shift+F10 on a header opens no menu"
    );
    headless.press_key(Key::Escape);
    harness.set_rows(ModelRc::from(FakeRows::new(3)));
    settle(&mut headless);
    assert_eq!(
        harness.get_room(),
        KINDS_TABLE,
        "no band when nothing needs one"
    );
    harness.set_column_picker(true);
    settle(&mut headless);

    let column = |title: &str, width: f32, kind, min_width| TableColumn {
        title: title.into(),
        width,
        kind,
        min_width,
    };
    let widths = [200.0, 80.0, 128.0, 100.0, 140.0];
    harness.set_columns(ModelRc::new(VecModel::from(vec![
        column("Name", widths[0], TableColumnKind::Text, NAME_MIN),
        column("Count", widths[1], TableColumnKind::Number, COUNT_MIN),
        column("Date", widths[2], TableColumnKind::Date, 0.0),
        column("Flags", widths[3], TableColumnKind::Flags, 0.0),
        column("Share", widths[4], TableColumnKind::Percent, 0.0),
    ])));
    harness.set_columns_width(widths.iter().sum());
    let asked = Rc::new(Cell::new((-1, 0.0)));
    let recorder = asked.clone();
    harness.on_column_resized(move |column, width| recorder.set((column, width)));
    settle(&mut headless);
    for (column, minimum) in [
        (1, COUNT_MIN),
        (2, DATE_MIN),
        (3, NUMBER_MIN),
        (4, PERCENT_MIN),
    ] {
        let edge = INSET + widths[..=column].iter().sum::<f32>() - GRIP_INSET;
        headless.press(edge, HEADER_Y);
        headless.hover(edge - 150.0, HEADER_Y);
        headless.release(edge - 150.0, HEADER_Y);
        settle(&mut headless);
        assert_eq!(
            asked.get(),
            (i32::try_from(column).expect("a small index"), minimum),
            "column {column} stops at its minimum"
        );
    }

    // A first click sorts a date the way a number goes, largest first; flags do not sort at all.
    let middle =
        |column: usize| INSET + widths[..column].iter().sum::<f32>() + widths[column] / 2.0;
    headless.click(middle(2), HEADER_Y);
    settle(&mut headless);
    assert_eq!(harness.get_sorted_column(), 2);
    assert_eq!(
        harness.get_sorted_direction(),
        TableSortDirection::Descending,
        "a date sorts newest first"
    );
    headless.click(middle(3), HEADER_Y);
    settle(&mut headless);
    assert_eq!(
        harness.get_sorted_column(),
        2,
        "a flags column asks for no sort"
    );
}
