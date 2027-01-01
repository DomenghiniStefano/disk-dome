//! Explore off screen (`crates/ui/ui/screens/explore.slint`, `src/explore.rs`), on the test window `KitExploreHarness`
//! over a small scan the test builds: the root's rows largest first, a folder opened and closed by its chevron and by
//! → ←, everything under the root opened by Num *, the columns of § 4.9 (Files, Modified; Created hidden), the sort
//! by a header's click, the selection by clicks and keys (§ 6.1), one selection shared by the table and the map, the
//! map's zoom with its breadcrumb (§ 4.4), the layouts, the splitter back at 42 %, the side panel hidden and its
//! highlight in the map (§ 2.1); and another drive shown and this one again (§ 2.1: each scanned tab keeps its open
//! folders, selection, zoom and side panel; the sort is the window's), a new scan of the drive starting afresh with the
//! side panel's mode kept, and a forgotten drive letting its tree go. The other parts' way in: `select`, `refresh`
//! after an edit of the model, `zoom_to`, the menu of the selected items asked from the table and the map; the columns,
//! sort and layout back after a restart (on the main window, through the settings' text); the File list
//! (`src/file_list.rs`, § 4.9): every file largest first, its Folder column, its sorts by name and by path, one
//! selection with the tree and the map, an edit and another drive listed again, its columns back after a restart; and
//! Explore's frame time.

#![cfg(feature = "kit")]

mod support;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use diskdome_core::SharedTree;
use diskdome_platform::clock::offset_at;
use diskdome_ui::explore::{
    self, forget_on, install_on, prepare, refresh_on, select_on, selection_on, show_on, zoom_to_on,
};
use diskdome_ui::generated::{
    ExploreApi, ExploreView, FileTypesApi, FileTypesMode, ItemSource, KitExploreHarness,
    MainWindow, MenuEntry, MenuEntryKind, TableColumn, TableColumnKind, TableKind, TableRow,
    TableSortDirection, TreemapRect,
};
use diskdome_ui::settings::{self, Settings};
use diskdome_ui::{design_system, file_list, scan_time};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{named, only, press_button};
use dome_ui_headless::waits::PAST_DOUBLE_CLICK;
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::platform::Key;
use slint::{ComponentHandle, Model, ModelRc};
use support::scan::wait_until;
use support::table::{HEADER, HEIGHT, ROW, WIDTH, cell_text};
use support::tree::{add, empty};

/// Where the table starts in the window: under Explore's bar, `tabbar` (28) tall.
const TABLE_TOP: f32 = 28.0;
/// The table's share of the content under the bar in «Both», until the splitter moves: the map has 42 %.
const TABLE_SHARE: f32 = 0.58;
/// A level's indent (`indent`, 16), and the middle of a top-level row's chevron: the Name's padding 6, half of its
/// 16 px slot (`docs/slint.md` › Sizes and density, normal density).
const INDENT: f32 = 16.0;
const CHEVRON_X: f32 = 6.0 + 8.0;
/// A point well inside a row's name.
const NAME_X: f32 = 80.0;
/// The default columns' places (§ 4.9): Name, Size, %, Allocated, Files, Modified.
const SIZE_CELL: usize = 1;
const FILES_CELL: usize = 4;
const MODIFIED_CELL: usize = 5;
/// The Tree's default columns, by title (§ 4.9).
const DEFAULT_TITLES: [&str; 6] = [
    "Name",
    "Size",
    "% of the folder",
    "Allocated",
    "Files",
    "Modified",
];
/// One step of a window's corner dragged: a few pixels each way.
const RESIZE_STEP: u32 = 8;
/// A header drag as the real pointer sends it: ten moves with a frame after each.
const DRAG_STEPS: u32 = 10;
/// The middle of the table's header.
const HEADER_Y: f32 = TABLE_TOP + HEADER / 2.0;

fn row_y(row: usize) -> f32 {
    TABLE_TOP + HEADER + row as f32 * ROW + ROW / 2.0
}

/// `scan()`'s rows with Users open, in natural order (`b2` before `b10`).
const USERS_OPEN: [&str; 7] = [
    "C:\\",
    "Users",
    "a.txt",
    "b2.txt",
    "b10.txt",
    "Games",
    "notes.txt",
];

/// When Users was last modified: 2026-11-12 12:00:00 UTC. The other entries have no date.
const USERS_MODIFIED: u32 = 1_794_484_800;

/// `C:\` holding `Users` (11 MB: `a.txt` 9 MB, `b2.txt` and `b10.txt` 1 MB each; modified `USERS_MODIFIED`), `Games`
/// (8 MB in `big.pak`) and `notes.txt` (2 MB): 21 MB. By size `Users`, `Games`, `notes.txt`; by name `Games`, `Users`,
/// `notes.txt`; by files inside `Users` (3), `Games` (1), then `notes.txt`, a file.
fn scan() -> SharedTree {
    let mut tree = empty();
    let root = add(&mut tree, "C:\\", 0, 0, true);
    let users = add(&mut tree, "Users", root, 0, true);
    tree.mtime[users as usize] = USERS_MODIFIED;
    add(&mut tree, "a.txt", users, 9_000_000, false);
    add(&mut tree, "b10.txt", users, 1_000_000, false);
    add(&mut tree, "b2.txt", users, 1_000_000, false);
    let games = add(&mut tree, "Games", root, 0, true);
    add(&mut tree, "big.pak", games, 8_000_000, false);
    add(&mut tree, "notes.txt", root, 2_000_000, false);
    tree.finish(root);
    Arc::new(RwLock::new(tree))
}

/// Another drive: `D:\` holding `notes.txt` (5 MB) and `film.mkv` (1 MB). By size `notes.txt` first, by name
/// `film.mkv`.
fn other_drive() -> SharedTree {
    let mut tree = empty();
    let root = add(&mut tree, "D:\\", 0, 0, true);
    add(&mut tree, "notes.txt", root, 5_000_000, false);
    add(&mut tree, "film.mkv", root, 1_000_000, false);
    tree.finish(root);
    Arc::new(RwLock::new(tree))
}

/// The screen in its window over `scan()`, C:'s.
struct Window {
    headless: Headless,
    harness: KitExploreHarness,
    /// C:'s scan, to show it again.
    c: SharedTree,
}

impl Window {
    fn open() -> Self {
        let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
        let harness = KitExploreHarness::new().expect("the harness compiles");
        slint::select_bundled_translation("en").expect("a bundled language");
        design_system::install(&harness);
        install_on(&harness);
        let c = scan();
        show_on(&harness, "C:", c.clone(), None);
        harness.show().expect("the harness shows off screen");
        headless.settle();
        Self {
            headless,
            harness,
            c,
        }
    }

    /// `drive`'s scan `tree` shown, as when its tab becomes the current one.
    fn show(&mut self, drive: &str, tree: SharedTree) {
        show_on(&self.harness, drive, tree, None);
        self.headless.settle();
    }

    /// C:'s scan shown again.
    fn show_c(&mut self) {
        let c = self.c.clone();
        self.show("C:", c);
    }

    fn api(&self) -> ExploreApi<'_> {
        self.harness.global::<ExploreApi>()
    }

    fn panel(&self) -> FileTypesApi<'_> {
        self.harness.global::<FileTypesApi>()
    }

    /// The side panel grouped by category, as its segmented control does it.
    fn choose_categories(&mut self) {
        self.panel().set_mode(FileTypesMode::Categories);
        self.panel().invoke_mode_selected(FileTypesMode::Categories);
        self.headless.settle();
    }

    /// Whether the side panel's first row is a category (it opens onto its extensions).
    fn panel_lists_categories(&self) -> bool {
        self.panel()
            .get_rows()
            .row_data(0)
            .expect("a row in the side panel")
            .expandable
    }

    /// Opens Users with its chevron.
    fn open_users(&mut self) {
        self.headless.click(CHEVRON_X + INDENT, row_y(1));
        self.headless.settle();
    }

    fn rows(&self) -> Vec<TableRow> {
        self.api().get_rows().iter().collect()
    }

    /// The names of the rows, top to bottom; with `only_selected`, of the selected ones.
    fn names_where(&self, only_selected: bool) -> Vec<String> {
        names_of(&self.rows(), only_selected)
    }

    fn names(&self) -> Vec<String> {
        self.names_where(false)
    }

    fn selected(&self) -> Vec<String> {
        self.names_where(true)
    }

    fn text(&self, row: usize, cell: usize) -> String {
        cell_text(&self.rows()[row], cell)
    }

    /// The middle of the header of the shown column `column`, from the widths Rust laid out.
    fn header_x(&self, column: usize) -> f32 {
        let widths: Vec<f32> = self.api().get_columns().iter().map(|c| c.width).collect();
        widths[..column].iter().sum::<f32>() + widths[column] / 2.0
    }

    /// A click on the name of `row`, as a first click.
    fn click_row(&mut self, row: usize) {
        self.headless.wait(PAST_DOUBLE_CLICK);
        self.headless.click(NAME_X, row_y(row));
        self.headless.settle();
    }

    /// The outlines of the selected entries in the map.
    fn map_selected(&self) -> Vec<TreemapRect> {
        self.api().get_map_selected_rects().iter().collect()
    }

    /// The window point in the middle of the map's rectangle `rect` (a pixel of its buffer; the scale is 1).
    fn in_map(&self, rect: &TreemapRect) -> (f32, f32) {
        let at = only(&self.harness, "Map", AccessibleRole::Image).absolute_position();
        (
            at.x + rect.x as f32 + rect.width as f32 / 2.0,
            at.y + rect.y as f32 + rect.height as f32 / 2.0,
        )
    }

    /// The map's image as a screen reader finds it: none or a zero-high one while the layout has no map.
    fn maps(&self) -> Vec<ElementHandle> {
        named(&self.harness, "Map", AccessibleRole::Image)
            .into_iter()
            .filter(|map| map.size().height >= 1.0)
            .collect()
    }

    /// The size of the map's buffer Rust last drew, in pixels.
    fn buffer_size(&self) -> (u32, u32) {
        let size = self.api().get_map_buffer().size();
        (size.width, size.height)
    }

    /// The map's size on screen, in pixels (the scale is 1).
    fn map_size(&self) -> (u32, u32) {
        let size = only(&self.harness, "Map", AccessibleRole::Image).size();
        (size.width as u32, size.height as u32)
    }

    /// The window's corner dragged by `step` pixels each way, as one step of a user's drag.
    fn shrink(&mut self, step: u32) {
        let (width, height) = self.headless.size();
        self.headless
            .resize(width as u32 - step, height as u32 - step);
        self.headless.settle();
    }

    /// The middle of the splitter a screen reader finds named `label`.
    fn splitter(&self, label: &str) -> (f32, f32) {
        let splitter = only(&self.harness, label, AccessibleRole::Slider);
        let (at, size) = (splitter.absolute_position(), splitter.size());
        (at.x + size.width / 2.0, at.y + size.height / 2.0)
    }

    /// The layout as the commands set it (Ctrl+Alt+1 / 2 / 3, `src/commands.rs`; their keys: `commands_headless.rs`).
    fn set_layout(&mut self, view: ExploreView) {
        self.api().set_view(view);
        self.headless.settle();
    }

    /// The side panel shown or hidden as the commands do it (Ctrl+Alt+P).
    fn toggle_panel(&mut self) {
        let hidden = self.api().get_panel_hidden();
        self.api().set_panel_hidden(!hidden);
        self.headless.settle();
    }

    /// The breadcrumb's segments.
    fn trail(&self) -> Vec<String> {
        self.api()
            .get_trail()
            .iter()
            .map(|item| item.text.to_string())
            .collect()
    }

    /// Opens Users in the table, selects `a.txt` there, and double clicks its rectangle in the map: the map zooms into
    /// Users.
    fn zoom_into_users(&mut self) {
        self.open_users();
        self.click_row(2);
        let a = self.map_selected();
        assert_eq!(a.len(), 1, "a.txt is drawn in the map");
        let (x, y) = self.in_map(&a[0]);
        self.headless.wait(PAST_DOUBLE_CLICK);
        self.headless.double_click(x, y);
        self.headless.settle();
    }

    fn click_header(&mut self, column: usize) {
        self.headless.wait(PAST_DOUBLE_CLICK);
        self.headless.click(self.header_x(column), HEADER_Y);
        self.headless.settle();
    }

    /// The shown columns' titles, left to right.
    fn titles(&self) -> Vec<String> {
        titles_of(&self.api().get_columns())
    }
}

/// The names of `rows`, top to bottom; with `only_selected`, of the selected ones.
fn names_of(rows: &[TableRow], only_selected: bool) -> Vec<String> {
    rows.iter()
        .filter(|row| row.selected || !only_selected)
        .map(|row| cell_text(row, 0))
        .collect()
}

/// The titles of `columns`, left to right.
fn titles_of(columns: &ModelRc<TableColumn>) -> Vec<String> {
    columns
        .iter()
        .map(|column| column.title.to_string())
        .collect()
}

#[test]
fn the_root_opens_on_its_entries_largest_first() {
    let window = Window::open();
    assert_eq!(window.names(), ["C:\\", "Users", "Games", "notes.txt"]);
    let rows = window.rows();
    assert!(rows[0].expanded && rows[0].expandable, "the root is open");
    assert_eq!((rows[1].depth, rows[1].parent), (1, 0));
    assert!(!rows[3].expandable, "a file has no chevron");
    // Users: 11 of 21 MB, 10.5 MB, as § 4.1 and § 4.2 write them.
    assert_eq!(window.text(1, 1), "10.5");
    assert_eq!(window.text(1, 2), "52.4%");
    assert_eq!(window.text(0, 2), "100%", "the root is the whole");
    assert_eq!(window.api().get_sort_column(), 1, "sorted by size");
}

#[test]
fn the_chevron_opens_a_folder_and_closes_it() {
    let mut window = Window::open();
    window.headless.click(CHEVRON_X + INDENT, row_y(1));
    window.headless.settle();
    assert_eq!(window.names(), USERS_OPEN);
    assert_eq!(window.rows()[2].parent, 1);
    window.headless.wait(PAST_DOUBLE_CLICK);
    window.headless.click(CHEVRON_X + INDENT, row_y(1));
    window.headless.settle();
    assert_eq!(window.names(), ["C:\\", "Users", "Games", "notes.txt"]);
}

#[test]
fn right_and_left_open_and_close_the_cursors_folder() {
    let mut window = Window::open();
    window.click_row(2);
    window.headless.key(Key::RightArrow);
    assert_eq!(window.names().len(), 5, "Games opens on big.pak");
    assert_eq!(window.text(3, 0), "big.pak");
    window.headless.key(Key::LeftArrow);
    assert_eq!(window.names().len(), 4, "and closes");
    assert_eq!(
        window.api().get_cursor_row(),
        2,
        "the cursor stays on Games"
    );
}

/// § 6.2: Num * on the root opens every folder under it, each entry under its own folder; ← closes it all again.
#[test]
fn num_star_opens_everything_under_the_root_and_left_closes_it() {
    let mut window = Window::open();
    window.click_row(0);
    window.headless.type_text("*");
    window.headless.settle();
    // Users open, and Games open too: its `big.pak` comes right after it.
    let mut everything = USERS_OPEN.to_vec();
    everything.insert(6, "big.pak");
    assert_eq!(window.names(), everything);
    let rows = window.rows();
    assert_eq!((rows[2].depth, rows[2].parent), (2, 1), "a.txt under Users");
    assert_eq!(rows[6].parent, 5, "big.pak under Games");
    assert!(rows[5].expanded, "Games opens too");
    window.headless.key(Key::LeftArrow);
    assert_eq!(window.names(), ["C:\\"]);
    assert_eq!(
        window.api().get_cursor_row(),
        0,
        "the cursor stays on the root"
    );
}

#[test]
fn a_header_click_sorts_by_name_and_another_back_by_size() {
    let mut window = Window::open();
    window.click_row(1);
    window.click_header(0);
    assert_eq!(
        window.names(),
        ["C:\\", "Games", "Users", "notes.txt"],
        "A to Z, folders first"
    );
    assert_eq!(window.api().get_sort_column(), 0);
    assert_eq!(
        window.api().get_cursor_row(),
        2,
        "the cursor follows Users to its new row"
    );
    assert_eq!(window.selected(), ["Users"], "the selection stays on Users");
    window.click_header(1);
    assert_eq!(window.names(), ["C:\\", "Users", "Games", "notes.txt"]);
}

#[test]
fn clicks_select_ctrl_adds_and_esc_clears() {
    let mut window = Window::open();
    window.click_row(1);
    assert_eq!(window.selected(), ["Users"]);
    assert!(window.api().get_has_selection());
    window.headless.wait(PAST_DOUBLE_CLICK);
    window.headless.click_with(Key::Control, NAME_X, row_y(3));
    window.headless.settle();
    assert_eq!(window.selected(), ["Users", "notes.txt"]);
    window.headless.key(Key::Escape);
    assert!(window.selected().is_empty());
    assert!(!window.api().get_has_selection());
}

#[test]
fn shift_click_selects_from_the_anchor_and_ctrl_a_the_level() {
    let mut window = Window::open();
    window.click_row(1);
    window.headless.wait(PAST_DOUBLE_CLICK);
    window.headless.click_with(Key::Shift, NAME_X, row_y(3));
    window.headless.settle();
    assert_eq!(window.selected(), ["Users", "Games", "notes.txt"]);
    window.click_row(2);
    window.headless.chord(&[Key::Control], "a");
    window.headless.settle();
    assert_eq!(
        window.selected(),
        ["Users", "Games", "notes.txt"],
        "the entries of the root, not the root"
    );
}

/// § 6.1, one selection: a row selected in the table is outlined in the map, and a click on a rectangle of the map
/// selects its row in the table.
#[test]
fn a_row_selected_in_the_table_is_outlined_in_the_map_and_a_click_there_selects_its_row() {
    let mut window = Window::open();
    window.click_row(3);
    let notes = window.map_selected();
    assert_eq!(notes.len(), 1, "notes.txt is outlined in the map");
    window.click_row(2);
    assert!(
        !window.map_selected().contains(&notes[0]),
        "Games selected instead: notes.txt is no longer outlined"
    );

    let (x, y) = window.in_map(&notes[0]);
    window.headless.wait(PAST_DOUBLE_CLICK);
    window.headless.click(x, y);
    window.headless.settle();
    assert_eq!(
        window.selected(),
        ["notes.txt"],
        "the map's click selects the row"
    );
    assert_eq!(window.map_selected(), notes);
}

/// § 4.4: a double click on a file in the map zooms into its folder, which the breadcrumb then ends with; Backspace in
/// the map goes back up.
#[test]
fn a_double_click_in_the_map_zooms_into_the_folder_and_backspace_goes_back_up() {
    let mut window = Window::open();
    assert_eq!(window.trail(), ["C:\\"], "the map starts at the drive");
    window.zoom_into_users();
    assert_eq!(window.trail(), ["C:\\", "Users"]);
    window.headless.key(Key::Backspace);
    window.headless.settle();
    assert_eq!(window.trail(), ["C:\\"]);
}

/// § 4.4: a segment of the map header's breadcrumb goes back up to that folder.
#[test]
fn the_breadcrumb_goes_back_up_to_the_drive() {
    let mut window = Window::open();
    window.zoom_into_users();
    press_button(&mut window.headless, &window.harness, "C:\\");
    assert_eq!(window.trail(), ["C:\\"]);
}

/// § 2.1: «Table» shows the table alone, with no map; «Map» the map alone, in the table's place beside the side panel.
#[test]
fn the_table_layout_has_no_map_and_the_map_layout_takes_the_tables_place() {
    let mut window = Window::open();
    assert_eq!(window.maps().len(), 1, "«Both» shows the map");
    window.click_row(1);
    window.set_layout(ExploreView::Table);
    assert!(window.maps().is_empty(), "«Table» has no map");
    window.set_layout(ExploreView::Map);
    let maps = window.maps();
    assert_eq!(maps.len(), 1, "«Map» shows the map");
    assert!(
        maps[0].absolute_position().y < TABLE_TOP + 2.0 * HEADER + ROW,
        "the map starts under the bar and its own header, where the table was: {}",
        maps[0].absolute_position().y
    );
}

/// A map the layout hides («Table») is not laid out or drawn as the window changes; shown again, it is drawn at its new
/// size (#345).
#[test]
fn a_hidden_map_is_drawn_only_once_it_shows_again() {
    let mut window = Window::open();
    window.set_layout(ExploreView::Table);
    let drawn = window.buffer_size();
    window.shrink(RESIZE_STEP);
    assert_eq!(window.buffer_size(), drawn, "nothing drawn while hidden");
    window.set_layout(ExploreView::Both);
    assert_eq!(
        window.buffer_size(),
        window.map_size(),
        "drawn at its new size once shown"
    );
}

/// § 2.1, the card: in «Both» the map has 42 % of the content until the splitter moves; a double click on the splitter
/// puts it back there.
#[test]
fn a_double_click_on_the_splitter_puts_the_map_back_at_42_percent() {
    let mut window = Window::open();
    assert!((window.api().get_table_share() - TABLE_SHARE).abs() < 1e-3);
    let (x, y) = window.splitter("Resize the map");
    window.headless.drag((x, y), (x, y - 3.0 * ROW), 6);
    window.headless.settle();
    let dragged = window.api().get_table_share();
    assert!(
        dragged < TABLE_SHARE - 0.05,
        "the drag moved it up: {dragged}"
    );

    let (x, y) = window.splitter("Resize the map");
    window.headless.wait(PAST_DOUBLE_CLICK);
    window.headless.double_click(x, y);
    window.headless.settle();
    let back = window.api().get_table_share();
    assert!((back - TABLE_SHARE).abs() < 1e-3, "back at 58 / 42: {back}");
}

/// § 2.1, § 6.2: the side panel hidden (Ctrl+Alt+P), the table takes its room; shown again, it is back at its width.
#[test]
fn the_side_panel_hidden_gives_the_table_its_room() {
    let mut window = Window::open();
    window.click_row(1);
    let room = window.api().get_room();
    window.toggle_panel();
    let wider = window.api().get_room();
    assert!(
        wider > room + 200.0,
        "the table grew by the panel: {room} to {wider}"
    );
    window.toggle_panel();
    assert_eq!(window.api().get_room(), room);
}

/// § 4.4: a file type chosen in the side panel dims the rest of the map, and the names there fade with it.
#[test]
fn a_file_type_chosen_in_the_side_panel_fades_the_other_names_in_the_map() {
    let mut window = Window::open();
    let faded = |window: &Window| -> Vec<bool> {
        window
            .api()
            .get_map_labels()
            .iter()
            .map(|label| label.faded)
            .collect()
    };
    assert!(
        faded(&window).iter().all(|&faded| !faded),
        "no highlight yet"
    );
    // The panel's first row: `.txt`, the largest type (13 of 21 MB).
    window.harness.global::<FileTypesApi>().invoke_select(0);
    window.headless.settle();
    let names = faded(&window);
    assert!(
        names.iter().any(|&faded| faded),
        "big.pak's name fades: {names:?}"
    );
    assert!(
        names.iter().any(|&faded| !faded),
        "the .txt files' names do not: {names:?}"
    );
}

/// § 2.1: another drive shows its own tree, and C: shown again comes back with Users open, a.txt selected and the
/// cursor on it.
#[test]
fn another_drive_and_back_keeps_the_open_folders_the_selection_and_the_cursor() {
    let mut window = Window::open();
    window.open_users();
    window.click_row(2);
    assert_eq!(window.selected(), ["a.txt"]);

    window.show("D:", other_drive());
    assert_eq!(window.names(), ["D:\\", "notes.txt", "film.mkv"]);
    assert!(window.selected().is_empty(), "D: has its own selection");

    window.show_c();
    assert_eq!(window.names(), USERS_OPEN, "Users still open");
    assert_eq!(window.selected(), ["a.txt"]);
    assert_eq!(window.api().get_cursor_row(), 2, "the cursor back on a.txt");
}

/// § 2.1: the map's zoom stays with its drive.
#[test]
fn another_drive_and_back_keeps_the_maps_zoom() {
    let mut window = Window::open();
    window.zoom_into_users();
    window.show("D:", other_drive());
    assert_eq!(window.trail(), ["D:\\"], "D:'s map starts at its drive");
    window.show_c();
    assert_eq!(window.trail(), ["C:\\", "Users"]);
}

/// § 4.9: the sort is the window's: a drive shown after a sort by name comes sorted by name.
#[test]
fn another_drive_comes_sorted_as_the_window_is() {
    let mut window = Window::open();
    window.click_header(0);
    window.show("D:", other_drive());
    assert_eq!(window.names(), ["D:\\", "film.mkv", "notes.txt"], "by name");
    assert_eq!(window.api().get_sort_column(), 0);
}

/// A new scan of the drive (a new tree) starts afresh: its root open, the folders opened in the last one closed.
#[test]
fn a_new_scan_of_the_drive_starts_with_its_root_open() {
    let mut window = Window::open();
    window.open_users();
    window.show("C:", scan());
    assert_eq!(window.names(), ["C:\\", "Users", "Games", "notes.txt"]);
}

/// A new scan's side panel keeps the mode the user chose, and has nothing highlighted, as its map.
#[test]
fn a_new_scan_keeps_the_side_panels_mode_and_has_nothing_highlighted() {
    let mut window = Window::open();
    window.choose_categories();
    window.panel().invoke_select(0);
    window.headless.settle();
    assert!(window.panel().get_highlighted());

    window.show("D:", other_drive());
    assert_eq!(window.panel().get_mode(), FileTypesMode::Categories);
    assert!(window.panel_lists_categories(), "its rows are categories");
    assert!(
        !window.panel().get_highlighted(),
        "no «Clear the highlight» over a map with nothing highlighted"
    );
}

/// § 2.1: C: shown again brings back its side panel as it was left: by category, with its highlight.
#[test]
fn a_drive_shown_again_brings_back_its_side_panel() {
    let mut window = Window::open();
    window.choose_categories();
    window.panel().invoke_select(0);
    window.headless.settle();
    window.show("D:", other_drive());
    window.panel().set_mode(FileTypesMode::Extensions);
    window
        .panel()
        .invoke_mode_selected(FileTypesMode::Extensions);
    window.headless.settle();

    window.show_c();
    assert_eq!(window.panel().get_mode(), FileTypesMode::Categories);
    assert!(window.panel_lists_categories());
    assert!(window.panel().get_highlighted(), "its highlight is back");
}

/// A drive forgotten (its tab closed, or its tree replaced by a new scan) lets its tree go.
#[test]
fn a_forgotten_drive_lets_its_tree_go() {
    let mut window = Window::open();
    let d = other_drive();
    window.show("D:", d.clone());
    window.show_c();
    forget_on::<KitExploreHarness>("D:");
    assert_eq!(Arc::strong_count(&d), 1, "only the test holds D:'s tree");
    assert_eq!(window.names().len(), 4, "C: still shown");
}

/// § 4.9: the Tree's default columns are Name, Size, %, Allocated, Files and Modified; Created is hidden.
#[test]
fn the_tree_shows_files_and_modified_and_hides_created() {
    let window = Window::open();
    assert_eq!(window.titles(), DEFAULT_TITLES);
}

/// § 4.9: «Tree columns» lists every column in the table's order, hidden ones unticked; Name cannot be hidden.
#[test]
fn the_columns_menu_lists_every_column_and_keeps_name() {
    let window = Window::open();
    let menu: Vec<MenuEntry> = window.api().get_columns_menu().iter().collect();
    assert_eq!(
        (menu[0].kind, menu[0].label.as_str()),
        (MenuEntryKind::Section, "Tree columns")
    );
    let ticks: Vec<(&str, bool)> = menu[1..]
        .iter()
        .map(|entry| (entry.label.as_str(), entry.checked))
        .collect();
    assert_eq!(
        ticks,
        [
            ("Name", true),
            ("Size", true),
            ("% of the folder", true),
            ("Allocated", true),
            ("Files", true),
            ("Modified", true),
            ("Created", false)
        ]
    );
    assert!(menu[1].disabled, "Name");
    assert_eq!(menu[1].reason, "always shown");
}

/// § 4.9: Created ticked in the menu comes at the right end with its dates, and its tick shows.
#[test]
fn created_ticked_in_the_menu_comes_last_with_its_dates() {
    let window = Window::open();
    window.api().invoke_column_toggled("created".into());
    assert_eq!(window.titles().last().map(String::as_str), Some("Created"));
    let created = window.titles().len() - 1;
    assert_eq!(window.text(1, created), "—", "Users has no creation date");
    let menu: Vec<MenuEntry> = window.api().get_columns_menu().iter().collect();
    assert!(
        menu.last().is_some_and(|entry| entry.checked),
        "Created ticked"
    );
}

/// § 4.9: Size's header dragged past % and Allocated lands after Allocated; the rows' cells and the sort's arrow follow
/// it.
#[test]
fn a_header_dragged_moves_its_column_with_its_cells_and_its_sort() {
    let mut window = Window::open();
    let from = window.header_x(SIZE_CELL);
    // Its centre ends past Allocated's middle (476) and short of Files' (572).
    window
        .headless
        .drag((from, HEADER_Y), (from + 250.0, HEADER_Y), DRAG_STEPS);
    window.headless.settle();
    assert_eq!(
        window.titles(),
        [
            "Name",
            "% of the folder",
            "Allocated",
            "Size",
            "Files",
            "Modified"
        ]
    );
    assert_eq!(window.text(1, 3), "10.5", "Users' size under Size");
    assert_eq!(window.api().get_sort_column(), 3, "the arrow follows Size");
    assert_eq!(window.api().get_drop_slot(), -1, "no drop line left");
}

/// «Restore the default columns» puts back the order and hides Created again.
#[test]
fn restore_brings_back_the_default_columns() {
    let window = Window::open();
    window.api().invoke_column_toggled("created".into());
    window.api().invoke_column_moved(1, 3);
    window.api().invoke_columns_restore_requested();
    assert_eq!(window.titles(), DEFAULT_TITLES);
    assert_eq!(window.text(1, SIZE_CELL), "10.5");
}

/// § 4.9's widths: Size 100, % 120, Allocated 112, Files 80, Modified 128; Name takes the room left, never under the
/// Tree's 200 (the test window leaves it less), and Files, a count, never goes under 48.
#[test]
fn the_columns_take_the_widths_and_minimums_of_section_4_9() {
    const DEFAULT_TOTAL: f32 = 200.0 + 100.0 + 120.0 + 112.0 + 80.0 + 128.0;
    let window = Window::open();
    assert!(
        window.api().get_room() < DEFAULT_TOTAL,
        "the room leaves Name its minimum"
    );
    let columns: Vec<(f32, f32)> = window
        .api()
        .get_columns()
        .iter()
        .map(|column| (column.width, column.min_width))
        .collect();
    let widths: Vec<f32> = columns.iter().map(|&(width, _)| width).collect();
    assert_eq!(widths, [200.0, 100.0, 120.0, 112.0, 80.0, 128.0]);
    assert_eq!(columns[0].1, 200.0, "the Tree's Name");
    assert_eq!(columns[FILES_CELL].1, 48.0, "a count");
}

/// § 4.9: Files counts the files inside a folder at every level; a file has none (§ 4.1: a dash).
#[test]
fn files_counts_what_a_folder_holds_and_a_file_shows_a_dash() {
    let window = Window::open();
    assert_eq!(window.text(1, FILES_CELL), "3", "Users");
    assert_eq!(window.text(2, FILES_CELL), "1", "Games");
    assert_eq!(window.text(3, FILES_CELL), "—", "notes.txt");
}

/// § 4.1: Modified is the local day and minute, a date the file system does not have a dash.
#[test]
fn modified_shows_the_local_date_and_a_missing_one_a_dash() {
    let window = Window::open();
    let modified = i64::from(USERS_MODIFIED);
    let users = scan_time::local_time(modified, offset_at(modified));
    assert_eq!(window.text(1, MODIFIED_CELL), users.date_time_text());
    assert_eq!(window.text(2, MODIFIED_CELL), "—", "Games has no date");
}

/// § 4.3: a click on Files sorts by it, most first; a second click reverses it, and the file, without a count, stays
/// last.
#[test]
fn a_click_on_files_sorts_by_the_count_and_a_file_stays_last() {
    let mut window = Window::open();
    window.click_header(FILES_CELL);
    assert_eq!(window.api().get_sort_column(), FILES_CELL as i32);
    assert_eq!(window.names(), ["C:\\", "Users", "Games", "notes.txt"]);
    window.click_header(FILES_CELL);
    assert_eq!(window.names(), ["C:\\", "Games", "Users", "notes.txt"]);
}

/// What the scan's worker prepared for a tree builds that tree's Explore, never another tree's.
#[test]
fn prepared_parts_build_only_their_own_trees_explore() {
    let mut window = Window::open();
    let c_total = window.panel().get_total_size();

    let d = other_drive();
    show_on(&window.harness, "D:", d.clone(), Some(prepare(d)));
    window.headless.settle();
    let d_total = window.panel().get_total_size();
    assert_ne!(d_total, c_total, "D:'s own totals");
    assert_eq!(window.names(), ["D:\\", "notes.txt", "film.mkv"]);

    let e = other_drive();
    show_on(&window.harness, "E:", e, Some(prepare(window.c.clone())));
    window.headless.settle();
    assert_eq!(
        window.panel().get_total_size(),
        d_total,
        "C:'s parts are not used for another tree"
    );
}

/// `scan()`'s entries by index, in the order it adds them.
const NOTES_TXT: u32 = 7;
const A_TXT: u32 = 2;
const B2_TXT: u32 = 4;

/// The other parts' way in (§ 6.1): `select` selects in the table and the map alike, and `selection` reads it back.
#[test]
fn select_selects_in_the_table_and_the_map() {
    let window = Window::open();
    select_on(&window.harness, "C:", &[NOTES_TXT]);
    assert_eq!(window.selected(), ["notes.txt"]);
    assert_eq!(window.map_selected().len(), 1, "outlined in the map");
    assert_eq!(selection_on::<KitExploreHarness>("C:"), [NOTES_TXT]);
    assert_eq!(window.api().get_cursor_row(), 3, "the cursor on notes.txt");
}

/// After an edit of the model, `refresh` shows the tree as it is now: the folder that was open still open, the entry
/// taken out gone from the rows and from the selection.
#[test]
fn refresh_shows_the_tree_after_an_edit() {
    let mut window = Window::open();
    window.open_users();
    window.click_row(3);
    assert_eq!(window.selected(), ["b2.txt"]);
    window.c.write().expect("not poisoned").remove(B2_TXT);
    refresh_on(&window.harness, "C:");
    window.headless.settle();
    assert_eq!(
        window.names(),
        ["C:\\", "Users", "a.txt", "b10.txt", "Games", "notes.txt"]
    );
    assert!(window.selected().is_empty(), "b2.txt left the selection");
    assert!(selection_on::<KitExploreHarness>("C:").is_empty());
}

/// «Show in map» (§ 4.4): `zoom_to` zooms the map into the entry's folder, its breadcrumb with it.
#[test]
fn zoom_to_zooms_the_map_into_the_entrys_folder() {
    let mut window = Window::open();
    zoom_to_on(&window.harness, "C:", A_TXT);
    window.headless.settle();
    assert_eq!(window.trail(), ["C:\\", "Users"]);
}

/// The menu a right click asks for, heard by the test: where it came from, and where it opens.
fn heard_menus(window: &Window) -> Rc<RefCell<Vec<(ItemSource, f32, f32)>>> {
    let heard = Rc::new(RefCell::new(Vec::new()));
    let into = heard.clone();
    window
        .api()
        .on_item_menu_requested(move |source, x, y| into.borrow_mut().push((source, x, y)));
    heard
}

/// § 6.1: a right click on a row asks for the menu of the selected items, from the table, where the pointer is.
#[test]
fn a_right_click_on_a_row_asks_for_the_items_menu() {
    let mut window = Window::open();
    let heard = heard_menus(&window);
    window.headless.right_click(NAME_X, row_y(2));
    window.headless.settle();
    let heard = heard.borrow();
    assert_eq!(heard.len(), 1, "one menu asked for");
    let (source, x, y) = heard[0];
    assert_eq!(source, ItemSource::Table);
    assert!(
        (x - NAME_X).abs() < 1.0 && (y - row_y(2)).abs() < 1.0,
        "at ({x}, {y})"
    );
    assert_eq!(
        window.selected(),
        ["Games"],
        "the row clicked is selected first"
    );
}

/// § 6.1: a right click in the map asks for the same menu, from the map, where the pointer is.
#[test]
fn a_right_click_in_the_map_asks_for_the_items_menu() {
    let mut window = Window::open();
    window.click_row(3);
    let notes = window.map_selected();
    let (at_x, at_y) = window.in_map(&notes[0]);
    let heard = heard_menus(&window);
    window.headless.right_click(at_x, at_y);
    window.headless.settle();
    let heard = heard.borrow();
    assert_eq!(heard.len(), 1, "one menu asked for");
    let (source, x, y) = heard[0];
    assert_eq!(source, ItemSource::Map);
    assert!(
        (x - at_x).abs() <= 1.0 && (y - at_y).abs() <= 1.0,
        "at ({x}, {y}), clicked at ({at_x}, {at_y})"
    );
}

/// § 4.9, § 2.1: the Tree's columns and sort, the view and the splitters the user left come back at the next launch,
/// through the settings file's text.
#[test]
fn the_columns_sort_and_layout_come_back_after_a_restart() {
    let _headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let first = MainWindow::new().expect("the main window compiles");
    slint::select_bundled_translation("en").expect("a bundled language");
    settings::install(&first, Settings::default(), None);
    explore::install(&first);
    explore::show(&first, "C:", scan(), None);
    let api = first.global::<ExploreApi>();
    api.invoke_column_toggled("created".into());
    api.invoke_sort_requested(0, TableSortDirection::Ascending);
    api.set_view(ExploreView::Map);
    api.set_table_share(0.3);
    api.set_panel_width(300.0);
    api.set_panel_hidden(true);
    explore::remember(&first);
    let saved = settings::parse(&settings::write(&settings::current(&first)));
    drop(first);

    let second = MainWindow::new().expect("the main window compiles");
    settings::install(&second, saved, None);
    explore::install(&second);
    let api = second.global::<ExploreApi>();
    let titles = titles_of(&api.get_columns());
    assert_eq!(titles, [&DEFAULT_TITLES[..], &["Created"]].concat());
    assert_eq!(api.get_sort_column(), 0, "sorted by Name");
    assert_eq!(api.get_sort_direction(), TableSortDirection::Ascending);
    assert_eq!(api.get_view(), ExploreView::Map);
    assert_eq!(api.get_table_share(), 0.3);
    assert_eq!(api.get_panel_width(), 300.0);
    assert!(api.get_panel_hidden());
}

/// `scan()`'s files, largest first (§ 4.9): the File list's rows.
const LIST_BY_SIZE: [&str; 5] = ["a.txt", "big.pak", "notes.txt", "b2.txt", "b10.txt"];
/// The File list's columns (§ 4.9): Name, Size, Allocated, Modified, Folder; Type and Created hidden.
const LIST_TITLES: [&str; 5] = ["Name", "Size", "Allocated", "Modified", "Folder"];
const LIST_FOLDER: usize = 4;
/// `scan()`'s `big.pak`, by index.
const BIG_PAK: u32 = 6;

impl Window {
    /// The File list shown, and its files listed by the worker.
    fn open_list(&mut self) {
        self.api().set_table_kind(TableKind::List);
        self.headless.settle();
        self.wait_for_list();
    }

    /// The worker's list come and shown.
    fn wait_for_list(&mut self) {
        let api = self.harness.global::<ExploreApi>();
        wait_until(&mut self.headless, || {
            !api.get_list_busy() && api.get_list_rows().row_count() > 0
        });
        self.headless.settle();
    }

    fn list_rows(&self) -> Vec<TableRow> {
        self.api().get_list_rows().iter().collect()
    }

    fn list_names(&self) -> Vec<String> {
        names_of(&self.list_rows(), false)
    }

    fn list_selected(&self) -> Vec<String> {
        names_of(&self.list_rows(), true)
    }

    fn list_titles(&self) -> Vec<String> {
        titles_of(&self.api().get_list_columns())
    }
}

/// § 4.9: the File list lists every file of the scan, largest first, under its own columns; the Tree comes back as it
/// was.
#[test]
fn the_file_list_lists_every_file_largest_first() {
    let mut window = Window::open();
    window.open_list();
    assert_eq!(window.list_names(), LIST_BY_SIZE);
    assert_eq!(window.list_titles(), LIST_TITLES);
    window.api().set_table_kind(TableKind::Tree);
    window.headless.settle();
    assert_eq!(window.names(), ["C:\\", "Users", "Games", "notes.txt"]);
}

/// § 4.9: Folder is the whole path of the file's folder, elided in the middle (a path column), 160 px at least; Name
/// keeps the list's own minimum, narrower than the Tree's.
#[test]
fn the_folder_column_is_a_path_and_keeps_its_minimum() {
    let mut window = Window::open();
    window.open_list();
    let columns: Vec<TableColumn> = window.api().get_list_columns().iter().collect();
    assert_eq!(columns[LIST_FOLDER].kind, TableColumnKind::Path);
    assert_eq!(columns[LIST_FOLDER].min_width, 160.0);
    assert_eq!((columns[0].width, columns[0].min_width), (300.0, 160.0));
    let a = cell_text(&window.list_rows()[0], LIST_FOLDER);
    assert!(a.starts_with("C:") && a.ends_with("Users"), "a.txt in {a}");
}

/// § 4.3: a click on Name sorts the list A to Z, in natural order (`b2` before `b10`); the arrow shows on Name.
#[test]
fn a_click_on_name_sorts_the_list_by_name() {
    let mut window = Window::open();
    window.open_list();
    window.headless.wait(PAST_DOUBLE_CLICK);
    window.headless.click(NAME_X, HEADER_Y);
    window.wait_for_list();
    assert_eq!(window.api().get_list_sort_column(), 0);
    assert_eq!(
        window.list_names(),
        ["a.txt", "b2.txt", "b10.txt", "big.pak", "notes.txt"]
    );
}

/// § 4.3: Folder sorts by the folder's whole path, `C:\` before `C:\Games` before `C:\Users`, the files of one folder
/// by name; the other way, the folders reversed and their files still by name.
#[test]
fn folder_sorts_by_the_whole_path() {
    let mut window = Window::open();
    window.open_list();
    let folder = LIST_FOLDER as i32;
    window
        .api()
        .invoke_list_sort_requested(folder, TableSortDirection::Ascending);
    window.wait_for_list();
    assert_eq!(
        window.list_names(),
        ["notes.txt", "big.pak", "a.txt", "b2.txt", "b10.txt"]
    );
    window
        .api()
        .invoke_list_sort_requested(folder, TableSortDirection::Descending);
    window.wait_for_list();
    assert_eq!(
        window.list_names(),
        ["a.txt", "b2.txt", "b10.txt", "big.pak", "notes.txt"]
    );
    assert_eq!(window.api().get_list_sort_column(), folder);
}

/// § 6.1: a file clicked in the File list is Explore's one selection: outlined in the map, selected in the tree.
#[test]
fn a_file_selected_in_the_list_is_selected_in_the_tree_and_the_map() {
    let mut window = Window::open();
    window.open_list();
    window.click_row(1);
    assert_eq!(window.list_selected(), ["big.pak"]);
    assert_eq!(selection_on::<KitExploreHarness>("C:"), [BIG_PAK]);
    assert_eq!(window.map_selected().len(), 1, "outlined in the map");
    window.api().set_table_kind(TableKind::Tree);
    window.headless.settle();
    // Games, the third row, opened by its chevron.
    window.headless.click(CHEVRON_X + INDENT, row_y(2));
    window.headless.settle();
    assert_eq!(window.selected(), ["big.pak"]);
}

/// § 6.1: a file selected in the tree is selected in the File list too.
#[test]
fn a_file_selected_in_the_tree_is_selected_in_the_list() {
    let mut window = Window::open();
    window.click_row(3);
    assert_eq!(window.selected(), ["notes.txt"]);
    window.open_list();
    assert_eq!(window.list_selected(), ["notes.txt"]);
}

/// § 4.9: the File list follows the model: a file taken out by an edit leaves the list.
#[test]
fn the_file_list_follows_an_edit_of_the_model() {
    let mut window = Window::open();
    window.open_list();
    window.c.write().expect("not poisoned").remove(B2_TXT);
    refresh_on(&window.harness, "C:");
    window.headless.settle();
    let api = window.harness.global::<ExploreApi>();
    wait_until(&mut window.headless, || {
        !api.get_list_busy() && api.get_list_rows().row_count() == LIST_BY_SIZE.len() - 1
    });
    assert_eq!(
        window.list_names(),
        ["a.txt", "big.pak", "notes.txt", "b10.txt"]
    );
}

/// § 2.1: another drive's scan shows its own files, and C:'s again when it comes back.
#[test]
fn another_drive_lists_its_own_files() {
    let mut window = Window::open();
    window.open_list();
    window.show("D:", other_drive());
    window.wait_for_list();
    assert_eq!(window.list_names(), ["notes.txt", "film.mkv"]);
    window.show_c();
    window.wait_for_list();
    assert_eq!(window.list_names(), LIST_BY_SIZE);
}

/// § 4.9: the File list's columns the user left come back at the next launch, through the settings file's text.
#[test]
fn the_file_lists_columns_come_back_after_a_restart() {
    let _headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let first = MainWindow::new().expect("the main window compiles");
    slint::select_bundled_translation("en").expect("a bundled language");
    settings::install(&first, Settings::default(), None);
    explore::install(&first);
    file_list::install(&first);
    first
        .global::<ExploreApi>()
        .invoke_list_column_toggled("type".into());
    file_list::remember(&first);
    let saved = settings::parse(&settings::write(&settings::current(&first)));
    drop(first);

    let second = MainWindow::new().expect("the main window compiles");
    settings::install(&second, saved, None);
    explore::install(&second);
    file_list::install(&second);
    let titles = titles_of(&second.global::<ExploreApi>().get_list_columns());
    assert_eq!(titles, [&LIST_TITLES[..], &["Type"]].concat());
}

/// Full redraws of Explore over `scan()` measured, the fastest kept.
const FRAMES: usize = 20;

/// Explore's frame, a full redraw of the screen in «Both» over `scan()`: the fastest of `FRAMES`, printed to compare
/// before and after a change of the screen (`--release -- --nocapture`); no limit, the map is not drawn again (only on
/// resize or zoom).
#[test]
fn explore_frame_time() {
    let mut window = Window::open();
    let mut fastest = Duration::MAX;
    for _ in 0..FRAMES {
        window.headless.request_redraw();
        if let Some(time) = window.headless.frame() {
            fastest = fastest.min(time);
        }
    }
    println!("Explore frame: {fastest:?}");
    assert!(fastest < Duration::MAX, "a frame was drawn");
}
