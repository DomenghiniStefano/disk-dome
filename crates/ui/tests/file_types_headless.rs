//! The side panel's file types off screen (`crates/ui/ui/file-types-panel.slint`), on the test window
//! `KitFileTypesHarness` over a small tree the test builds and totals with `diskdome_core::stats`: the rows by
//! extension (name, size with its unit, share, files, the swatch of the data colour), the footer, a click or a key that
//! highlights one row and the clear key and button that take it away, a double click or Enter that asks for a filter,
//! the Categories mode with its rows that open onto their extensions by the chevron and by → ←, and the list of a scan
//! with no files.

#![cfg(feature = "kit")]

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use diskdome_core::stats::Extension;
use diskdome_core::{Entry, FileCategory, Tree, flag, stats};
use diskdome_ui::file_types::{Highlight, install};
use diskdome_ui::generated::{
    Data, DataShade, FileCategory as UiCategory, FileTypesApi, FileTypesFilter, FileTypesMode,
    FileTypesTexts, KitFileTypesHarness, TableRow,
};
use diskdome_ui::{design_system, table_cells};
use dome_ui_headless::Headless;
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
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
/// Past the double-click interval, so a click after it is a new first click.
const AFTER_CLICKS: Duration = Duration::from_millis(600);

fn row_y(row: usize) -> f32 {
    INSET + TABBAR + HEADER + row as f32 * ROW + ROW / 2.0
}

/// Two turns of the loop: a change handler is seen in the next one.
fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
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
        settle(&mut headless);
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

    fn settle(&mut self) {
        settle(&mut self.headless);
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
        self.headless.wait(AFTER_CLICKS);
        self.headless.click(NAME_X, row_y(row));
        self.settle();
    }
}

/// How many buttons a screen reader finds named `label`.
fn buttons(harness: &KitFileTypesHarness, label: &str) -> usize {
    ElementHandle::find_by_accessible_label(harness, label)
        .filter(|element| element.accessible_role() == Some(AccessibleRole::Button))
        .count()
}

fn mkv() -> Highlight {
    Highlight::Extension(Extension::of("c.mkv"), FileCategory::Video)
}

/// One test, as the headless platform is installed once per thread (`docs/slint.md` › Off-screen tests): each part
/// goes on from where the one before left the panel.
#[test]
fn the_side_panel_lists_highlights_filters_groups_and_empties() {
    let mut window = Window::open(&tree());
    extensions_highlight_and_clear(&mut window);
    a_double_click_or_enter_asks_for_a_filter(&mut window);
    categories_group_the_rows_and_open_onto_their_extensions(&mut window);
    a_scan_with_no_files_lists_nothing_and_has_no_footer(&window);
}

/// The extensions are listed with their totals; a click or a key highlights, and clearing takes it away.
fn extensions_highlight_and_clear(window: &mut Window) {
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
    assert_eq!(
        window.names(),
        [".mp4", ".txt", ".mkv", ".png", "(no extension)"]
    );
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
    assert_eq!(window.api().get_footer(), "5 extensions · 10.5 MB");
    slint::select_bundled_translation("it").expect("Italian is bundled");
    assert_eq!(
        window.api().get_footer(),
        "5 estensioni · 10.5 MB",
        "the plural follows the language"
    );
    slint::select_bundled_translation("en").expect("English is the source");
    assert!(
        !window.api().get_highlighted(),
        "nothing is highlighted yet"
    );
    let bare_header = window.header_end();

    // A click highlights its row, and only that one.
    window.click_row(1);
    assert_eq!(
        window.last_highlight(),
        Some(Highlight::Extension(
            Extension::of("e.txt"),
            FileCategory::Document
        ))
    );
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
    let selected: Vec<bool> = window.rows().iter().map(|row| row.selected).collect();
    assert_eq!(selected, [false, true, false, false, false]);

    // The arrows move the highlight with the cursor, and the table draws it: the list tells it which rows changed.
    let fill = |window: &Window| {
        window
            .headless
            .pixel(EMPTY_NAME_X as usize, row_y(2) as usize)
    };
    let unselected = fill(window);
    window.headless.press_key(Key::DownArrow);
    window.settle();
    assert_eq!(
        window.last_highlight(),
        Some(mkv()),
        "↓ highlights the next row"
    );
    assert_ne!(fill(window), unselected, "the new row is drawn selected");

    // Esc clears it.
    window.headless.press_key(Key::Escape);
    window.settle();
    assert_eq!(window.highlights.borrow().last(), Some(&None));
    assert!(!window.api().get_highlighted());
    assert_eq!(
        window.header_end(),
        bare_header,
        "Esc takes the button away with the highlight"
    );
    assert!(window.rows().iter().all(|row| !row.selected));

    // The «Highlight» button, at the header's end, clears it too.
    window.click_row(2);
    assert_eq!(window.last_highlight(), Some(mkv()));
    window.headless.wait(AFTER_CLICKS);
    window
        .headless
        .click(INSET + PANEL_WIDTH - PAD - 10.0, INSET + TABBAR / 2.0);
    window.settle();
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

fn a_double_click_or_enter_asks_for_a_filter(window: &mut Window) {
    window.headless.wait(AFTER_CLICKS);
    window.headless.double_click(NAME_X, row_y(3));
    window.settle();
    let png = Highlight::Extension(Extension::of("d.png"), FileCategory::Image);
    assert_eq!(window.filters.borrow().len(), 1, "one filter asked");
    assert_eq!(
        window.last_filter(),
        Some((png, "Extension: .png".to_owned())),
        "a double click on .png: its chip says «Extension: .png»"
    );

    window.click_row(2);
    window.headless.press_key(Key::Return);
    window.settle();
    assert_eq!(
        window.last_filter(),
        Some((mkv(), "Extension: .mkv".to_owned())),
        "Enter on .mkv"
    );
}

fn categories_group_the_rows_and_open_onto_their_extensions(window: &mut Window) {
    // Esc first: the filter's clicks left a highlight, and its clear button would take the click meant for the control.
    window.headless.press_key(Key::Escape);
    window.settle();
    assert!(!window.api().get_highlighted());

    // The second segment of the control, at the right end of the header.
    window
        .headless
        .click(INSET + PANEL_WIDTH - PAD - 20.0, INSET + TABBAR / 2.0);
    window.settle();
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

    // The chevron opens a category without highlighting it.
    let highlights = window.highlights.borrow().len();
    window.headless.click(CHEVRON_X, row_y(0));
    window.settle();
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

    // A click on an extension inside highlights it, on the category all of it.
    window.click_row(2);
    assert_eq!(window.last_highlight(), Some(mkv()));
    window.click_row(0);
    assert_eq!(
        window.last_highlight(),
        Some(Highlight::Category(FileCategory::Video))
    );

    // Enter on a category asks for the whole category: its chip says «Type: Video».
    window.headless.press_key(Key::Return);
    window.settle();
    assert_eq!(
        window.last_filter(),
        Some((
            Highlight::Category(FileCategory::Video),
            "Type: Video".to_owned()
        ))
    );

    // ← closes the open category the cursor is on, → opens it again.
    window.headless.press_key(Key::LeftArrow);
    window.settle();
    assert_eq!(window.names(), ["Video", "Documents", "Images", "Other"]);
    window.headless.press_key(Key::RightArrow);
    window.settle();
    assert_eq!(window.names().len(), 6);

    // Back to the extensions: the first segment, left of the middle of the control that fills the rest of the header.
    window
        .headless
        .click(INSET + FIRST_SEGMENT_X, INSET + TABBAR / 2.0);
    window.settle();
    assert_eq!(window.api().get_mode(), FileTypesMode::Extensions);
    assert_eq!(window.names().len(), 5);
    assert!(
        window.rows().iter().all(|row| !row.selected),
        "the highlight is on a category, which the extension rows are not"
    );
}

/// A new scan installs a new list on the same panel, as the app will.
fn a_scan_with_no_files_lists_nothing_and_has_no_footer(window: &Window) {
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
    settle(&mut window.headless);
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
    settle(&mut window.headless);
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
