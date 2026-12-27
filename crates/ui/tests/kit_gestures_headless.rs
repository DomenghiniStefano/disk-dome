//! The Kit window driven off screen as a user drives it (`docs/slint.md` › Off-screen tests): the Kit's own scroll and
//! search field, the Table (a grip and a header dragged move after move, a wheel burst, clicks, a double click, the
//! keys), the Treemap and its side panel of file types (a sweep of the pointer, clicks, double clicks, the keys, a
//! wheel burst; the map's «Names» segments clicked one by one), the bars' splitters (one in percent through a resize,
//! one whose panel closes under a drag), a MenuButton (a sweep to an item, the keys), the filter bar emptied with
//! Delete and the window resized step by step.
//! Every gesture is a sequence of events with a frame between them, and is followed by a check of what it changed.
//!
//! Two tests, each on a Kit of its own (its own thread, so its own headless platform): the second starts at the
//! smallest window, where the page scrolls both ways, and drags the table's columns from their defaults again.
//!
//! `DISKDOME_KIT_SHOTS=<folder>` also saves a shot after each part, for a look.

#![cfg(feature = "kit")]

mod support;

use std::collections::BTreeSet;
use std::time::Duration;

use diskdome_ui::generated::{
    FileTypesApi, KitBarsData, KitColumns, KitMenuData, KitSearch, KitTableData, KitTreemapData,
    KitWindow, Size, TableRow, Theme, ThemeMode, TreemapRect,
};
use diskdome_ui::kit_table::{KIT_ROWS, ONLINE_FILE};
use diskdome_ui::{kit, table_cells};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{bubble, named, only};
use dome_ui_headless::lengths::near;
use dome_ui_headless::waits::{PAST_DOUBLE_CLICK, PAST_FAST, PAST_TOOLTIP_DELAY};
use i_slint_backend_testing::{AccessibleRole, ElementHandle, ElementQuery};
use slint::platform::Key;
use slint::{ComponentHandle, LogicalPosition, Model, ModelRc};
use support::kit::on_kit_thread;

/// The window at its preferred size, its minimum and a larger one (`docs/slint.md` › Sizes and density: `window-w` ×
/// `window-h`, `window-min-w` × `window-min-h`).
const WIDTH: u32 = 1280;
const HEIGHT: u32 = 800;
const MIN_WIDTH: u32 = 960;
const MIN_HEIGHT: u32 = 600;
const LARGE: (u32, u32) = (1600, 1000);
/// A window shorter than the Table's section, so the page scrolls up and down around it, and wide enough for its live
/// table at its full width (the table's right edge at 970: the page's 16, the caption's 112 and 16, the table's 826).
const TALL_TABLE: (u32, u32) = (1000, 600);
/// Every section fits the smallest window, so the page scrolls sideways only in a window narrower than the Kit's own
/// minimum, which the off-screen window allows: here narrower than the Dialog sections' widest sample, the large
/// dialog's row (`DIALOG_PAGE`: the page's 2 × 16, the caption's 112 and 16, the frame's 680 and 2 × 16).
const NARROW: (u32, u32) = (840, 600);
const DIALOG_PAGE: f32 = 872.0;
/// `docs/slint.md` › Sizes and density at normal density: a control, a table's header and row, a panel header
/// (`tabbar`), a menu row.
const CONTROL: f32 = 28.0;
const HEADER: f32 = 24.0;
const ROW: f32 = 22.0;
const TABBAR: f32 = 28.0;
const MENU_ROW: f32 = 24.0;
/// The Kit's sections are padded by `space-16`; the map and the side panel (`side-panel`, 300) have `space-8` between
/// them.
const KIT_PAD: f32 = 16.0;
const MAP_GAP: f32 = 8.0;
const SIDE_PANEL: f32 = 300.0;
/// The live table's columns (§ 4.9, `src/table_columns.rs`): Name takes the room the others leave.
const COLUMNS: [(&str, f32); 6] = [
    ("Name", 300.0),
    ("Size", 100.0),
    ("Files", 80.0),
    ("Modified", 128.0),
    ("Attributes", 76.0),
    ("% of the folder", 120.0),
];
/// The live table shows 12 rows (`kit-table-section.slint`).
const PAGE: i32 = 12;
/// `crates/dome-ui/ui/components/table/table.slint`: a grip is a 6 px handle on a column's right edge; a press 3 px
/// inside the edge is on it.
const GRIP_INSET: f32 = 3.0;
/// How far the grip, the header and the scroll bar's thumb are dragged.
const WIDEN: f32 = 30.0;
const HEADER_MOVE: f32 = 150.0;
const THUMB_MOVE: f32 = 100.0;
/// The live table's width: its columns and the Columns… button (22); its scroll bar (`scrollbar`) at its right edge.
const TABLE_WIDTH: f32 = 826.0;
const SCROLL_BAR: f32 = 10.0;
/// One notch of a mouse wheel (Slint's winit backend: 60 px), and how many a quick turn sends.
const NOTCH: f32 = 60.0;
const BURST: u32 = 5;
/// How many moves a drag, a sweep or a corner drag of the window takes, a frame after each.
const STEPS: u32 = 15;
/// The Kit's rows glide in `Motion.fast` (90 ms); well past it, the glide's last frame drawn.
const GLIDE_DONE: Duration = Duration::from_millis(400);
/// Past the page bars' stay after a scroll (`scrollbar-linger`, 1 s) and their fade, three times over.
const BARS_GONE: Duration = Duration::from_millis(3000);
/// How many wheel bursts the page may take to bring the actions sample into the window.
const PAGE_TURNS: u32 = 10;
/// Notches that take the page far below the end of the one section a search leaves: 3000 px.
const FAR_DOWN: u32 = 50;
/// The map's height (`dialog-sm`).
const MAP_HEIGHT: f32 = 400.0;
/// How many parts the sweep over the map is read in.
const SWEEP_PARTS: u32 = 8;
/// The «Names» segments under the map and the most names each gives (`docs/screens.md` § 4.4 «Names»).
const NAMES_CAPS: [(&str, usize); 4] = [("None", 0), ("Few", 64), ("Many", 260), ("All", 700)];
/// From a MenuButton's bottom edge to its menu's first row: `popup-gap` 4, the frame's 1 px edge, `menu-pad` 4. A
/// separator row is the hairline and `space-4` on each side.
const MENU_FIRST_ROW: f32 = 9.0;
const SEPARATOR: f32 = 9.0;
/// The top of «Name» in the Kit's «More» menu, from its first row: Open, Show in File Explorer, a separator, the «Sort
/// by» title, Size.
const NAME_ROW: f32 = 4.0 * MENU_ROW + SEPARATOR;
/// A point inside a menu's rows, away from its frame.
const MENU_X: f32 = 40.0;
/// A point inside the Name of a row, in the Table and in the side panel.
const NAME_X: f32 = 60.0;
/// `crates/dome-ui/ui/components/table/table.slint`: a number column never narrower than 72, a count (Files) 48, a date
/// 88, a percent 116.
const NUMBER_MIN: f32 = 72.0;
const COUNT_MIN: f32 = 48.0;
const DATE_MIN: f32 = 88.0;
const PERCENT_MIN: f32 = 116.0;
/// How far Size is widened so the live table's columns scroll sideways.
const PAST_THE_TABLE: f32 = 300.0;

/// The prefix of this test's shots (`Headless::save_shot`).
const SHOTS: &str = "gestures";

fn at(point: LogicalPosition, dx: f32, dy: f32) -> (f32, f32) {
    (point.x + dx, point.y + dy)
}

/// Resizes the window from its size to `to` in `STEPS` steps, a frame after each, as a corner dragged.
fn drag_corner(headless: &mut Headless, to: (u32, u32)) {
    let (width, height) = headless.size();
    let lerp = |from: usize, to: u32, step: u32| {
        let from = from as f32;
        (from + (to as f32 - from) * step as f32 / STEPS as f32).round() as u32
    };
    for step in 1..=STEPS {
        headless.resize(lerp(width, to.0, step), lerp(height, to.1, step));
        headless.frame();
    }
    headless.settle();
}

/// Replaces the Kit's search with `query` by the keys: Ctrl+A selects the field's text, Backspace clears it, typing
/// fills it.
fn search(headless: &mut Headless, kit: &KitWindow, query: &str) {
    headless.click(
        kit.get_search_at().x + NAME_X,
        kit.get_search_at().y + CONTROL / 2.0,
    );
    headless.frame();
    headless.press_text_with(Key::Control, "a");
    headless.press_key(Key::Backspace);
    headless.frame();
    headless.type_keys(query);
    headless.settle();
    assert_eq!(kit.global::<KitSearch>().get_query(), query);
}

fn columns(kit: &KitWindow) -> Vec<(String, f32)> {
    kit.global::<KitColumns>()
        .get_columns()
        .iter()
        .map(|column| (column.title.to_string(), column.width))
        .collect()
}

fn table_said(kit: &KitWindow) -> String {
    kit.global::<KitTableData>().get_said().to_string()
}

fn map_said(kit: &KitWindow) -> String {
    kit.global::<KitTreemapData>().get_said().to_string()
}

fn menu_checked(kit: &KitWindow, id: &str) -> bool {
    kit.global::<KitMenuData>()
        .get_menu()
        .iter()
        .any(|entry| entry.id == id && entry.checked)
}

#[test]
fn the_kit_answers_a_users_gestures() {
    on_kit_thread(|| {
        let (mut headless, kit) = open_kit();
        kit_page(&mut headless, &kit);
        column_drags(&mut headless, &kit);
        cells_follow_columns(&mut headless, &kit);
        sort_follows_its_column(&mut headless, &kit);
        table(&mut headless, &kit);
        row_actions(&mut headless, &kit);
        treemap(&mut headless, &kit);
        side_panel(&mut headless, &kit);
        map_names(&mut headless, &kit);
        bar_splitters(&mut headless, &kit);
        menu(&mut headless, &kit);
        filter_bar(&mut headless, &kit);
        window_resized(
            &mut headless,
            &kit,
            &[(LARGE, "large"), ((WIDTH, HEIGHT), "back")],
        );
        tips_and_fits(&mut headless, &kit);
    });
}

/// A small window: the page follows it down to the shown sections' minimum (the sections the search hides take no
/// width). At the smallest window the map and the side panel fit, and so does the whole Kit; in a page that scrolls up
/// and down the table's drags stay with the table; below the Kit's minimum (`NARROW`) the page scrolls sideways too and
/// its sideways bar moves it.
#[test]
fn the_kit_page_fits_the_window_and_leaves_the_tables_drags_to_the_table() {
    on_kit_thread(|| {
        let (mut headless, kit) = open_kit();
        rows_use_the_room(&mut headless, &kit, true);
        window_resized(&mut headless, &kit, &[((MIN_WIDTH, MIN_HEIGHT), "min")]);
        rows_use_the_room(&mut headless, &kit, false);
        whole_kit_fits(&mut headless, &kit);
        drag_corner(&mut headless, TALL_TABLE);
        search(&mut headless, &kit, "14 million");
        column_drags(&mut headless, &kit);
        thumb_drag(&mut headless, &kit);
        drag_corner(&mut headless, NARROW);
        search(&mut headless, &kit, "Dialog");
        page_sideways(&mut headless, &kit);
        page_corner(&mut headless, &kit);
    });
}

/// The rows of samples (`KitWrap`) use the room the window gives the page: at the preferred size the written filters'
/// three fields and the «plain, header, cut» cards sit on one line each; at the smallest window they wrap, and the
/// whole Kit still fits it (`whole_kit_fits`).
fn rows_use_the_room(headless: &mut Headless, kit: &KitWindow, wide: bool) {
    let size = if wide { "wide" } else { "min" };
    search(headless, kit, "");
    assert_eq!(
        (kit.get_filters_one_line(), kit.get_cards_one_line()),
        (wide, wide),
        "one line each only in a {size} window"
    );
    for (query, name) in [("written filters", "filters"), ("Card", "cards")] {
        search(headless, kit, query);
        headless.save_shot(SHOTS, &format!("wraps-{name}-{size}"));
    }
}

/// The Kit off screen at its preferred size, the tokens the test counts with checked.
fn open_kit() -> (Headless, KitWindow) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let kit = kit::open().expect("the Kit compiles");
    // The figures are checked with English separators whatever the PC's language is: a language is chosen once a
    // component exists, and the Kit read the PC's as it opened.
    slint::select_bundled_translation("en").expect("English is the source");
    table_cells::follow_language(&kit);
    kit.show().expect("the Kit shows off screen");
    headless.settle();
    let size = kit.global::<Size>();
    assert_eq!(
        (size.get_window_w(), size.get_window_h()),
        (WIDTH as f32, HEIGHT as f32)
    );
    assert_eq!(
        (size.get_window_min_w(), size.get_window_min_h()),
        (MIN_WIDTH as f32, MIN_HEIGHT as f32)
    );
    assert_eq!(
        [size.get_control(), size.get_header_row(), size.get_row()],
        [CONTROL, HEADER, ROW]
    );
    assert_eq!(
        [
            size.get_tabbar(),
            size.get_menu_item(),
            size.get_side_panel()
        ],
        [TABBAR, MENU_ROW, SIDE_PANEL]
    );
    (headless, kit)
}

/// The Kit's own page: a wheel burst scrolls it by the wheel's pixels and back; the search field takes typing, a
/// typo and its Backspaces, and keeps only the matching section; a page scrolled far down stops at the shorter page's
/// end.
fn kit_page(headless: &mut Headless, kit: &KitWindow) {
    let middle = (WIDTH as f32 / 2.0, HEIGHT as f32 / 2.0);
    headless.wheel_burst(middle.0, middle.1, -NOTCH, BURST);
    headless.settle();
    assert_eq!(
        kit.get_page_y(),
        -NOTCH * BURST as f32,
        "the wheel scrolls the Kit by its pixels"
    );
    headless.wheel_burst(middle.0, middle.1, NOTCH, BURST);
    headless.settle();
    assert_eq!(kit.get_page_y(), 0.0, "and back to the top");

    // Far down the page (over the captions, where no sample takes the wheel), then a search typed key after key, which
    // applies as it is typed and leaves the page much shorter. Every prefix of «14 million» matches the Table's section,
    // so the page never empties on the way: the typo below matches nothing, which leaves no room and sends the page to
    // the top.
    let caption = (KIT_PAD + MAP_GAP, HEIGHT as f32 / 2.0);
    headless.wheel_burst(caption.0, caption.1, -NOTCH, FAR_DOWN);
    headless.settle();
    assert_eq!(
        kit.get_page_y(),
        -NOTCH * FAR_DOWN as f32,
        "the wheel over the captions scrolls the page"
    );
    search(headless, kit, "14 million");

    // The page stops at the end of what the search left, with no empty band under it, and stays there at the next
    // pointer move.
    let end = (HEIGHT as f32 - kit.get_full_height()).min(0.0);
    assert!(
        near(kit.get_page_y(), end),
        "the page stops at the end of the shorter page: {} against {end}",
        kit.get_page_y()
    );
    headless.hover(caption.0, caption.1);
    headless.settle();
    assert!(
        near(kit.get_page_y(), end),
        "and stays there at the next move: {} against {end}",
        kit.get_page_y()
    );

    // The field takes a typo and its Backspaces; Enter, the search applied, brings the page back to the top.
    headless.press_text_with(Key::Control, "a");
    headless.press_key(Key::Backspace);
    headless.frame();
    headless.type_keys("14 milion");
    for _ in 0..3 {
        headless.press_key(Key::Backspace);
        headless.frame();
    }
    headless.type_keys("lion");
    headless.settle();
    assert_eq!(kit.global::<KitSearch>().get_query(), "14 million");
    headless.key(Key::Return);
    assert_eq!(kit.get_page_y(), 0.0, "Enter brings it back to the top");
    assert!(
        kit.get_table_at().y < HEIGHT as f32 / 2.0,
        "only the Table's section is left, at the top"
    );
    headless.save_shot(SHOTS, "search");
}

fn row_y(slot: i32) -> f32 {
    HEADER + slot as f32 * ROW + ROW / 2.0
}

/// The live table's columns dragged move after move: a grip, then a header.
fn column_drags(headless: &mut Headless, kit: &KitWindow) {
    let data = kit.global::<KitTableData>();
    let expected: Vec<(String, f32)> = COLUMNS
        .iter()
        .map(|&(title, width)| (title.to_owned(), width))
        .collect();
    assert_eq!(columns(kit), expected, "the columns as Rust gives them");
    assert_eq!(
        data.get_sample_room() + kit.global::<Size>().get_table_columns_button(),
        TABLE_WIDTH
    );
    let table = kit.get_table_at();
    let header_y = HEADER / 2.0;

    // Size's grip, dragged 30 px right: Size widens by 30 and Name, the stretch column, gives them up.
    let grip = COLUMNS[0].1 + COLUMNS[1].1 - GRIP_INSET;
    headless.drag(
        at(table, grip, header_y),
        at(table, grip + WIDEN, header_y),
        STEPS,
    );
    headless.settle();
    let widths: Vec<f32> = columns(kit).iter().map(|&(_, width)| width).collect();
    assert_eq!(
        widths[..2],
        [COLUMNS[0].1 - WIDEN, COLUMNS[1].1 + WIDEN],
        "the grip follows the drag to its end"
    );

    // Files' header dragged 150 px right: its centre passes Modified's middle and not Attributes', so it lands after
    // Modified.
    let files_x = widths[0] + widths[1] + NAME_X / 2.0;
    headless.drag(
        at(table, files_x, header_y),
        at(table, files_x + HEADER_MOVE, header_y),
        STEPS,
    );
    headless.settle();
    assert_eq!(
        titles(kit),
        [
            "Name",
            "Size",
            "Modified",
            "Files",
            "Attributes",
            "% of the folder"
        ],
        "the dragged header lands where it was let go"
    );
    assert_eq!(
        kit.global::<KitColumns>().get_drop_slot(),
        -1,
        "and the drop line is gone"
    );
    headless.save_shot(SHOTS, "table-columns");
}

/// The texts of the first row's cells, as the table draws them under its headers, one per shown column.
fn first_row_cells(rows: &ModelRc<TableRow>) -> Vec<String> {
    rows.row_data(0)
        .expect("a first row")
        .cells
        .iter()
        .map(|cell| cell.text.to_string())
        .collect()
}

/// How wide the text drawn in the first row under the column `title` is: the same text is as wide wherever it is
/// drawn, so it says which cell the table draws there.
fn first_row_ink(headless: &Headless, kit: &KitWindow, title: &str) -> usize {
    let table = kit.get_table_at();
    let shown = columns(kit);
    let column = shown
        .iter()
        .position(|(shown, _)| shown == title)
        .expect("the column is shown");
    let left = (table.x + shown[..column].iter().map(|&(_, width)| width).sum::<f32>()) as usize;
    let right = left + shown[column].1 as usize;
    let top = (table.y + HEADER) as usize;
    // Inside the cell's edges: one pixel in from each, where nothing is drawn.
    let ground = headless.pixel(left + 1, top + 1);
    let (start, end) = headless
        .ink_columns(left + 1..right - 1, top + 1..top + ROW as usize - 1, ground)
        .expect("the cell shows a text");
    end - start
}

/// After `column_drags`, the cells moved with their columns; then Size is hidden from «Columns…» (a right click on its
/// header, ↓ past the disabled Name to Size, Enter, Esc) and its cells go from every table of the section.
fn cells_follow_columns(headless: &mut Headless, kit: &KitWindow) {
    let data = kit.global::<KitTableData>();
    // Row 0 of the fake drive (`src/kit_table.rs`): 2 TB shown as 1.82 TB, 0 files, January 1st, «A», 0 %.
    let (name, size, modified, files, attributes, share) = (
        "file-00000000.dat",
        "1.82",
        "2026-01-01 00:00",
        "0",
        "A",
        "0.0%",
    );
    assert_eq!(
        first_row_cells(&data.get_rows()),
        [name, size, modified, files, attributes, share],
        "under «Modified» its date, under «Files» the count"
    );
    let date_ink = first_row_ink(headless, kit, "Modified");
    assert_eq!(data.get_sort_column(), 1, "the Kit starts sorted on Size");

    // Size, the second item of the menu.
    tick_column(headless, kit, 2);
    assert_eq!(
        titles(kit),
        ["Name", "Modified", "Files", "Attributes", "% of the folder"],
        "«Columns…» hides Size"
    );
    assert_eq!(
        data.get_sort_column(),
        -1,
        "the sort arrow goes with its hidden column"
    );
    assert_eq!(
        first_row_cells(&data.get_rows()),
        [name, modified, files, attributes, share],
        "a hidden column's cells go with it"
    );
    assert_eq!(
        first_row_ink(headless, kit, "Modified"),
        date_ink,
        "the table draws them again: the date under «Modified», not the size"
    );
    // The tree's sample has only a name and a size: its first row keeps the name, and an empty cell for each other
    // shown column.
    assert_eq!(
        first_row_cells(&data.get_tree_rows()),
        ["Projects", "", "", "", ""],
        "the tree's cells follow the same columns"
    );
    headless.save_shot(SHOTS, "table-cells");
}

/// The shown columns' titles, in order.
fn titles(kit: &KitWindow) -> Vec<String> {
    columns(kit).into_iter().map(|(title, _)| title).collect()
}

/// Ticks the `item`-th item of «Columns…» (1 = Name, disabled; then the columns in the menu's order) as a user does:
/// a right click on the Name's header, ↓ to the item, Enter; the menu stays open after a tick, Esc closes it.
fn tick_column(headless: &mut Headless, kit: &KitWindow, item: usize) {
    let header = at(kit.get_table_at(), NAME_X, HEADER / 2.0);
    headless.right_click(header.0, header.1);
    headless.settle();
    for _ in 0..item {
        headless.press_key(Key::DownArrow);
        headless.frame();
    }
    headless.press_key(Key::Return);
    headless.settle();
    headless.press_key(Key::Escape);
    headless.settle();
    // The menu fades out (`Motion.fast`); until it is gone its popup takes the next click.
    headless.wait(PAST_FAST);
}

/// The middle of the shown column `title`, from the table's left edge.
fn middle_of(kit: &KitWindow, title: &str) -> f32 {
    let shown = columns(kit);
    let column = shown
        .iter()
        .position(|(shown, _)| shown == title)
        .expect("the column is shown");
    shown[..column].iter().map(|&(_, width)| width).sum::<f32>() + shown[column].1 / 2.0
}

/// The Kit is sorted on Size; Size, hidden by `cells_follow_columns`, is shown again at the right end, a column before
/// it is hidden, and its header is dragged move after move to land after Files: the arrow stays on Size every time.
fn sort_follows_its_column(headless: &mut Headless, kit: &KitWindow) {
    let data = kit.global::<KitTableData>();
    // The menu lists the columns in their order, Size still second: hidden columns keep their place.
    tick_column(headless, kit, 2);
    assert_eq!(
        titles(kit),
        [
            "Name",
            "Modified",
            "Files",
            "Attributes",
            "% of the folder",
            "Size"
        ],
        "Size is shown again, at the right end"
    );
    assert_eq!(data.get_sort_column(), 5, "and its arrow with it");

    // Size went to the end of the menu too: Modified is now second.
    tick_column(headless, kit, 2);
    assert_eq!(
        titles(kit),
        ["Name", "Files", "Attributes", "% of the folder", "Size"],
        "«Columns…» hides Modified, before Size"
    );
    assert_eq!(data.get_sort_column(), 4, "the arrow stays on Size");

    // Size's header dragged left until its centre is between Files' middle and Attributes': it lands after Files.
    let table = kit.get_table_at();
    let from = middle_of(kit, "Size");
    let to = (middle_of(kit, "Files") + middle_of(kit, "Attributes")) / 2.0;
    headless.drag(
        at(table, from, HEADER / 2.0),
        at(table, to, HEADER / 2.0),
        STEPS,
    );
    headless.settle();
    assert_eq!(
        titles(kit),
        ["Name", "Files", "Size", "Attributes", "% of the folder"],
        "the dragged header lands after Files"
    );
    assert_eq!(data.get_sort_column(), 2, "the arrow moves with Size");
    headless.save_shot(SHOTS, "table-sort");
}

/// The live table's scroll bar thumb, at the top of the bar under the header, dragged down move after move: the rows
/// follow, the Kit does not move.
fn thumb_drag(headless: &mut Headless, kit: &KitWindow) {
    let table = kit.get_table_at();
    assert!(
        table.x + TABLE_WIDTH <= headless.size().0 as f32,
        "the table's scroll bar is in the window"
    );
    let page = kit.get_page_y();
    let bar_x = TABLE_WIDTH - SCROLL_BAR / 2.0;
    headless.drag(
        at(table, bar_x, HEADER + SCROLL_BAR / 2.0),
        at(table, bar_x, HEADER + THUMB_MOVE),
        STEPS,
    );
    headless.wait(GLIDE_DONE);
    assert!(
        kit.get_table_first_row() > 0,
        "the thumb scrolls the rows: first row {}",
        kit.get_table_first_row()
    );
    assert_eq!(kit.get_page_y(), page, "the Kit stays where it was");
    headless.save_shot(SHOTS, "table-thumb");
}

/// The page's sideways bar, along the window's bottom edge, dragged right move after move: the page scrolls to its
/// end, the window less the shown section's minimum, and not up or down.
fn page_sideways(headless: &mut Headless, kit: &KitWindow) {
    let (width, height) = headless.size();
    let page_y = kit.get_page_y();
    let bar_y = height as f32 - SCROLL_BAR / 2.0;
    headless.drag((NAME_X, bar_y), (NAME_X + HEADER_MOVE, bar_y), STEPS);
    headless.settle();
    assert_eq!(
        kit.get_page_x(),
        width as f32 - DIALOG_PAGE,
        "the sideways bar scrolls the page to its end"
    );
    assert_eq!(kit.get_page_y(), page_y, "and not up or down");
    headless.save_shot(SHOTS, "page-sideways");
}

/// After `page_sideways` the page scrolls both ways: a wheel notch shows the down bar too. Each bar stops short of the
/// other, so the window's corner square under both holds neither: it reads the same while they show and once they
/// have faded, while the sideways bar's own end, just left of the corner, does change.
fn page_corner(headless: &mut Headless, kit: &KitWindow) {
    let (width, height) = headless.size();
    let page_y = kit.get_page_y();
    // The caption column: the page's own ground, no sample under the pointer.
    let ground = (KIT_PAD, height as f32 / 2.0);
    headless.wheel(ground.0, ground.1, -NOTCH);
    headless.settle();
    assert!(kit.get_page_y() < page_y, "the wheel scrolls the page down");
    // The pointer on the sideways bar keeps it shown; the down bar shows for a while after the wheel. The thumbs ease
    // to their size (`Motion.base`) before the corner is read.
    headless.hover(NAME_X, height as f32 - SCROLL_BAR / 2.0);
    headless.wait(GLIDE_DONE);
    headless.save_shot(SHOTS, "page-corner");

    let bar = SCROLL_BAR as usize;
    let corner = || (width - bar..width, height - bar..height);
    let bar_end = || (width - 3 * bar..width - bar, height - bar..height);
    let shown_corner = headless.pixels_in(corner().0, corner().1);
    let shown_end = headless.pixels_in(bar_end().0, bar_end().1);
    headless.hover(ground.0, ground.1);
    headless.wait(BARS_GONE);
    assert_ne!(
        headless.pixels_in(bar_end().0, bar_end().1),
        shown_end,
        "the sideways bar showed, then faded"
    );
    assert_eq!(
        headless.pixels_in(corner().0, corner().1),
        shown_corner,
        "neither bar runs into the corner"
    );
}

/// The whole Kit at the smallest window, no search: every section gives way (its samples wrap, a bar at the smallest
/// window scrolls in its own frame, the tables narrow), so the page's sideways bar has nothing to move. A shot of the
/// sections that gave way.
fn whole_kit_fits(headless: &mut Headless, kit: &KitWindow) {
    search(headless, kit, "");
    let (width, height) = headless.size();
    assert_eq!((width, height), (MIN_WIDTH as usize, MIN_HEIGHT as usize));
    let bar_y = height as f32 - SCROLL_BAR / 2.0;
    headless.drag((NAME_X, bar_y), (NAME_X + HEADER_MOVE, bar_y), STEPS);
    headless.settle();
    assert_eq!(
        kit.get_page_x(),
        0.0,
        "the whole Kit fits the smallest window"
    );
    for (query, name) in [
        ("Dialog", "min-dialogs"),
        ("smallest window", "min-bars"),
        ("PanelHeader", "min-panel-header"),
        ("Card", "min-cards"),
        ("14 million", "min-table"),
    ] {
        search(headless, kit, query);
        headless.save_shot(SHOTS, name);
    }
}

/// The live table: a wheel burst down and up, a click, a double click, the arrows with and without Shift, End and
/// Home.
fn table(headless: &mut Headless, kit: &KitWindow) {
    let data = kit.global::<KitTableData>();
    let table = kit.get_table_at();

    // A wheel burst over the rows: 5 notches are 300 px, 13 rows of 22 and 14 px; the table moves, the Kit does not.
    let page = kit.get_page_y();
    let rows_at = at(table, NAME_X, row_y(5));
    headless.wheel_burst(rows_at.0, rows_at.1, -NOTCH, BURST);
    headless.wait(GLIDE_DONE);
    let moved = NOTCH * BURST as f32;
    assert_eq!(
        kit.get_table_first_row(),
        (moved / ROW).floor() as i32,
        "the burst moves the rows by all of its pixels"
    );
    assert_eq!(kit.get_page_y(), page, "the Kit stays where it was");
    headless.save_shot(SHOTS, "table-wheel");
    headless.wheel_burst(rows_at.0, rows_at.1, NOTCH, BURST);
    headless.wait(GLIDE_DONE);
    assert_eq!(kit.get_table_first_row(), 0, "and back up");

    // A click selects one row; a double click on another selects it and opens it.
    let click = at(table, NAME_X, row_y(2));
    headless.click(click.0, click.1);
    headless.settle();
    assert_eq!(table_said(kit), "Only on row 2: 1 selected");
    headless.wait(PAST_DOUBLE_CLICK);
    let double = at(table, NAME_X, row_y(4));
    headless.double_click(double.0, double.1);
    headless.settle();
    assert_eq!(table_said(kit), "opened row 4");
    let rows = data.get_rows();
    let selected = |row: usize| rows.row_data(row).is_some_and(|row| row.selected);
    assert!(
        selected(4) && !selected(2),
        "the double click's row is the only one selected"
    );

    // The keys (§ 6.2): ↓ moves the selection, Shift+↓ extends it, End and Home reach the ends.
    for _ in 0..3 {
        headless.press_key(Key::DownArrow);
        headless.frame();
    }
    assert_eq!(table_said(kit), "Only on row 7: 1 selected");
    for _ in 0..2 {
        headless.press_key_with(Key::Shift, Key::DownArrow);
        headless.frame();
    }
    assert_eq!(table_said(kit), "Extend on row 9: 3 selected");
    headless.press_key(Key::End);
    headless.wait(GLIDE_DONE);
    let last = i32::try_from(KIT_ROWS).expect("the Kit's rows fit an i32") - 1;
    assert_eq!(table_said(kit), format!("Only on row {last}: 1 selected"));
    assert_eq!(kit.get_table_first_row(), last + 1 - PAGE);
    headless.save_shot(SHOTS, "table-end");
    headless.press_key(Key::Home);
    headless.wait(GLIDE_DONE);
    assert_eq!(kit.get_table_first_row(), 0);
}

/// The button named `label` in the Kit, which must be the only one, and its middle.
fn kit_button(kit: &KitWindow, label: &str) -> (ElementHandle, (f32, f32)) {
    let found = only(kit, label, AccessibleRole::Button);
    let middle = centre(&found);
    (found, middle)
}

fn actions_said(kit: &KitWindow) -> String {
    kit.global::<KitTableData>().get_action_said().to_string()
}

/// The rows the actions sample holds selected.
fn actions_selected(kit: &KitWindow) -> Vec<usize> {
    let rows = kit.global::<KitTableData>().get_action_rows();
    (0..rows.row_count())
        .filter(|&row| rows.row_data(row).is_some_and(|row| row.selected))
        .collect()
}

/// The Table's actions column in the Kit's scrolling page (`crates/dome-ui/ui/components/table/table.slint`): the page
/// scrolls to it under the wheel; a row's actions show under the pointer, a click runs one without selecting, the «…»
/// opens the menu and the keys choose in it, a disabled action runs nothing; the keys reach the actions from a row and
/// run them, and the row's own menu still opens. Then again in the light theme at compact density.
fn row_actions(headless: &mut Headless, kit: &KitWindow) {
    // The names the test looks for are the table's English ones, whatever this PC's language.
    slint::select_bundled_translation("en").expect("English is the source");
    // The sample sits low in the Table's section: the wheel over the page's captions brings it whole into the window.
    let caption = (KIT_PAD + MAP_GAP, HEIGHT as f32 / 2.0);
    let rows = i32::try_from(kit.global::<KitTableData>().get_action_rows().row_count())
        .expect("a few rows");
    let bottom = |kit: &KitWindow| kit.get_table_actions_at().y + HEADER + rows as f32 * ROW;
    for _ in 0..PAGE_TURNS {
        if bottom(kit) < HEIGHT as f32 {
            break;
        }
        headless.wheel_burst(caption.0, caption.1, -NOTCH, BURST);
        headless.wait(GLIDE_DONE);
    }
    assert!(
        bottom(kit) < HEIGHT as f32,
        "the wheel brings the sample into the window"
    );
    for (theme, compact, name) in [
        (ThemeMode::Dark, false, "dark"),
        (ThemeMode::Light, true, "light-compact"),
    ] {
        kit.global::<Theme>().set_mode(theme);
        kit.global::<Size>().set_compact(compact);
        headless.wait(GLIDE_DONE);
        actions_in_page(headless, kit, name);
    }
    kit.global::<Theme>().set_mode(ThemeMode::Dark);
    kit.global::<Size>().set_compact(false);
    headless.settle();
}

fn actions_in_page(headless: &mut Headless, kit: &KitWindow, theme: &str) {
    let row = kit.global::<Size>().get_row();
    let header = kit.global::<Size>().get_header_row();
    let table = kit.get_table_actions_at();
    let name = |slot: usize| {
        (
            table.x + NAME_X,
            table.y + header + slot as f32 * row + row / 2.0,
        )
    };
    // Left of the table, on the captions' side of the page, level with a row.
    let beside = |slot: usize| (KIT_PAD + MAP_GAP, name(slot).1);
    let selected = actions_selected(kit);

    // The pointer on a row shows its actions; a click on one runs it, and the selection stays as it was.
    let report = name(0);
    headless.sweep(beside(0), report, STEPS);
    headless.settle();
    headless.save_shot(SHOTS, &format!("actions-hover-{theme}"));
    let (_, open) = kit_button(kit, "Open, report.pdf");
    headless.sweep(report, open, STEPS);
    headless.click(open.0, open.1);
    headless.settle();
    assert_eq!(actions_said(kit), "open on row 0, column 2");
    assert_eq!(
        actions_selected(kit),
        selected,
        "running an action selects nothing"
    );

    // The «…» opens the menu with every action; the keys walk it and Enter runs one.
    headless.wait(PAST_DOUBLE_CLICK);
    let (more, at_more) = kit_button(kit, "More actions, report.pdf");
    headless.sweep(open, at_more, STEPS);
    headless.click(at_more.0, at_more.1);
    headless.settle();
    assert_eq!(
        more.accessible_expanded(),
        Some(true),
        "the «…» says its menu is open"
    );
    headless.wait(GLIDE_DONE);
    headless.save_shot(SHOTS, &format!("actions-menu-{theme}"));
    for _ in 0..4 {
        headless.press_key(Key::DownArrow);
        headless.frame();
    }
    headless.press_key(Key::Return);
    // The action runs once the menu has faded out, on the row the menu was opened for.
    headless.wait(PAST_FAST);
    assert_eq!(actions_said(kit), "properties on row 0, column 2");

    // The online-only file's Open is disabled, says why, and a click on it runs nothing.
    headless.wait(PAST_DOUBLE_CLICK);
    let movie = name(ONLINE_FILE);
    headless.sweep(at_more, movie, STEPS);
    headless.settle();
    let (open_movie, at_open) = kit_button(kit, "Open, movie.mkv");
    assert_eq!(open_movie.accessible_enabled(), Some(false));
    assert_eq!(
        open_movie.accessible_description().unwrap_or_default(),
        "Online only: download it first"
    );
    headless.sweep(movie, at_open, STEPS);
    headless.click(at_open.0, at_open.1);
    headless.settle();
    headless.save_shot(SHOTS, &format!("actions-disabled-{theme}"));
    assert_eq!(
        actions_said(kit),
        "properties on row 0, column 2",
        "a disabled action runs nothing"
    );

    // The keys: a click selects a row, → reaches its actions, Enter runs the first, → → the «…», Space opens its
    // menu, Esc closes it and Esc again leaves the actions; Shift+F10 still asks for the row's own menu.
    headless.wait(PAST_DOUBLE_CLICK);
    let photos = name(1);
    headless.sweep(at_open, photos, STEPS);
    headless.click(photos.0, photos.1);
    headless.settle();
    assert_eq!(actions_selected(kit), [1]);
    let away = beside(1);
    headless.sweep(photos, away, STEPS);
    headless.press_key(Key::RightArrow);
    headless.settle();
    headless.save_shot(SHOTS, &format!("actions-cursor-{theme}"));
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(
        actions_said(kit),
        "open on row 1, column 2",
        "→ then Enter runs the first action"
    );
    for _ in 0..2 {
        headless.press_key(Key::RightArrow);
        headless.frame();
    }
    headless.press_key(Key::Space);
    headless.settle();
    let (more, _) = kit_button(kit, "More actions, photos.zip");
    assert_eq!(
        more.accessible_expanded(),
        Some(true),
        "Space on the «…» opens its menu"
    );
    headless.press_key(Key::Escape);
    headless.settle();
    assert_eq!(more.accessible_expanded(), Some(false), "Esc closes it");
    headless.press_key(Key::Escape);
    headless.frame();
    headless.press_key_with(Key::Shift, Key::F10);
    headless.settle();
    assert_eq!(
        actions_said(kit),
        "menu on row 1",
        "Shift+F10 is the row's menu"
    );
    assert_eq!(
        actions_selected(kit),
        [1],
        "the actions left the selection alone"
    );
    headless.wait(PAST_DOUBLE_CLICK);
}

/// The map: a sweep of the pointer across it names what it passes over and nothing once it leaves; a click selects,
/// a double click zooms to the folder, Backspace goes back up.
fn treemap(headless: &mut Headless, kit: &KitWindow) {
    search(headless, kit, "Treemap and side");
    let data = kit.global::<KitTreemapData>();
    let map = kit.get_map_at();
    let width = kit.get_map_width();

    // A screen reader hears one image, named by the map's `label` and described by what it shows; its labels and
    // outlines are not read one by one.
    let images: Vec<ElementHandle> = named(kit, "Map", AccessibleRole::Image);
    assert!(!images.is_empty(), "the map is an image named «Map»");
    let description = data.get_description();
    assert!(!description.is_empty());
    assert_eq!(
        images[0].accessible_description(),
        Some(description),
        "described by what it shows"
    );
    let first_label = data.get_labels().row_data(0).expect("a label").text;
    assert_eq!(
        named(kit, &first_label, AccessibleRole::Text).len(),
        0,
        "its labels are not read one by one"
    );

    let from = at(map, 4.0, 4.0);
    let to = at(map, width - 4.0, MAP_HEIGHT - 4.0);
    let part = |index: u32| {
        let along = index as f32 / SWEEP_PARTS as f32;
        (
            from.0 + (to.0 - from.0) * along,
            from.1 + (to.1 - from.1) * along,
        )
    };
    let mut named = BTreeSet::new();
    headless.hover(from.0, from.1);
    for index in 0..SWEEP_PARTS {
        headless.sweep(part(index), part(index + 1), STEPS);
        let hovered = data.get_hovered().to_string();
        assert!(!hovered.is_empty(), "the pointer is over the map");
        named.insert(hovered);
    }
    assert!(
        named.len() > 2,
        "the sweep names what it passes over: {named:?}"
    );
    headless.save_shot(SHOTS, "map-sweep");
    let gap = at(map, width + MAP_GAP / 2.0, MAP_HEIGHT / 2.0);
    headless.sweep(to, gap, STEPS);
    headless.settle();
    assert_eq!(data.get_hovered(), "", "nothing is named once it leaves");

    let middle = at(map, width / 2.0, MAP_HEIGHT / 2.0);
    headless.click(middle.0, middle.1);
    headless.settle();
    assert_eq!(map_said(kit), "1 selected");
    assert_eq!(data.get_selected_rects().row_count(), 1);
    headless.wait(PAST_DOUBLE_CLICK);
    headless.double_click(middle.0, middle.1);
    headless.settle();
    assert!(
        map_said(kit).starts_with("zoomed to "),
        "a double click zooms to the folder: {}",
        map_said(kit)
    );
    headless.save_shot(SHOTS, "map-zoomed");
    headless.press_key(Key::Backspace);
    headless.settle();
    assert!(
        map_said(kit).starts_with("up to "),
        "Backspace goes back up: {}",
        map_said(kit)
    );

    // Ctrl+wheel zooms in at the pointer and back out, and the page around the map stays.
    headless.wheel_with(Key::Control, middle.0, middle.1, NOTCH);
    headless.settle();
    assert!(
        map_said(kit).starts_with("zoomed to "),
        "Ctrl+wheel forward zooms in: {}",
        map_said(kit)
    );
    assert_eq!(kit.get_map_at(), map, "the page did not scroll");
    headless.wheel_with(Key::Control, middle.0, middle.1, -NOTCH);
    headless.settle();
    assert!(
        map_said(kit).starts_with("up to "),
        "Ctrl+wheel back goes up: {}",
        map_said(kit)
    );

    // Shift+click selects from the anchor to the item clicked, in the map's order.
    headless.wait(PAST_DOUBLE_CLICK);
    headless.click(middle.0, middle.1);
    headless.settle();
    headless.wait(PAST_DOUBLE_CLICK);
    headless.click_with(Key::Shift, from.0, from.1);
    headless.settle();
    assert!(
        data.get_selected_rects().row_count() > 1,
        "Shift+click selects the range: {}",
        map_said(kit)
    );
    headless.wait(PAST_DOUBLE_CLICK);
}

/// The middle of the one splitter named `label` in the Kit.
fn kit_splitter(kit: &KitWindow, label: &str) -> (f32, f32) {
    let found = only(kit, label, AccessibleRole::Slider);
    let (at, size) = (found.absolute_position(), found.size());
    (at.x + size.width / 2.0, at.y + size.height / 2.0)
}

/// The bars section's splitters (`kit-bars-section.slint`): the one in percent keeps the table's part of the Kit's
/// width as the window widens, and moves with it; the side panel that closes closes under a drag past half its minimum,
/// and «Open the panel» opens it again.
fn bar_splitters(headless: &mut Headless, kit: &KitWindow) {
    search(headless, kit, "Splitter");
    let data = kit.global::<KitBarsData>();
    let share = data.get_percent_share();
    let before = kit_splitter(kit, "Resize the table").0;
    drag_corner(headless, LARGE);
    assert!(
        kit_splitter(kit, "Resize the table").0 > before && data.get_percent_share() == share,
        "the splitter in percent keeps its share and follows the wider window"
    );
    drag_corner(headless, (WIDTH, HEIGHT));

    let line = kit_splitter(kit, "Resize the side panel that closes");
    headless.drag(line, (line.0 + SIDE_PANEL, line.1), STEPS);
    headless.settle();
    assert!(
        data.get_panel_closed(),
        "dragged past half its minimum, the side panel closes"
    );
    let (_, open) = kit_button(kit, "Open the panel");
    headless.click(open.0, open.1);
    headless.settle();
    assert!(!data.get_panel_closed(), "«Open the panel» opens it");
}

/// The side panel: a click highlights a row's extension in the map, ↓ the next one, Esc clears it; a double click adds
/// its filter chip, which a click opens and Delete removes; a wheel burst scrolls its rows down and back.
fn side_panel(headless: &mut Headless, kit: &KitWindow) {
    let api = kit.global::<FileTypesApi>();
    let panel = kit.get_panel_at();
    let row_y = |slot: usize| TABBAR + HEADER + slot as f32 * ROW + ROW / 2.0;
    let highlighted = |kit: &KitWindow| {
        map_said(kit)
            .strip_prefix("highlighting ")
            .map(str::to_owned)
    };

    let first = at(panel, NAME_X, row_y(0));
    headless.click(first.0, first.1);
    headless.settle();
    assert!(api.get_highlighted(), "a click highlights its row");
    let top = highlighted(kit).expect("the map says what it highlights");
    assert!(
        kit.global::<KitTreemapData>()
            .get_labels()
            .iter()
            .any(|label| label.faded),
        "the map dims the rest, and its names with it"
    );
    headless.press_key(Key::DownArrow);
    headless.settle();
    let second = highlighted(kit).expect("↓ highlights the next row");
    assert_ne!(second, top);
    headless.save_shot(SHOTS, "panel-highlight");
    headless.press_key(Key::Escape);
    headless.settle();
    assert!(!api.get_highlighted(), "Esc clears the highlight");
    assert_eq!(map_said(kit), "highlight cleared");

    headless.wait(PAST_DOUBLE_CLICK);
    let next = at(panel, NAME_X, row_y(1));
    headless.double_click(next.0, next.1);
    headless.settle();
    assert_eq!(
        map_said(kit),
        format!("filter on {second}"),
        "a double click asks for a filter on its row"
    );
    // § 6.6: the filter shows as a chip in the filter bar, once however often it is asked for.
    let filters = |kit: &KitWindow| kit.global::<KitTreemapData>().get_filters().row_count();
    let (_, chip) = kit_button(kit, &format!("Extension: {second}"));
    assert_eq!(filters(kit), 1);
    headless.wait(PAST_DOUBLE_CLICK);
    headless.double_click(next.0, next.1);
    headless.settle();
    assert_eq!(filters(kit), 1, "the same filter adds no second chip");
    headless.wait(PAST_DOUBLE_CLICK);
    headless.click(chip.0, chip.1);
    headless.settle();
    assert_eq!(
        map_said(kit),
        "would open the Filters panel at chip 0",
        "a click on the chip opens its filter"
    );
    headless.press_key(Key::Delete);
    headless.settle();
    assert_eq!(filters(kit), 0, "Delete on the chip removes it");

    // § 2.1: the panel lists every extension (a real drive has hundreds), so its rows scroll. The fake drive's, three
    // per category, are more than the panel shows (its height less its header, the table's header and the footer row):
    // a wheel burst down brings later rows into the first slot, one up brings the first row back.
    let shown = ((MAP_HEIGHT - TABBAR - HEADER - ROW) / ROW).floor() as usize;
    assert!(
        api.get_rows().row_count() > shown,
        "the fake drive's rows overflow the panel: {} rows, {shown} shown",
        api.get_rows().row_count()
    );
    headless.wait(PAST_DOUBLE_CLICK);
    let rows_at = at(panel, NAME_X, row_y(3));
    headless.wheel_burst(rows_at.0, rows_at.1, -NOTCH, BURST);
    headless.wait(GLIDE_DONE);
    headless.click(first.0, first.1);
    headless.settle();
    assert_ne!(
        highlighted(kit),
        Some(top.clone()),
        "rows that overflow scroll"
    );
    headless.wait(PAST_DOUBLE_CLICK);
    headless.wheel_burst(rows_at.0, rows_at.1, NOTCH, BURST);
    headless.wait(GLIDE_DONE);
    headless.click(first.0, first.1);
    headless.settle();
    assert_eq!(
        highlighted(kit),
        Some(top),
        "scrolled back, the first row is on top again"
    );
    headless.press_key(Key::Escape);
    headless.settle();
}

/// § 4.4 «Names», clicked segment by segment under the map: None takes every name away, Few, Many and All give more and
/// more, each within its cap, inside the map and never overlapping one another; Many, the default, comes back last.
fn map_names(headless: &mut Headless, kit: &KitWindow) {
    search(headless, kit, "Treemap and side");
    let data = kit.global::<KitTreemapData>();
    let map = data.get_buffer().size();
    let mut counts = Vec::new();
    for (segment, cap) in NAMES_CAPS {
        let (x, y) = centre(&names_segment(kit, segment));
        headless.click(x, y);
        headless.settle();
        let labels: Vec<TreemapRect> = data.get_labels().iter().map(|label| label.rect).collect();
        assert!(labels.len() <= cap, "{} names with {segment}", labels.len());
        for (i, a) in labels.iter().enumerate() {
            assert!(
                a.x >= 0
                    && a.y >= 0
                    && a.width > 0
                    && a.height > 0
                    && a.x + a.width <= map.width as i32
                    && a.y + a.height <= map.height as i32,
                "{segment}: {a:?} inside the map"
            );
            for b in &labels[i + 1..] {
                let apart = a.x + a.width <= b.x
                    || b.x + b.width <= a.x
                    || a.y + a.height <= b.y
                    || b.y + b.height <= a.y;
                assert!(apart, "{segment}: {a:?} overlaps {b:?}");
            }
        }
        headless.save_shot(SHOTS, &format!("names-{segment}"));
        counts.push(labels.len());
    }
    let [none, few, many, all] = counts[..] else {
        panic!("one count per segment: {counts:?}");
    };
    assert_eq!(none, 0, "None names nothing");
    assert!(
        0 < few && few < many && many <= all,
        "more names segment after segment: {counts:?}"
    );
    let (x, y) = centre(&names_segment(kit, "Many"));
    headless.click(x, y);
    headless.settle();
    assert_eq!(data.get_labels().row_count(), many, "back to the default");
}

/// The segment named `segment` of the map's «Names» control: other samples of the Kit name their segments alike.
fn names_segment(kit: &KitWindow, segment: &str) -> ElementHandle {
    let group = ElementQuery::from_root(kit)
        .match_accessible_role(AccessibleRole::RadioGroup)
        .match_accessible_label("Names")
        .find_first()
        .expect("the map's «Names» control");
    group
        .query_descendants()
        .match_accessible_role(AccessibleRole::RadioButton)
        .match_accessible_label(segment)
        .find_first()
        .expect("a «Names» segment")
}

/// The middle of an element, where a click lands.
fn centre(element: &ElementHandle) -> (f32, f32) {
    let (at, size) = (element.absolute_position(), element.size());
    (at.x + size.width / 2.0, at.y + size.height / 2.0)
}

/// A MenuButton: a click opens it, a sweep down to an item and a click choose it; ↓ opens it again from the button and
/// walks its items, Enter chooses; Esc closes it.
fn menu(headless: &mut Headless, kit: &KitWindow) {
    search(headless, kit, "MenuButton");
    let data = kit.global::<KitMenuData>();
    let button = at(kit.get_menu_at(), CONTROL / 2.0, CONTROL / 2.0);
    let first_row = kit.get_menu_at().y + CONTROL + MENU_FIRST_ROW;
    let name = (
        kit.get_menu_at().x + MENU_X,
        first_row + NAME_ROW + MENU_ROW / 2.0,
    );
    assert!(menu_checked(kit, "size") && !menu_checked(kit, "name"));

    headless.click(button.0, button.1);
    headless.frame();
    headless.sweep(button, name, STEPS);
    headless.save_shot(SHOTS, "menu-open");
    headless.click(name.0, name.1);
    // The choice arrives once the menu has faded out.
    headless.wait(PAST_FAST);
    assert_eq!(data.get_chosen(), "Name", "the item under the pointer");
    assert!(
        menu_checked(kit, "name") && !menu_checked(kit, "size"),
        "choosing a radio item moves the check"
    );

    // The focus is back on the button: ↓ opens on Open, ↓ twice more skips the separator and the title to Size.
    for _ in 0..3 {
        headless.press_key(Key::DownArrow);
        headless.frame();
    }
    headless.press_key(Key::Return);
    headless.wait(PAST_FAST);
    assert_eq!(
        data.get_chosen(),
        "Size",
        "↓ walks the items, Enter chooses"
    );
    assert!(menu_checked(kit, "size") && !menu_checked(kit, "name"));

    // Esc closes it: ↓ opens it again on its first item, not the next one.
    headless.press_key(Key::DownArrow);
    headless.frame();
    headless.press_key(Key::Escape);
    headless.frame();
    headless.press_key(Key::DownArrow);
    headless.frame();
    headless.press_key(Key::Return);
    // The choice arrives once the menu has faded out; until then its popup also takes the next click.
    headless.wait(PAST_FAST);
    assert_eq!(data.get_chosen(), "Open", "Esc closed the menu");
}

/// The window's corner dragged to each of `sizes`: the map takes the width the side panel leaves of the window and is
/// drawn again at it, the side panel inside the window.
fn window_resized(headless: &mut Headless, kit: &KitWindow, sizes: &[((u32, u32), &str)]) {
    search(headless, kit, "Treemap and side");
    for &(size, name) in sizes {
        drag_corner(headless, size);
        let width = size.0 as f32 - 2.0 * KIT_PAD - MAP_GAP - SIDE_PANEL;
        assert_eq!(kit.get_map_width(), width, "the map at a {name} window");
        assert!(
            kit.get_panel_at().x + SIDE_PANEL <= size.0 as f32,
            "the side panel is in a {name} window"
        );
        let buffer = kit.global::<KitTreemapData>().get_buffer().size();
        assert_eq!(
            (buffer.width as f32, buffer.height as f32),
            (width, MAP_HEIGHT),
            "the map is drawn again at its new size, {name}"
        );
        headless.save_shot(SHOTS, &format!("window-{name}"));
    }
}

/// Picks an action of the live table's «Columns…» as a user does: a right click on the Name's header, End to its last
/// item («Restore the default columns»), ↑ `above_last` times («Fit the column widths» is the one before), Enter.
fn columns_action(headless: &mut Headless, kit: &KitWindow, above_last: usize) {
    let header = at(kit.get_table_at(), NAME_X, HEADER / 2.0);
    headless.right_click(header.0, header.1);
    headless.settle();
    headless.press_key(Key::End);
    for _ in 0..above_last {
        headless.press_key(Key::UpArrow);
    }
    headless.press_key(Key::Return);
    headless.settle();
    // The menu fades out (`Motion.fast`) and the choice arrives; until it is gone its popup takes the next press.
    headless.wait(PAST_FAST);
}

/// Where column `at` of the default columns starts, from the table's left edge.
fn default_left(at: usize) -> f32 {
    COLUMNS[..at].iter().map(|&(_, width)| width).sum()
}

/// `crates/dome-ui/ui/components/table/table.slint` in the live table, as the owner tries it: with the default columns
/// back, hovering a size, a date and a share shows their tooltips (the bytes, the time to the second, the exact share),
/// in both themes; a double click on Size's grip fits it, down to a number's 72; «Fit the column widths» fits every
/// column; then, Size widened past the table, the header's → brings the last column into view, scrolled just enough.
fn tips_and_fits(headless: &mut Headless, kit: &KitWindow) {
    search(headless, kit, "14 million");
    columns_action(headless, kit, 0);
    assert_eq!(
        columns(kit),
        COLUMNS
            .iter()
            .map(|&(title, width)| (title.to_owned(), width))
            .collect::<Vec<_>>(),
        "«Restore the default columns»"
    );
    let table = kit.get_table_at();
    let first = at(table, NAME_X, row_y(0));
    headless.click(first.0, first.1);
    headless.press_key(Key::Home);
    headless.wait(GLIDE_DONE);
    assert_eq!(kit.get_table_first_row(), 0);

    // The fake drive's rows (`src/kit_table.rs`): row 0 holds 2 TB; row 1 was changed on February 2nd at 01:01:07 and
    // holds 1 / 40 of its folder.
    let tips = [
        ("size", 1, 0, "2,000,000,000,000 bytes"),
        ("date", 3, 1, "2026-02-02 01:01:07"),
        ("share", 5, 1, "2.5%"),
    ];
    for (mode, theme) in [(ThemeMode::Dark, "dark"), (ThemeMode::Light, "light")] {
        kit.global::<Theme>().set_mode(mode);
        for (name, column, row, expected) in tips {
            let cell = at(
                table,
                default_left(column) + COLUMNS[column].1 / 2.0,
                row_y(row),
            );
            headless.hover(cell.0, cell.1);
            headless.wait(PAST_TOOLTIP_DELAY);
            assert_eq!(
                bubble(kit).as_deref(),
                Some(expected),
                "the {name} cell's tooltip"
            );
            headless.save_shot(SHOTS, &format!("tip-{name}-{theme}"));
        }
    }
    kit.global::<Theme>().set_mode(ThemeMode::Dark);
    headless.hover(NAME_X, KIT_PAD);
    headless.settle();

    // A double click on Size's grip: its numbers and «↓ Size» need less than a number's minimum.
    let grip = at(table, default_left(2) - GRIP_INSET, HEADER / 2.0);
    headless.double_click(grip.0, grip.1);
    headless.settle();
    let widths =
        |kit: &KitWindow| -> Vec<f32> { columns(kit).iter().map(|&(_, width)| width).collect() };
    assert_eq!(widths(kit)[1], NUMBER_MIN, "Size fitted to its minimum");
    headless.save_shot(SHOTS, "table-fit-size");
    columns_action(headless, kit, 1);
    let fitted = widths(kit);
    assert_eq!(
        [fitted[1], fitted[2], fitted[4], fitted[5]],
        [NUMBER_MIN, COUNT_MIN, NUMBER_MIN, PERCENT_MIN],
        "every column fitted: Size, Files, Attributes and the share down to their minimums"
    );
    assert!(
        fitted[3] > DATE_MIN && fitted[3] < COLUMNS[3].1,
        "Modified fitted to its dates: {}",
        fitted[3]
    );
    headless.save_shot(SHOTS, "table-fit-all");

    // Size widened past the table: the last column is out of view until the header's → reaches it.
    columns_action(headless, kit, 0);
    let grip = at(table, default_left(2) - GRIP_INSET, HEADER / 2.0);
    headless.drag(grip, (grip.0 + PAST_THE_TABLE, grip.1), STEPS);
    headless.settle();
    let data = kit.global::<KitTableData>();
    assert!(
        kit.global::<KitColumns>().get_columns_width() > data.get_sample_room(),
        "the columns overflow"
    );
    headless.click(first.0, first.1);
    headless.press_key(Key::Tab);
    for _ in 1..COLUMNS.len() {
        headless.press_key(Key::RightArrow);
    }
    headless.settle();
    assert_eq!(
        kit.get_table_scroll_x(),
        kit.global::<KitColumns>().get_columns_width() - data.get_sample_room(),
        "→ to the last column scrolls it just into view"
    );
    headless.save_shot(SHOTS, "table-header-keys");
    headless.press_key(Key::Escape);
    columns_action(headless, kit, 0);
}

/// The chips of the Kit's filter bar (the group «Filtri»), left to right.
fn bar_filters(kit: &KitWindow) -> Vec<String> {
    let bar = only(kit, "Filtri", AccessibleRole::Groupbox);
    let mut chips = bar
        .query_descendants()
        .match_accessible_role(AccessibleRole::Button)
        .find_all()
        .into_iter()
        .filter(|chip| chip.accessible_label().as_deref() != Some("Remove filter"))
        .collect::<Vec<_>>();
    // In reading order: the bar wraps onto a second line when narrow.
    chips.sort_by(|a, b| {
        let (a, b) = (a.absolute_position(), b.absolute_position());
        a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x))
    });
    let mut texts: Vec<String> = chips
        .iter()
        .filter_map(|chip| chip.accessible_label().map(|text| text.to_string()))
        .collect();
    // Slint's test API may hand a chip twice, as itself and as its use in the group.
    texts.dedup();
    texts
}

/// The Kit's filter bar as the keyboard empties it (card 211): a click brings the keys to «Dimensione», each Delete
/// removes the chip the keys are on and they go on to the chip in its place, or the one before when it was the last;
/// with no chip left they are on «Restore», whose Enter brings the five back.
fn filter_bar(headless: &mut Headless, kit: &KitWindow) {
    search(headless, kit, "Chip · filter");
    let all = bar_filters(kit);
    assert_eq!(all.len(), 5, "the bar starts with five filters");
    let second = only(kit, &all[1], AccessibleRole::Button);
    let (at, size) = (second.absolute_position(), second.size());
    headless.click(at.x + size.width / 2.0, at.y + size.height / 2.0);
    headless.settle();

    for _ in 0..3 {
        headless.key(Key::Delete);
    }
    assert_eq!(
        bar_filters(kit),
        [all[0].clone(), all[4].clone()],
        "each Delete takes the chip the keys are on, then they go to the next"
    );
    headless.key(Key::Delete);
    assert_eq!(
        bar_filters(kit),
        [all[0].clone()],
        "from the last chip the keys went to the one before"
    );
    headless.key(Key::Delete);
    assert!(bar_filters(kit).is_empty(), "the bar is empty");
    headless.save_shot(SHOTS, "filter-bar-empty");
    headless.key(Key::Return);
    assert_eq!(
        bar_filters(kit),
        all,
        "the keys were on «Restore», which brings them back"
    );
}
