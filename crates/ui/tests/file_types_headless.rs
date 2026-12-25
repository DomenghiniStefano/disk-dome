//! The side panel's file types off screen (`crates/ui/ui/file-types-panel.slint`), on the test window
//! `KitFileTypesHarness` over a small tree the test builds and totals with `diskdome_core::stats`: the rows by
//! extension (name, size with its unit, share, files, the swatch of the data colour), the footer, a click or a key that
//! highlights one row and the clear key and button that take it away, a double click or Enter that asks for a filter,
//! the Categories mode with its rows that open onto their extensions by the chevron and by → ←, and the list of a scan
//! with no files.

#![cfg(feature = "kit")]

use std::cell::RefCell;
use std::rc::Rc;

use diskdome_core::stats::Extension;
use diskdome_core::{Entry, FileCategory, Tree, flag, stats};
use diskdome_ui::file_types::{Highlight, install};
use diskdome_ui::generated::{
    Data, DataShade, FileCategory as UiCategory, FileTypesApi, FileTypesFilter, FileTypesMode,
    FileTypesTexts, KitFileTypesHarness, TableRow,
};
use diskdome_ui::{design_system, table_cells};
use dome_ui_headless::Headless;
use dome_ui_headless::access::named;
use dome_ui_headless::waits::PAST_DOUBLE_CLICK;
use i_slint_backend_testing::AccessibleRole;
use slint::platform::Key;
use slint::{ComponentHandle, Model};

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// Where the harness puts the panel (x = y = `space-32`), and what `docs/slint.md` › Sizes and density gives it at
/// normal density: the header is `tabbar` tall (28), the table's header 24, a row 22, the panel's end padding 8.
const INSET: f32 = 32.0;
const PANEL_WIDTH: f32 = 300.0;
const TABBAR: f32 = 28.0;
const HEADER: f32 = 24.0;
const ROW: f32 = 22.0;
const PAD: f32 = 8.0;
/// `crates/ui/ui/file-types-panel.slint`'s column widths: Size at `column-min` (72,
/// `crates/dome-ui/ui/components/table/table.slint`), % and Files at `side-panel-figure-w` (56); the first takes what
/// they leave of the panel's width (no scroll bar: the rows fit).
const COLUMN_MIN: f32 = 72.0;
const FIGURE_W: f32 = 56.0;
/// A point well inside the name of a row, and the middle of a top-level row's chevron (the Name's padding 6, half of
/// the 16 px slot).
const NAME_X: f32 = INSET + 60.0;
const CHEVRON_X: f32 = INSET + 6.0 + 8.0;
/// In the first column but past a short name like «.mkv»: only the row's fill is drawn there.
const EMPTY_NAME_X: f32 = INSET + 100.0;
/// Inside the first segment of «Extensions | Categories»: after the section label (about 60 wide) and before the middle
/// of the rest of the header, whatever font draws the label.
const FIRST_SEGMENT_X: f32 = 150.0;

fn row_y(row: usize) -> f32 {
    INSET + TABBAR + HEADER + row as f32 * ROW + ROW / 2.0
}

/// A tree of five extensions: `a.mp4` and `b.mp4` (6 and 2 MB), `c.mkv` (1 MB), `d.png` (0.5 MB), `e.txt` (1.5 MB) and
/// a file with no extension (10 bytes): 11 000 010 bytes, 72.7 % of them `.mp4`.
fn tree() -> Tree {
    let mut tree = Tree {
        cluster_size: 4096,
        ..Tree::default()
    };
    let mut add = |name: &str, parent: u32, size: u64, dir: bool| {
        let name_off = tree.names.push(name.as_bytes());
        tree.push(Entry {
            name_off,
            name_len: u16::try_from(name.len()).expect("a short name"),
            parent,
            size,
            alloc: u32::try_from(size.div_ceil(4096)).expect("a small file"),
            flags: flag::PRESENT | if dir { flag::DIR } else { 0 },
            ..Entry::default()
        })
    };
    let root = add("C:\\", 0, 0, true);
    let videos = add("Videos", root, 0, true);
    add("a.mp4", videos, 6_000_000, false);
    add("b.mp4", videos, 2_000_000, false);
    add("c.mkv", videos, 1_000_000, false);
    add("d.png", root, 500_000, false);
    add("e.txt", root, 1_500_000, false);
    add("README", root, 10, false);
    tree.finish(root);
    tree
}

/// The panel in its window, over `tree`, and what it told the screen: the highlights (`None` for a clear) and the
/// filters it asked for.
struct Window {
    headless: Headless,
    harness: KitFileTypesHarness,
    highlights: Rc<RefCell<Vec<Option<Highlight>>>>,
    filters: Rc<RefCell<Vec<(Highlight, FileTypesFilter)>>>,
}

impl Window {
    fn open(tree: &Tree) -> Self {
        Self::open_in(tree, "en")
    }

    /// The panel with the interface in `language`, its figures following it as the app's windows do.
    fn open_in(tree: &Tree, language: &str) -> Self {
        let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
        let harness = KitFileTypesHarness::new().expect("the harness compiles");
        // The words are checked in a known language whatever the PC's is; the selection belongs to this test's thread.
        slint::select_bundled_translation(language).expect("a bundled language");
        design_system::install(&harness);
        table_cells::follow_language(&harness);
        let highlights = Rc::new(RefCell::new(Vec::new()));
        let filters = Rc::new(RefCell::new(Vec::new()));
        let (h, f) = (highlights.clone(), filters.clone());
        install(
            &harness,
            &stats(tree),
            move |highlight| h.borrow_mut().push(highlight),
            move |target, filter| f.borrow_mut().push((target, filter)),
        );
        harness.show().expect("the harness shows off screen");
        headless.settle();
        Self {
            headless,
            harness,
            highlights,
            filters,
        }
    }

    fn api(&self) -> FileTypesApi<'_> {
        self.harness.global::<FileTypesApi>()
    }

    fn rows(&self) -> Vec<TableRow> {
        self.api().get_rows().iter().collect()
    }

    /// The text of a row's cell `cell`.
    fn text(&self, row: usize, cell: usize) -> String {
        self.rows()[row]
            .cells
            .row_data(cell)
            .expect("a cell")
            .text
            .to_string()
    }

    /// Each column's title and width, as the table gets them.
    fn columns(&self) -> Vec<(String, f32)> {
        self.api()
            .get_columns()
            .iter()
            .map(|column| (column.title.to_string(), column.width))
            .collect()
    }

    fn names(&self) -> Vec<String> {
        (0..self.rows().len())
            .map(|row| self.text(row, 0))
            .collect()
    }

    /// What the last filter asked stands for, and the text of its chip in the filter bar (§ 6.6).
    fn last_filter(&self) -> Option<(Highlight, String)> {
        let (target, filter) = self.filters.borrow().last().cloned()?;
        let chip = self
            .harness
            .global::<FileTypesTexts>()
            .invoke_filter_text(filter)
            .to_string();
        Some((target, chip))
    }

    fn last_highlight(&self) -> Option<Highlight> {
        self.highlights.borrow().last().copied().flatten()
    }

    /// The pixels of the header's last 24 px, where the clear button goes: they differ with it and without it.
    fn header_end(&self) -> Vec<[u8; 4]> {
        let right = (INSET + PANEL_WIDTH - PAD) as usize;
        let middle = (INSET + TABBAR / 2.0) as usize;
        (right - 24..right)
            .flat_map(|x| (middle - 8..middle + 8).map(move |y| (x, y)))
            .map(|(x, y)| self.headless.pixel(x, y))
            .collect()
    }

    /// A click on the name of `row`, as a first click.
    fn click_row(&mut self, row: usize) {
        self.headless.wait(PAST_DOUBLE_CLICK);
        self.headless.click(NAME_X, row_y(row));
        self.headless.settle();
    }
}

/// How many buttons a screen reader finds named `label`.
fn buttons(harness: &KitFileTypesHarness, label: &str) -> usize {
    named(harness, label, AccessibleRole::Button).len()
}

fn mkv() -> Highlight {
    Highlight::Extension(Extension::of("c.mkv"), FileCategory::Video)
}

/// The Categories mode, picked on the control.
fn switch_to_categories(window: &mut Window) {
    // The second segment of the control, at the right end of the header.
    window
        .headless
        .click(INSET + PANEL_WIDTH - PAD - 20.0, INSET + TABBAR / 2.0);
    window.headless.settle();
}

/// The panel in the Categories mode.
fn open_categories() -> Window {
    let mut window = Window::open(&tree());
    switch_to_categories(&mut window);
    window
}

/// A click on the chevron of the first row, Video.
fn click_chevron(window: &mut Window) {
    window.headless.click(CHEVRON_X, row_y(0));
    window.headless.settle();
}

/// The panel in the Categories mode, Video open and highlighted whole, the cursor on it.
fn open_on_the_video_category() -> Window {
    let mut window = open_categories();
    click_chevron(&mut window);
    window.click_row(2);
    window.click_row(0);
    window
}

/// The second row, `.txt`, clicked.
fn open_with_txt_highlighted() -> Window {
    let mut window = Window::open(&tree());
    window.click_row(1);
    window
}

/// The pixel of the third row's fill.
fn fill(window: &Window) -> [u8; 4] {
    window
        .headless
        .pixel(EMPTY_NAME_X as usize, row_y(2) as usize)
}

/// ↓ from the highlighted `.txt` to `.mkv`, then Esc.
fn highlight_the_next_row_and_clear(window: &mut Window) {
    window.headless.press_key(Key::DownArrow);
    window.headless.settle();
    window.headless.press_key(Key::Escape);
    window.headless.settle();
}

#[test]
fn the_columns_follow_one_list_and_the_header_is_fixed() {
    let window = Window::open(&tree());
    assert_eq!(
        window.columns(),
        [
            (
                "Extension".to_owned(),
                PANEL_WIDTH - COLUMN_MIN - 2.0 * FIGURE_W
            ),
            ("Size".to_owned(), COLUMN_MIN),
            ("%".to_owned(), FIGURE_W),
            ("Files".to_owned(), FIGURE_W),
        ],
        "the header and the cells follow one list; the first column takes the room left"
    );
    assert_eq!(window.api().get_columns_width(), PANEL_WIDTH);
    assert_eq!(
        buttons(&window.harness, "Size"),
        0,
        "the header is fixed: its titles are no buttons"
    );
}

#[test]
fn the_extensions_are_listed_largest_first() {
    let window = Window::open(&tree());
    assert_eq!(
        window.names(),
        [".mp4", ".txt", ".mkv", ".png", "(no extension)"]
    );
}

#[test]
fn a_row_says_its_size_share_and_files_in_its_categorys_colour() {
    let window = Window::open(&tree());
    let mp4 = window.rows().remove(0);
    let cells: Vec<(String, String)> = mp4
        .cells
        .iter()
        .map(|cell| (cell.text.to_string(), cell.unit.to_string()))
        .collect();
    assert_eq!(
        cells,
        [
            (".mp4".to_owned(), String::new()),
            ("7.63".to_owned(), "MB".to_owned()),
            ("72.7%".to_owned(), String::new()),
            ("2".to_owned(), String::new()),
        ],
        "8 000 000 bytes of 11 000 010, in two files"
    );
    let colour = window
        .harness
        .global::<Data>()
        .invoke_colour(UiCategory::Video, DataShade::Base);
    assert_eq!(
        mp4.swatch, colour,
        "the swatch is the category's base colour"
    );
}

#[test]
fn the_footer_counts_the_extensions_in_the_interfaces_language() {
    let window = Window::open(&tree());
    assert_eq!(window.api().get_footer(), "5 extensions · 10.5 MB");
    slint::select_bundled_translation("it").expect("Italian is bundled");
    assert_eq!(
        window.api().get_footer(),
        "5 estensioni · 10.5 MB",
        "the plural follows the language"
    );
}

#[test]
fn a_click_highlights_its_row_and_only_that_one() {
    let mut window = Window::open(&tree());
    assert!(
        !window.api().get_highlighted(),
        "nothing is highlighted yet"
    );
    window.click_row(1);
    assert_eq!(
        window.last_highlight(),
        Some(Highlight::Extension(
            Extension::of("e.txt"),
            FileCategory::Document
        ))
    );
    let selected: Vec<bool> = window.rows().iter().map(|row| row.selected).collect();
    assert_eq!(selected, [false, true, false, false, false]);
}

#[test]
fn a_highlight_shows_a_named_clear_button() {
    let mut window = Window::open(&tree());
    let bare_header = window.header_end();
    window.click_row(1);
    assert!(window.api().get_highlighted(), "the clear button shows");
    assert_ne!(
        window.header_end(),
        bare_header,
        "the clear button is drawn"
    );
    assert_eq!(
        buttons(&window.harness, "Clear the highlight"),
        1,
        "the clear button is named «Clear the highlight»"
    );
}

/// The arrows move the highlight with the cursor, and the table draws it: the list tells it which rows changed.
#[test]
fn the_arrows_move_the_highlight_with_the_cursor() {
    let mut window = open_with_txt_highlighted();
    let unselected = fill(&window);
    window.headless.press_key(Key::DownArrow);
    window.headless.settle();
    assert_eq!(
        window.last_highlight(),
        Some(mkv()),
        "↓ highlights the next row"
    );
    assert_ne!(fill(&window), unselected, "the new row is drawn selected");
}

#[test]
fn escape_clears_the_highlight() {
    let mut window = Window::open(&tree());
    let bare_header = window.header_end();
    window.click_row(1);
    highlight_the_next_row_and_clear(&mut window);
    assert_eq!(window.highlights.borrow().last(), Some(&None));
    assert!(!window.api().get_highlighted());
    assert_eq!(
        window.header_end(),
        bare_header,
        "Esc takes the button away with the highlight"
    );
    assert!(window.rows().iter().all(|row| !row.selected));
}

/// The «Highlight» button, at the header's end.
#[test]
fn the_clear_button_clears_the_highlight_once() {
    let mut window = open_with_txt_highlighted();
    // Four highlights and a clear before it, so the count of what the screen was told is known.
    highlight_the_next_row_and_clear(&mut window);
    window.click_row(2);
    assert_eq!(window.last_highlight(), Some(mkv()));
    window.headless.wait(PAST_DOUBLE_CLICK);
    window
        .headless
        .click(INSET + PANEL_WIDTH - PAD - 10.0, INSET + TABBAR / 2.0);
    window.headless.settle();
    assert_eq!(window.highlights.borrow().last(), Some(&None));
    assert!(
        !window.api().get_highlighted(),
        "the button clears the highlight"
    );
    assert_eq!(
        window.highlights.borrow().len(),
        5,
        "no clear without a highlight to clear"
    );
}

#[test]
fn a_double_click_asks_for_a_filter_on_the_extension() {
    let mut window = Window::open(&tree());
    window.headless.double_click(NAME_X, row_y(3));
    window.headless.settle();
    let png = Highlight::Extension(Extension::of("d.png"), FileCategory::Image);
    assert_eq!(window.filters.borrow().len(), 1, "one filter asked");
    assert_eq!(
        window.last_filter(),
        Some((png, "Extension: .png".to_owned())),
        "a double click on .png: its chip says «Extension: .png»"
    );
}

#[test]
fn enter_asks_for_a_filter_on_the_extension() {
    let mut window = Window::open(&tree());
    window.click_row(2);
    window.headless.press_key(Key::Return);
    window.headless.settle();
    assert_eq!(
        window.last_filter(),
        Some((mkv(), "Extension: .mkv".to_owned())),
        "Enter on .mkv"
    );
}

#[test]
fn the_categories_control_groups_the_rows_by_category() {
    let mut window = Window::open(&tree());
    // Esc first: a highlight's clear button would take the click meant for the control.
    window.click_row(2);
    window.headless.press_key(Key::Escape);
    window.headless.settle();
    assert!(!window.api().get_highlighted());

    switch_to_categories(&mut window);
    assert_eq!(window.api().get_mode(), FileTypesMode::Categories);
    assert_eq!(
        window.columns()[0],
        (
            "Category".to_owned(),
            PANEL_WIDTH - COLUMN_MIN - 2.0 * FIGURE_W
        )
    );
    assert_eq!(window.names(), ["Video", "Documents", "Images", "Other"]);
    assert_eq!(window.text(0, 1), "8.58", "9 000 000 bytes");
    assert_eq!(window.text(0, 3), "3", "three video files");
}

#[test]
fn a_chevron_opens_a_category_without_highlighting_it() {
    let mut window = open_categories();
    let highlights = window.highlights.borrow().len();
    click_chevron(&mut window);
    assert_eq!(
        window.names(),
        ["Video", ".mp4", ".mkv", "Documents", "Images", "Other"]
    );
    assert_eq!(
        window.highlights.borrow().len(),
        highlights,
        "the chevron highlights nothing"
    );
    let rows = window.rows();
    assert_eq!(
        (rows[1].depth, rows[1].parent),
        (1, 0),
        ".mp4 hangs from Video"
    );
    assert!(rows[0].expanded && rows[0].expandable && !rows[1].expandable);
}

#[test]
fn a_click_on_an_extension_inside_a_category_highlights_it() {
    let mut window = open_categories();
    click_chevron(&mut window);
    window.click_row(2);
    assert_eq!(window.last_highlight(), Some(mkv()));
}

#[test]
fn a_click_on_a_category_highlights_all_of_it() {
    let window = open_on_the_video_category();
    assert_eq!(
        window.last_highlight(),
        Some(Highlight::Category(FileCategory::Video))
    );
}

/// The filter is for the whole category: its chip says «Type: Video».
#[test]
fn enter_on_a_category_asks_for_a_filter_on_its_type() {
    let mut window = open_on_the_video_category();
    window.headless.press_key(Key::Return);
    window.headless.settle();
    assert_eq!(
        window.last_filter(),
        Some((
            Highlight::Category(FileCategory::Video),
            "Type: Video".to_owned()
        ))
    );
}

#[test]
fn left_closes_an_open_category_and_right_opens_it_again() {
    let mut window = open_on_the_video_category();
    window.headless.press_key(Key::LeftArrow);
    window.headless.settle();
    assert_eq!(window.names(), ["Video", "Documents", "Images", "Other"]);
    window.headless.press_key(Key::RightArrow);
    window.headless.settle();
    assert_eq!(window.names().len(), 6);
}

#[test]
fn the_extensions_control_brings_back_the_extensions_without_a_highlight() {
    let mut window = open_on_the_video_category();
    // The first segment, left of the middle of the control that fills the rest of the header.
    window
        .headless
        .click(INSET + FIRST_SEGMENT_X, INSET + TABBAR / 2.0);
    window.headless.settle();
    assert_eq!(window.api().get_mode(), FileTypesMode::Extensions);
    assert_eq!(window.names().len(), 5);
    assert!(
        window.rows().iter().all(|row| !row.selected),
        "the highlight is on a category, which the extension rows are not"
    );
}

/// A new scan installs a new list on the same panel, as the app will.
#[test]
fn a_scan_with_no_files_lists_nothing_and_has_no_footer() {
    let window = Window::open(&tree());
    let mut empty = Tree {
        cluster_size: 4096,
        ..Tree::default()
    };
    let name_off = empty.names.push(b"C:\\");
    let root = empty.push(Entry {
        name_off,
        name_len: 3,
        flags: flag::PRESENT | flag::DIR,
        ..Entry::default()
    });
    empty.finish(root);
    install(&window.harness, &stats(&empty), |_| {}, |_, _| {});
    assert!(window.rows().is_empty());
    assert_eq!(
        window.api().get_columns_width(),
        PANEL_WIDTH,
        "the new list lays its columns out in the room the panel kept"
    );
    assert_eq!(window.harness.global::<FileTypesApi>().get_footer(), "");
}

/// `side-panel-min` (§ 2.1): the four columns at their narrowest (72 + 72 + 56 + 56) and the vertical scroll bar's band
/// (`scrollbar`, 10).
const PANEL_MIN: f32 = 266.0;
/// A panel so short that two of the five rows show: the scroll bar takes its band beside them (the header, the table's
/// header, two rows and the footer, a row tall).
const SHORT: f32 = TABBAR + HEADER + 3.0 * ROW;

/// § 2.1: at its narrowest the panel's columns fit beside the vertical scroll bar, so nothing scrolls sideways; a pixel
/// less and they would.
#[test]
fn at_its_narrowest_the_panel_never_scrolls_sideways() {
    let mut window = Window::open(&tree());
    assert_eq!(window.harness.get_panel_min(), PANEL_MIN);
    window.harness.set_panel_height(SHORT);
    window.harness.set_panel_width(PANEL_MIN);
    window.headless.settle();
    let (room, columns) = (window.api().get_room(), window.api().get_columns_width());
    assert!(
        room < PANEL_MIN,
        "the rows overflow, so the scroll bar takes its band: room {room}"
    );
    assert!(
        columns <= room,
        "the columns fit the room: {columns} in {room}"
    );

    window.harness.set_panel_width(PANEL_MIN - 1.0);
    window.headless.settle();
    let (room, columns) = (window.api().get_room(), window.api().get_columns_width());
    assert!(
        columns > room,
        "a pixel narrower, they would scroll sideways: {columns} in {room}"
    );
}

/// § 4.1: the figures follow the interface language. In Italian the sizes, the shares and the footer write the decimals
/// after a comma; in English after a point.
#[test]
fn the_figures_follow_the_interface_language() {
    let window = Window::open_in(&tree(), "it");
    assert_eq!(window.names()[0], ".mp4");
    assert_eq!(
        (window.text(0, 1), window.text(0, 2)),
        ("7,63".to_owned(), "72,7%".to_owned()),
        "8 000 000 bytes, 72.7% of the whole"
    );
    assert!(
        window
            .harness
            .global::<FileTypesApi>()
            .get_footer()
            .ends_with("10,5 MB"),
        "the footer's total: {}",
        window.harness.global::<FileTypesApi>().get_footer()
    );
}
