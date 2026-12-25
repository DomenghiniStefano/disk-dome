//! The Table off screen (`crates/dome-ui/ui/components/table/table.slint`, § 6.1, § 6.2), on its test window
//! `KitTableHarness` over the Kit's fake rows: `row` tall rows under a `header-row` header; click, Ctrl+click and
//! Shift+click select through `dome_ui::table`; the arrows, PgUp / PgDn, Home / End, Space, Ctrl+A, Esc and Enter act
//! on the cursor (Ctrl moves it alone); the selected rows are `accent-soft` while the table has the focus and
//! `selected-inactive` without it; the wheel moves by the pixels it reports and the rows glide there from where they
//! were, a step mid-glide for its whole glide (at once with reduced motion); a right click selects the row and asks
//! for the menu; a sortable header under the pointer takes the veil and a click on it asks for its column's sort; 14
//! million rows reach the last one exactly.

#![cfg(feature = "kit")]

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use diskdome_ui::design_system;
use diskdome_ui::generated::{KitTableHarness, TableRow, TableSortDirection, Theme, ThemeMode};
use diskdome_ui::kit_table::{FakeRows, KIT_ROWS};
use diskdome_ui::table_columns::{harness_columns, wire_harness};
use dome_ui_headless::Headless;
use i_slint_backend_testing::{AccessibleRole, ElementHandle, ElementQuery};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, Model, ModelRc, ModelTracker, SharedString};

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// Where the harness puts the table: x = y = `space-32`.
const INSET: f32 = 32.0;
/// `docs/slint.md` › Sizes and density, normal density: rows 22, the header 24.
const ROW: f32 = 22.0;
const HEADER: f32 = 24.0;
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
/// The dark theme's colours (`docs/slint.md` › Colour): `accent-soft` (translucent) and `selected-inactive`.
const ACCENT_SOFT: [u8; 4] = [0x37, 0xc2, 0xbb, 0x38];
const SELECTED_INACTIVE: [u8; 3] = [0x2b, 0x2c, 0x2e];
/// The light theme's `state-hover` veil, `ink` at 8 %.
const STATE_HOVER_LIGHT: [u8; 4] = [0x19, 0x1c, 0x20, 0x14];
/// A point of the Name header past its title and short of its resize grip.
const HEADER_BLANK_X: f32 = INSET + NAME - 40.0;
/// The window's wheel step for one notch of a mouse wheel (Slint's winit backend: 60 px per line).
const NOTCH: f32 = 60.0;
/// The harness glides in `Motion.fast` × 10 (900 ms), so a debug build sees where the rows start; past it, with a
/// margin for a busy CI machine.
const GLIDE_DONE: Duration = Duration::from_millis(1200);
/// A few frames of that glide, well before it ends.
const GLIDE_WATCH: Duration = Duration::from_millis(100);
/// More than half of that glide: two of them run past its end.
const GLIDE_PART: Duration = Duration::from_millis(500);

/// The middle of the row drawn `slot` rows under the header.
fn row_y(slot: i32) -> f32 {
    INSET + HEADER + slot as f32 * ROW + ROW / 2.0
}

/// A translucent colour laid over the ground, as the renderer blends it.
fn over(colour: [u8; 4], ground: [u8; 4]) -> [u8; 3] {
    let alpha = f32::from(colour[3]) / 255.0;
    let mix = |c: u8, g: u8| (f32::from(g) + (f32::from(c) - f32::from(g)) * alpha).round() as u8;
    [
        mix(colour[0], ground[0]),
        mix(colour[1], ground[1]),
        mix(colour[2], ground[2]),
    ]
}

/// Whether a pixel is a colour, give or take the renderer's rounding.
fn near(pixel: [u8; 4], colour: [u8; 3]) -> bool {
    pixel.iter().zip(colour).all(|(&a, b)| a.abs_diff(b) <= 2)
}

/// What a screen reader hears from the header titled `title` (`crates/dome-ui/ui/components/table/table.slint`: a
/// button named by its title, described by its sort state), read from the window's accessibility tree.
fn header_description(harness: &KitTableHarness, title: &str) -> String {
    let headers: Vec<ElementHandle> = ElementHandle::find_by_accessible_label(harness, title)
        .filter(|element| element.accessible_role() == Some(AccessibleRole::Button))
        .collect();
    assert_eq!(headers.len(), 1, "one header button is named {title}");
    headers[0]
        .accessible_description()
        .unwrap_or_default()
        .to_string()
}

/// Two turns of the loop: a change handler is seen in the next one.
fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}

/// One test: the headless platform is installed once per thread.
#[test]
fn table_selects_scrolls_and_sorts_by_pointer_and_keyboard() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitTableHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    let columns = harness_columns();
    let rows = FakeRows::new(ROWS, &columns);
    harness.set_rows(ModelRc::from(rows.clone()));
    let selecting = rows.clone();
    harness.on_select(move |row, gesture| selecting.select(row, gesture));
    wire_harness(&harness, &columns);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);

    // Where the harness put the table, from the tokens.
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
    let ground = headless.pixel(FILL_X as usize, row_y(5) as usize);

    // The pointer (§ 6.1): a click selects one row and moves the cursor there, with the focus.
    headless.click(NAME_X, row_y(2));
    settle(&mut headless);
    assert_eq!(rows.selected(), 1, "a click selects one row");
    assert_eq!(harness.get_cursor_row(), 2, "the cursor follows the click");
    assert!(harness.get_focused(), "a click gives the table the focus");
    assert!(
        near(
            headless.pixel(FILL_X as usize, row_y(2) as usize),
            over(ACCENT_SOFT, ground)
        ),
        "a selected row is `accent-soft` while the table has the focus"
    );
    headless.click_with(Key::Control, NAME_X, row_y(4));
    settle(&mut headless);
    assert_eq!(rows.selected(), 2, "Ctrl+click adds a row");
    headless.click_with(Key::Shift, NAME_X, row_y(6));
    settle(&mut headless);
    assert_eq!(
        rows.selected(),
        3,
        "Shift+click selects from the anchor (the Ctrl+clicked row 4) to row 6, instead"
    );
    // Ctrl+Shift+click adds the range from the anchor (row 4) to row 1 to what is selected: rows 1 to 6.
    let control = SharedString::from(Key::Control);
    harness.window().dispatch_event(WindowEvent::KeyPressed {
        text: control.clone(),
    });
    headless.click_with(Key::Shift, NAME_X, row_y(1));
    harness
        .window()
        .dispatch_event(WindowEvent::KeyReleased { text: control });
    settle(&mut headless);
    assert_eq!(
        rows.selected(),
        6,
        "Ctrl+Shift+click adds the range from the anchor"
    );

    // Without the focus the selection stays, in `selected-inactive`.
    harness.invoke_blur();
    settle(&mut headless);
    assert!(!harness.get_focused());
    assert!(
        near(
            headless.pixel(FILL_X as usize, row_y(5) as usize),
            SELECTED_INACTIVE
        ),
        "a selected row is `selected-inactive` while the focus is elsewhere"
    );
    headless.click(NAME_X, row_y(6));
    settle(&mut headless);

    // The keys (§ 6.2): plain arrows select, Shift extends, Ctrl moves the cursor alone.
    headless.press_key(Key::DownArrow);
    settle(&mut headless);
    assert_eq!(harness.get_cursor_row(), 7);
    assert_eq!(rows.selected(), 1, "an arrow selects the cursor's row only");
    headless.press_key_with(Key::Shift, Key::DownArrow);
    headless.press_key_with(Key::Shift, Key::DownArrow);
    settle(&mut headless);
    assert_eq!(harness.get_cursor_row(), 9);
    assert_eq!(rows.selected(), 3, "Shift+arrows extend from the anchor");
    headless.press_key_with(Key::Control, Key::DownArrow);
    settle(&mut headless);
    assert_eq!(harness.get_cursor_row(), 10, "Ctrl+arrow moves the cursor");
    assert_eq!(rows.selected(), 3, "… without selecting");
    assert_eq!(harness.get_first_row(), 1, "the cursor is kept in view");
    assert!(
        harness.get_glide() > 0.0,
        "a row away, the arrow glides the rows there"
    );
    headless.press_key_with(Key::Control, Key::Space);
    settle(&mut headless);
    assert_eq!(rows.selected(), 4, "Ctrl+Space adds the cursor's row");
    // Shift+Space selects from the anchor (row 10, just toggled) to the cursor, one row further: rows 10 and 11.
    headless.press_key_with(Key::Control, Key::DownArrow);
    headless.press_key_with(Key::Shift, Key::Space);
    settle(&mut headless);
    assert_eq!(
        rows.selected(),
        2,
        "Shift+Space extends from the anchor to the cursor"
    );
    // Space alone on a third row, with two selected: that row only.
    headless.press_key_with(Key::Control, Key::DownArrow);
    headless.press_key(Key::Space);
    settle(&mut headless);
    assert_eq!(rows.selected(), 1, "Space replaces the selection");
    assert!(
        rows.row_data(12).is_some_and(|row| row.selected),
        "… with the cursor's row"
    );

    headless.press_key(Key::End);
    settle(&mut headless);
    assert_eq!(harness.get_cursor_row(), 999);
    assert_eq!(harness.get_first_row(), 990, "End shows the last page");
    assert_eq!(harness.get_glide(), 0.0, "End jumps there at once");
    headless.press_key(Key::Home);
    settle(&mut headless);
    assert_eq!(harness.get_cursor_row(), 0);
    assert_eq!(harness.get_first_row(), 0);
    headless.press_key(Key::PageDown);
    settle(&mut headless);
    assert_eq!(
        harness.get_cursor_row(),
        9,
        "PgDn first goes to the last row in view"
    );
    assert_eq!(harness.get_first_row(), 0);
    headless.press_key(Key::PageDown);
    settle(&mut headless);
    assert_eq!(harness.get_cursor_row(), 18, "… then a page further");
    assert_eq!(harness.get_first_row(), 9);
    assert!(harness.get_glide() > 0.0, "a page away, PgDn glides");
    headless.press_key(Key::PageUp);
    settle(&mut headless);
    assert_eq!(
        harness.get_cursor_row(),
        9,
        "PgUp first goes to the first row in view"
    );

    headless.press_text_with(Key::Control, "a");
    settle(&mut headless);
    assert_eq!(rows.selected(), u64::from(ROWS), "Ctrl+A selects every row");
    headless.press_key(Key::Escape);
    settle(&mut headless);
    assert_eq!(rows.selected(), 0, "Esc clears the selection");
    headless.press_key(Key::Space);
    settle(&mut headless);
    assert_eq!(rows.selected(), 1, "Space selects the cursor's row");
    headless.press_key(Key::Return);
    settle(&mut headless);
    assert_eq!(harness.get_opened_row(), 9, "Enter opens the cursor's row");
    headless.press_key(Key::Menu);
    settle(&mut headless);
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

    // The keys glided there; once the glide is over the rows are where the pointer expects them.
    headless.wait(GLIDE_DONE);
    assert_eq!(harness.get_glide(), 0.0, "a glide ends");

    // A right click selects an unselected row and asks for its menu.
    headless.right_click(NAME_X, row_y(3));
    settle(&mut headless);
    assert_eq!(harness.get_menu_row(), 12);
    assert_eq!(rows.selected(), 1, "a right click selects the row it is on");
    assert_eq!(harness.get_cursor_row(), 12);
    // On a row already selected it keeps the selection: row 13 added, a right click on row 12 leaves both.
    headless.click_with(Key::Control, NAME_X, row_y(4));
    let asked = harness.get_menu_requests();
    headless.right_click(NAME_X, row_y(3));
    settle(&mut headless);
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

    // The wheel moves by its pixels: 60 px is 2 rows of 22 and 16 px into the next one. The rows start from where
    // they were (row 12, selected, still on the fourth line) and glide there.
    headless.wheel(NAME_X, row_y(5), -NOTCH);
    settle(&mut headless);
    assert_eq!(harness.get_first_row(), 9 + 2);
    assert_eq!(harness.get_row_offset(), 16.0, "the wheel moves by pixels");
    let glide = harness.get_glide();
    assert!(
        glide > 0.0 && glide <= NOTCH,
        "the rows glide from where they were: {glide}"
    );
    // Row 12 is drawn `glide - NOTCH` below its place on the fourth line: the glide runs on the clock, so the sample
    // follows the row rather than a fixed pixel (a slow machine has already moved it up).
    let selected_fill = over(ACCENT_SOFT, ground);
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
    headless.wheel(NAME_X, row_y(5), -NOTCH);
    settle(&mut headless);
    assert_eq!(harness.get_first_row(), 9 + 5, "120 px is 5 rows and 10 px");
    assert_eq!(harness.get_row_offset(), 10.0);
    // A step during a glide glides for its own whole duration, not for what was left of the first one's.
    headless.wait(GLIDE_PART);
    headless.wheel(NAME_X, row_y(5), -NOTCH);
    headless.wait(GLIDE_PART);
    assert!(
        harness.get_glide() > 0.0,
        "a step mid-glide still glides past the first glide's end"
    );
    headless.wait(GLIDE_DONE);
    assert_eq!(harness.get_first_row(), 9 + 8, "180 px is 8 rows and 4 px");

    // With Windows' «Animation effects» off the rows move at once.
    harness.set_reduced(true);
    settle(&mut headless);
    headless.wheel(NAME_X, row_y(5), NOTCH);
    settle(&mut headless);
    assert_eq!(harness.get_first_row(), 9 + 5, "60 px back up");
    assert_eq!(harness.get_row_offset(), 10.0);
    assert_eq!(harness.get_glide(), 0.0, "no glide with reduced motion");
    harness.set_reduced(false);
    assert_eq!(harness.get_cursor_row(), 12, "the wheel leaves the cursor");

    // A sortable header under the pointer takes the veil over its ground: the hover says a click sorts. In the light
    // theme, where the veil and the rows' `hover` are far apart (dark, on `bg`, they are within the rounding).
    let theme = harness.global::<Theme>();
    theme.set_mode(ThemeMode::Light);
    settle(&mut headless);
    let header_blank = (HEADER_BLANK_X as usize, (INSET + 2.0) as usize);
    let header_ground = headless.pixel(header_blank.0, header_blank.1);
    headless.hover(NAME_X, INSET + HEADER / 2.0);
    settle(&mut headless);
    assert!(
        near(
            headless.pixel(header_blank.0, header_blank.1),
            over(STATE_HOVER_LIGHT, header_ground)
        ),
        "a hovered sortable header is `state-hover` over its ground"
    );
    theme.set_mode(ThemeMode::Dark);
    settle(&mut headless);

    // A header click asks for its column's sort (§ 4.3): Name ascending first; Size, sorted largest first, reverses.
    headless.click(NAME_X, INSET + HEADER / 2.0);
    settle(&mut headless);
    assert_eq!(harness.get_sorted_column(), 0);
    assert_eq!(
        harness.get_sorted_direction(),
        TableSortDirection::Ascending
    );
    headless.click(INSET + NAME + SIZE / 2.0, INSET + HEADER / 2.0);
    settle(&mut headless);
    assert_eq!(harness.get_sorted_column(), 1);
    assert_eq!(
        harness.get_sorted_direction(),
        TableSortDirection::Ascending,
        "a click on the sorted column reverses it"
    );

    // What a screen reader hears (§ 4.3): text reads A to Z, numbers largest first; the other header says no sort.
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
        settle(&mut headless);
        assert_eq!(header_description(&harness, sorted), said);
        assert_eq!(
            header_description(&harness, other),
            "",
            "{other} is not sorted"
        );
    }

    // The sideways bar has a band of its own under the rows while the columns overflow
    // (`crates/dome-ui/ui/components/table/table.slint`), and gives it back when they fit: the three columns fit the
    // window's table; at 300 wide Name is at its minimum and they overflow. The window is as tall as the rows plus the
    // band while it shows, so the rows are the same height either way.
    assert!(!harness.get_scrolls_sideways());
    assert_eq!(harness.get_rows_height(), PAGE as f32 * ROW);
    harness.set_table_width(NARROW);
    settle(&mut headless);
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
    settle(&mut headless);

    // Millions of rows: End shows the very last ones.
    let many = FakeRows::new(KIT_ROWS, &columns);
    harness.set_rows(ModelRc::from(many));
    settle(&mut headless);
    headless.press_key(Key::End);
    settle(&mut headless);
    let last = i32::try_from(KIT_ROWS).expect("the Kit's rows fit an i32") - 1;
    assert_eq!(harness.get_cursor_row(), last);
    assert_eq!(harness.get_first_row(), last + 1 - PAGE);
}

/// The fake rows, counting how many times the table asks for a row, and the furthest row it asked for.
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
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitTableHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    let asked = Rc::new(Cell::new(0));
    let furthest = Rc::new(Cell::new(0));
    let columns = harness_columns();
    harness.set_rows(ModelRc::new(CountingRows {
        rows: FakeRows::new(KIT_ROWS, &columns),
        asked: asked.clone(),
        furthest: furthest.clone(),
    }));
    wire_harness(&harness, &columns);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);
    assert_eq!(
        furthest.get(),
        PAGE as usize - 1,
        "only the rows in view are read"
    );

    headless.wheel(NAME_X, row_y(5), -NOTCH);
    settle(&mut headless);
    assert!(harness.get_glide() > 0.0, "the rows are gliding");
    asked.set(0);
    headless.wait(GLIDE_WATCH);
    assert!(harness.get_glide() > 0.0, "the rows are still gliding");
    assert_eq!(asked.get(), 0, "the glide's frames ask for no row");
}

/// `crates/dome-ui/ui/components/table/table.slint`, accessibility: the table is a `table` named by its `label`; each
/// row a `list-item` named by its first cell, with its index, the row count and whether it is selected.
#[test]
fn a_screen_reader_hears_a_table_of_rows() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitTableHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    let columns = harness_columns();
    let rows = FakeRows::new(ROWS, &columns);
    harness.set_rows(ModelRc::from(rows.clone()));
    let selecting = rows.clone();
    harness.on_select(move |row, gesture| selecting.select(row, gesture));
    wire_harness(&harness, &columns);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);

    let tables = ElementQuery::from_root(&harness)
        .match_accessible_role(AccessibleRole::Table)
        .match_accessible_label("Test rows")
        .find_all();
    assert!(!tables.is_empty(), "a table named by its label");

    headless.click(NAME_X, row_y(2));
    settle(&mut headless);
    // Slint's test API may give several handles for one element; the row's own answers its place.
    let row = |name: &str| {
        ElementQuery::from_root(&harness)
            .match_accessible_role(AccessibleRole::ListItem)
            .match_accessible_label(name)
            .match_predicate(|item| item.accessible_item_index().is_some())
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
