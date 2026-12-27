//! Explore on a scanned drive (`crates/ui/ui/screens/explore.slint`, `docs/screens.md` § 2.1, § 4.4, § 4.9, § 6.1): the
//! tree's rows as the Table's Slint `Model` (`explore_tree::TreeRows`, only the rows in view built), the columns laid out
//! in the table's room (`crate::table_columns`) and shown, hidden or moved by its Columns… menu and its headers, the
//! sort, the map under the table (`map_view::MapView`: drawn again
//! only on a resize, a zoom or a new theme) with its breadcrumb, and the one selection both share, kept by entry so it
//! survives a folder opened, a sort or a redraw. Each scanned drive keeps its own Explore (§ 2.1: «switching tab is
//! instant: each scanned tab keeps its model, selection, expanded folders and zoom»), its side panel's list included;
//! the columns and the sort are the window's, one table look for every drive (§ 4.9). `install` wires the screen's
//! `ExploreApi` once; `show` gives it a drive's scan (the poll timer of `crate::scan` calls it when the current tab's
//! scan ends or the tab becomes current) with what `prepare` read of it on the scan's worker, `forget` drops a drive's
//! (its tree replaced, or its tab closed).

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use diskdome_core::Tree;
use diskdome_core::stats::Stats;
use diskdome_treemap::{MapSource, Theme as MapTheme};
use dome_ui::table_columns::{Column, TableColumns};
use slint::{
    ComponentHandle, Image, Model, ModelNotify, ModelRc, ModelTracker, SharedString, VecModel, Weak,
};

use crate::explore_tree::{Sort, SortKey, TreeRows};
use crate::file_types::{FileTypes, Highlight, Look, WindowLook};
use crate::generated::{
    BreadcrumbItem, ExploreApi, FileTypesFilter, InkTone, MainWindow, TableCell, TableColumn,
    TableEntryKind, TableGesture, TableRow, TableSortDirection, TableTreeAction,
};
use crate::map_view::{Colours, EMPTY_RECT, MapView, TreeDrive, map_direction, rect, rgb};
use crate::table_cells::{
    cell, count_cell, date_cell, flat_row, percent_cell, percent_text, size_cell, size_text,
};
use crate::table_columns::{ColumnSpec, ColumnsState};

/// The columns' ids, in the order of `ExploreApi.column-specs`: Name, Size, % of the folder, Allocated, Files,
/// Modified, Created.
const NAME: &str = "name";
const SIZE: &str = "size";
const SHARE: &str = "share";
const ALLOCATED: &str = "allocated";
const FILES: &str = "files";
const MODIFIED: &str = "modified";
const CREATED: &str = "created";
const COLUMNS: [&str; 7] = [NAME, SIZE, SHARE, ALLOCATED, FILES, MODIFIED, CREATED];
/// The columns § 4.9 leaves hidden in the Tree until the user shows them.
const HIDDEN: [&str; 1] = [CREATED];

/// A window that shows Explore: the main window, and its test window.
pub trait ExploreWindow: ComponentHandle + 'static {
    fn api(&self) -> ExploreApi<'_>;
    /// The window's data colours, which the map is drawn with (the side panel's swatches').
    fn look(&self) -> Box<dyn Look>;
    /// The side panel's list of the file types of `stats`, in the panel's mode now.
    fn file_types(&self, stats: &Stats) -> Rc<FileTypes>;
    /// Gives the window's side panel `types`; a click on one is heard by `on_highlight`.
    fn show_file_types(&self, types: Rc<FileTypes>, on_highlight: Box<dyn Fn(Option<Highlight>)>);
}

macro_rules! explore_window {
    ($window:ty) => {
        impl ExploreWindow for $window {
            fn api(&self) -> ExploreApi<'_> {
                self.global::<ExploreApi>()
            }

            fn look(&self) -> Box<dyn Look> {
                Box::new(WindowLook(self.as_weak()))
            }

            fn file_types(&self, stats: &Stats) -> Rc<FileTypes> {
                crate::file_types::list(self, stats)
            }

            fn show_file_types(
                &self,
                types: Rc<FileTypes>,
                on_highlight: Box<dyn Fn(Option<Highlight>)>,
            ) {
                // The filter bar a double click adds a chip to is not built yet (§ 6.6, its own card).
                crate::file_types::attach(
                    self,
                    types,
                    on_highlight,
                    |_: Highlight, _: FileTypesFilter| {},
                );
            }
        }
    };
}

explore_window!(MainWindow);
#[cfg(feature = "kit")]
explore_window!(crate::generated::KitExploreHarness);

thread_local! {
    // shortcut: one Explore per thread, the main window's (each test runs its own thread); a second window showing
    // Explore would need its explorer kept with it.
    static EXPLORER: RefCell<Option<Rc<dyn Any>>> = const { RefCell::new(None) };
}

/// Wires the main window's Explore once, before any scan.
pub fn install(window: &MainWindow) {
    install_on(window);
}

/// What Explore needs of a scan besides its rows, read in passes over every entry: the totals per file type (the side
/// panel's) and every file's colour in the map. The scan's worker prepares them (`crate::scan`), so the interface's
/// thread only installs them when the scan ends.
pub struct Prepared {
    stats: Stats,
    drive: TreeDrive,
    /// The table's rows, which count every folder's folders once (`TreeRows::new`).
    rows: TreeRows,
}

impl Prepared {
    /// The totals per file type, which the scan's summary keeps too (`crate::scan`).
    pub fn stats(&self) -> &Stats {
        &self.stats
    }
}

/// [`Prepared`] for `tree`: seconds on a large drive, so off the interface's thread.
pub fn prepare(tree: Arc<Tree>) -> Prepared {
    let stats = diskdome_core::stats(&tree);
    Prepared {
        rows: TreeRows::new(tree.clone()),
        drive: TreeDrive::new(tree, &stats),
        stats,
    }
}

/// Shows `drive`'s scan `tree` in the main window's Explore: as the user left it when Explore has shown this tree for
/// the drive before, else a new scan, its root open, nothing selected, built from `prepared` when it was prepared for
/// this tree (computed here otherwise).
pub fn show(window: &MainWindow, drive: &str, tree: Arc<Tree>, prepared: Option<Prepared>) {
    show_on(window, drive, tree, prepared);
}

/// Drops `drive`'s Explore in the main window, and with it its hold on the tree.
pub fn forget(drive: &str) {
    forget_on::<MainWindow>(drive);
}

/// Where Explore is on a drive (`docs/screens.md` § 6.11): what Back puts back. Entries of one scan's tree; a place
/// taken from another scan of the drive is never applied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExplorePlace {
    /// The selected entries, sorted.
    pub selected: Vec<u32>,
    /// The entry under the table's cursor.
    pub cursor: Option<u32>,
    /// The folder the map is zoomed into (the drive's root when it is not).
    pub zoom: u32,
    /// The tree these entries are of, by its address.
    tree: usize,
}

/// Where `drive`'s Explore is in the main window now; none before it was first shown.
pub fn place(drive: &str) -> Option<ExplorePlace> {
    explorer::<MainWindow>()?.place(drive)
}

/// Puts `drive`'s Explore back at `place` in the main window: its selection, cursor and zoom, drawn at once when it is
/// the one shown. Nothing when the drive has been scanned again since.
pub fn restore(window: &MainWindow, drive: &str, place: &ExplorePlace) {
    if let Some(explorer) = explorer::<MainWindow>() {
        explorer.restore(window, drive, place);
    }
}

/// The identity a place keeps of its tree.
fn tree_id(tree: &Tree) -> usize {
    std::ptr::from_ref(tree).addr()
}

/// [`install`] on any window that shows Explore.
pub fn install_on<C: ExploreWindow>(window: &C) {
    let api = window.api();
    let explorer = Rc::new(Explorer {
        window: window.as_weak(),
        columns: columns_of(api.get_column_specs()),
        sort: Cell::new(Sort::DEFAULT),
        sorted: Cell::new(SIZE),
        scans: RefCell::default(),
        notify: ModelNotify::default(),
    });
    explorer.show_columns(&api);
    api.set_sort_direction(TableSortDirection::Descending);
    Explorer::wire(&explorer, window);
    let any: Rc<dyn Any> = explorer;
    EXPLORER.set(Some(any));
}

/// [`show`] on any window that shows Explore; wires it first if [`install_on`] was not called.
pub fn show_on<C: ExploreWindow>(
    window: &C,
    drive: &str,
    tree: Arc<Tree>,
    prepared: Option<Prepared>,
) {
    if explorer::<C>().is_none() {
        install_on(window);
    }
    if let Some(explorer) = explorer::<C>() {
        explorer.show(window, drive, tree, prepared);
    }
}

/// [`forget`] on any window that shows Explore.
pub fn forget_on<C: ExploreWindow>(drive: &str) {
    if let Some(explorer) = explorer::<C>() {
        explorer.forget(drive);
    }
}

/// This thread's explorer, if it was installed on a window of type `C`.
fn explorer<C: ExploreWindow>() -> Option<Rc<Explorer<C>>> {
    EXPLORER
        .with_borrow(Clone::clone)
        .and_then(|any| any.downcast::<Explorer<C>>().ok())
}

/// One drive's scan as Explore shows it.
struct Explore {
    /// The drive it belongs to («C:»).
    drive: SharedString,
    rows: TreeRows,
    /// The selected entries, sorted (§ 6.1: one selection, kept by entry).
    selected: Vec<u32>,
    /// The entry a Shift gesture extends from.
    anchor: Option<u32>,
    /// The table's cursor while another drive is shown, by entry.
    cursor: Option<u32>,
    /// The map under the table; its `selected` follows `selected` (§ 6.1: one selection).
    map: MapView,
    /// The side panel's list of the same scan, with its mode, open categories and highlight.
    types: Rc<FileTypes>,
}

impl Explore {
    fn new(drive: &str, rows: TreeRows, map: TreeDrive, types: Rc<FileTypes>) -> Self {
        Self {
            drive: SharedString::from(drive),
            map: MapView::new(map),
            rows,
            selected: Vec::new(),
            anchor: None,
            cursor: None,
            types,
        }
    }

    /// Whether this is a scan of `tree` itself.
    fn shows(&self, tree: &Tree) -> bool {
        std::ptr::eq(self.rows.tree(), tree)
    }

    fn is_selected(&self, entry: u32) -> bool {
        self.selected.binary_search(&entry).is_ok()
    }

    fn set_selected(&mut self, mut entries: Vec<u32>) {
        entries.sort_unstable();
        entries.dedup();
        self.selected = entries;
    }

    /// The entries of the rows from `from` to `to`, both in.
    fn entries_between(&self, from: usize, to: usize) -> Vec<u32> {
        (from.min(to)..=from.max(to))
            .filter_map(|row| self.rows.entry(row))
            .collect()
    }

    /// § 6.1 in the table: a click selects one row, Ctrl+click adds or removes it, Shift+click selects from the anchor,
    /// Ctrl+Shift+click adds that range, Ctrl+A the rows of the cursor's folder, Esc clears.
    fn select(&mut self, row: i32, gesture: TableGesture) {
        let row = usize::try_from(row)
            .ok()
            .filter(|&row| row < self.rows.len());
        let entry = row.and_then(|row| self.rows.entry(row));
        match (gesture, row, entry) {
            (TableGesture::Clear, _, _) => {
                self.selected.clear();
                self.anchor = None;
            }
            (TableGesture::All | TableGesture::Level, Some(row), _) => {
                self.set_selected(self.rows.level_entries(row));
            }
            (TableGesture::Only, _, Some(entry)) => {
                self.selected = vec![entry];
                self.anchor = Some(entry);
            }
            (TableGesture::Toggle, _, Some(entry)) => {
                match self.selected.binary_search(&entry) {
                    Ok(at) => {
                        self.selected.remove(at);
                    }
                    Err(at) => self.selected.insert(at, entry),
                }
                self.anchor = Some(entry);
            }
            (TableGesture::Extend | TableGesture::ExtendAdd, Some(row), Some(entry)) => {
                let from = self
                    .anchor
                    .and_then(|anchor| self.rows.row_of(anchor))
                    .unwrap_or(row);
                let mut range = self.entries_between(from, row);
                if gesture == TableGesture::ExtendAdd {
                    range.extend_from_slice(&self.selected);
                }
                self.set_selected(range);
                if self.anchor.is_none() {
                    self.anchor = Some(entry);
                }
            }
            (
                TableGesture::All
                | TableGesture::Level
                | TableGesture::Only
                | TableGesture::Toggle
                | TableGesture::Extend
                | TableGesture::ExtendAdd,
                _,
                _,
            ) => {}
        }
    }

    /// Row `row` as the table draws it: its cells in the shown columns' order, its place in the tree, its selection.
    fn row(&self, row: usize, columns: &ColumnsState) -> Option<TableRow> {
        let place = self.rows.locate(row)?;
        let entry = place.entry;
        let tree = self.rows.tree();
        let at = entry as usize;
        let size = tree.size[at];
        let folder_size = place
            .folder
            .map_or(size, |folder| tree.size[folder as usize]);
        let cells = columns.cells(|id| match id {
            NAME => cell(tree.name(entry).to_owned(), InkTone::Normal),
            SIZE => size_cell(size, InkTone::Normal),
            SHARE => percent_cell(size, folder_size),
            ALLOCATED => size_cell(tree.alloc_bytes(entry), InkTone::Normal),
            FILES => count_cell(tree.files_inside(entry)),
            MODIFIED => date_cell(tree.mtime[at]),
            CREATED => date_cell(tree.ctime[at]),
            _ => TableCell::default(),
        });
        Some(TableRow {
            depth: i32::try_from(place.depth).unwrap_or(i32::MAX),
            parent: place.parent.map_or(-1, dome_ui::to_int),
            expandable: self.rows.expandable(row),
            expanded: self.rows.expanded(row),
            kind: if tree.is_dir(entry) {
                TableEntryKind::Folder
            } else {
                TableEntryKind::File
            },
            ..flat_row(cells, self.is_selected(entry))
        })
    }
}

/// Explore's columns from what its screen says each one is (`ExploreApi.column-specs`, in the order of `COLUMNS`):
/// Name takes the room the others leave; the `HIDDEN` ones wait in the Columns… menu.
fn columns_of(specs: ModelRc<TableColumn>) -> ColumnsState {
    let specs: Vec<TableColumn> = specs.iter().collect();
    let model = TableColumns::new(
        COLUMNS
            .iter()
            .zip(&specs)
            .map(|(&id, spec)| {
                if id == NAME {
                    Column::elastic(id, spec.width, spec.min_width, true)
                } else {
                    Column::new(id, spec.width, !HIDDEN.contains(&id)).with_min(spec.min_width)
                }
            })
            .collect(),
    );
    let specs = COLUMNS
        .iter()
        .zip(specs)
        .map(|(&id, spec)| ColumnSpec {
            id,
            title: spec.title,
            kind: spec.kind,
        })
        .collect();
    ColumnsState::new(model, specs)
}

/// Every scanned drive's Explore, and the one the window shows.
#[derive(Default)]
struct Scans {
    list: Vec<Explore>,
    shown: Option<usize>,
}

impl Scans {
    fn shown(&self) -> Option<&Explore> {
        self.list.get(self.shown?)
    }

    fn shown_mut(&mut self) -> Option<&mut Explore> {
        let at = self.shown?;
        self.list.get_mut(at)
    }

    fn position(&self, drive: &str) -> Option<usize> {
        self.list.iter().position(|explore| explore.drive == drive)
    }

    /// Drops `drive`'s Explore; whether it was the one shown.
    fn forget(&mut self, drive: &str) -> bool {
        let Some(at) = self.position(drive) else {
            return false;
        };
        self.list.remove(at);
        let was_shown = self.shown == Some(at);
        self.shown = match self.shown {
            Some(shown) if shown == at => None,
            Some(shown) if shown > at => Some(shown - 1),
            other => other,
        };
        was_shown
    }
}

/// Explore's state in a window, the table's model, and the window it answers.
struct Explorer<C: ExploreWindow> {
    window: Weak<C>,
    /// The table's columns, the window's: one table look for every drive (§ 4.9).
    columns: ColumnsState,
    /// The table's sort, the window's too: a drive shown again is sorted by it.
    sort: Cell<Sort>,
    /// The column the rows are sorted by, which keeps its header's arrow wherever the user moves it.
    sorted: Cell<&'static str>,
    scans: RefCell<Scans>,
    notify: ModelNotify,
}

impl<C: ExploreWindow> Model for Explorer<C> {
    type Data = TableRow;

    fn row_count(&self) -> usize {
        self.scans
            .borrow()
            .shown()
            .map_or(0, |explore| explore.rows.len())
    }

    fn row_data(&self, row: usize) -> Option<TableRow> {
        self.scans.borrow().shown()?.row(row, &self.columns)
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
}

impl<C: ExploreWindow> Explorer<C> {
    /// Runs `change` on the scan shown (nothing before one), then gives the table its rows again and the map the
    /// table's selection.
    fn change(&self, change: impl FnOnce(&mut Explore, &ExploreApi<'_>)) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let api = window.api();
        {
            let mut scans = self.scans.borrow_mut();
            let Some(explore) = scans.shown_mut() else {
                return;
            };
            change(explore, &api);
            explore.map.selected = explore.selected.clone();
            show_selection(&api, explore);
        }
        self.notify.reset();
    }

    /// Runs `change` on the map of the scan shown (nothing before one), then shows what it changed; a selection made in
    /// the map becomes the table's.
    fn map_change(&self, change: impl FnOnce(&mut MapView) -> Show) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let api = window.api();
        {
            let mut scans = self.scans.borrow_mut();
            let Some(explore) = scans.shown_mut() else {
                return;
            };
            match change(&mut explore.map) {
                Show::Nothing => return,
                Show::Hover => {
                    show_hover(&api, &explore.map);
                    return;
                }
                Show::Selection => {}
                Show::Highlight => {
                    let buffer = explore.map.paint(&map_colours(&api, &*window.look()));
                    show_drawn(&api, &window, &mut explore.map, buffer);
                }
                Show::Map => {
                    let buffer = explore.map.draw(&map_colours(&api, &*window.look()));
                    show_drawn(&api, &window, &mut explore.map, buffer);
                    show_hover(&api, &explore.map);
                    show_trail(&api, &explore.map);
                }
            }
            explore.set_selected(explore.map.selected.clone());
            show_selection(&api, explore);
        }
        self.notify.reset();
    }

    /// The columns laid out in the room the screen last reported, the Columns… menu that lists them, and the sorted
    /// column's place among them (-1 while it is hidden).
    fn show_columns(&self, api: &ExploreApi<'_>) {
        self.columns.set_room(api.get_room());
        api.set_columns(self.columns.columns());
        api.set_columns_width(self.columns.columns_width());
        api.set_columns_menu(
            self.columns
                .menu(api.get_columns_title(), api.get_columns_pinned()),
        );
        api.set_sort_column(self.columns.position_of(self.sorted.get()));
    }

    /// Changes which columns are shown or their order (the Columns… menu, a drag), then gives the table the columns
    /// again and every row its cells in the new order.
    fn reorder(&self, change: impl FnOnce(&ColumnsState)) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let api = window.api();
        change(&self.columns);
        api.set_drop_slot(-1);
        self.show_columns(&api);
        self.notify.reset();
    }

    /// `drive`'s Explore in the window: the one kept for this very tree, else a new one in its place.
    fn show(self: &Rc<Self>, window: &C, drive: &str, tree: Arc<Tree>, prepared: Option<Prepared>) {
        let api = window.api();
        let types = {
            let mut scans = self.scans.borrow_mut();
            let found = scans.position(drive);
            let kept = found.filter(|&at| scans.list[at].shows(&tree));
            if kept.is_some() && kept == scans.shown {
                return;
            }
            if let Some(shown) = scans.shown_mut() {
                shown.cursor = cursor_entry(shown, &api);
            }
            let at = kept.unwrap_or_else(|| {
                let prepared = prepared
                    .filter(|parts| std::ptr::eq(parts.drive.tree(), &*tree))
                    .unwrap_or_else(|| prepare(tree.clone()));
                let types = window.file_types(&prepared.stats);
                let explore = Explore::new(drive, prepared.rows, prepared.drive, types);
                match found {
                    Some(at) => {
                        scans.list[at] = explore;
                        at
                    }
                    None => {
                        scans.list.push(explore);
                        scans.list.len() - 1
                    }
                }
            });
            scans.shown = Some(at);
            let explore = &mut scans.list[at];
            if explore.rows.sort() != self.sort.get() {
                explore.rows.sort_by(self.sort.get());
            }
            // The map is drawn when the screen hands its size over again (`shown`, below): a size it never had.
            explore.map.size = (0, 0);
            explore.map.hover = None;
            api.set_cursor_row(
                explore
                    .cursor
                    .and_then(|entry| explore.rows.row_of(entry))
                    .map_or(-1, dome_ui::to_int),
            );
            show_selection(&api, explore);
            show_hover(&api, &explore.map);
            show_trail(&api, &explore.map);
            explore.types.clone()
        };
        self.show_columns(&api);
        api.set_map_buffer(Image::default());
        api.set_map_labels(ModelRc::default());
        api.set_rows(ModelRc::from(self.clone()));
        self.notify.reset();
        // The side panel totals the same scan; a click there dims the map but for that extension or category (§ 4.4).
        let e = self.clone();
        window.show_file_types(
            types,
            Box::new(move |highlight| {
                e.map_change(|map| {
                    map.highlight = highlight;
                    Show::Highlight
                });
            }),
        );
        api.set_shown(api.get_shown().wrapping_add(1));
    }

    /// Drops `drive`'s Explore; the table empties if it was the one shown.
    fn forget(&self, drive: &str) {
        let was_shown = self.scans.borrow_mut().forget(drive);
        if was_shown {
            self.notify.reset();
        }
    }

    /// Where `drive`'s Explore is: the cursor read from the table when it is the one shown.
    fn place(&self, drive: &str) -> Option<ExplorePlace> {
        let scans = self.scans.borrow();
        let at = scans.position(drive)?;
        let explore = &scans.list[at];
        let cursor = if scans.shown == Some(at) {
            let window = self.window.upgrade()?;
            cursor_entry(explore, &window.api())
        } else {
            explore.cursor
        };
        Some(ExplorePlace {
            selected: explore.selected.clone(),
            cursor,
            zoom: explore.map.root(),
            tree: tree_id(explore.rows.tree()),
        })
    }

    /// Puts `drive`'s Explore back at `place`, if `place` is of its tree; the screen shows it when it is the one shown.
    fn restore(&self, window: &C, drive: &str, place: &ExplorePlace) {
        let api = window.api();
        {
            let mut scans = self.scans.borrow_mut();
            let Some(at) = scans.position(drive) else {
                return;
            };
            let shown = scans.shown == Some(at);
            let explore = &mut scans.list[at];
            let tree = explore.rows.tree();
            let fits = |entry: &u32| (*entry as usize) < tree.len();
            if tree_id(tree) != place.tree
                || !fits(&place.zoom)
                || !place.selected.iter().all(fits)
                || !place.cursor.iter().all(fits)
            {
                return;
            }
            let zoomed = explore.map.zoom_back_to(place.zoom);
            explore.set_selected(place.selected.clone());
            explore.map.selected = explore.selected.clone();
            explore.cursor = place.cursor;
            if !shown {
                return;
            }
            api.set_cursor_row(
                place
                    .cursor
                    .and_then(|entry| explore.rows.row_of(entry))
                    .map_or(-1, dome_ui::to_int),
            );
            // A map not measured yet is drawn when the screen hands its size over.
            if zoomed && explore.map.size != (0, 0) {
                let buffer = explore.map.draw(&map_colours(&api, &*window.look()));
                show_drawn(&api, window, &mut explore.map, buffer);
                show_hover(&api, &explore.map);
                show_trail(&api, &explore.map);
            }
            show_selection(&api, explore);
        }
        self.notify.reset();
    }

    fn wire(this: &Rc<Self>, window: &C) {
        let api = window.api();
        let e = this.clone();
        api.on_select(move |row, gesture| e.change(|explore, _| explore.select(row, gesture)));
        let e = this.clone();
        api.on_tree_requested(move |row, action| {
            e.change(|explore, api| open_or_close(explore, api, row, Some(action)));
        });
        let e = this.clone();
        api.on_activated(move |row| {
            e.change(|explore, api| open_or_close(explore, api, row, None))
        });
        let e = this.clone();
        api.on_sort_requested(move |column, direction| {
            e.change(|explore, api| {
                let Some(id) = e.columns.id_at(column) else {
                    return;
                };
                let cursor = cursor_entry(explore, api);
                let sort = Sort {
                    key: sort_key(id),
                    descending: direction == TableSortDirection::Descending,
                };
                e.sort.set(sort);
                e.sorted.set(id);
                explore.rows.sort_by(sort);
                api.set_sort_column(column);
                api.set_sort_direction(direction);
                put_cursor(explore, api, cursor);
            });
        });
        let e = this.clone();
        api.on_room_reported(move |_| {
            if let Some(window) = e.window.upgrade() {
                e.show_columns(&window.api());
            }
        });
        let e = this.clone();
        api.on_column_resized(move |column, width| {
            if let Some(window) = e.window.upgrade() {
                e.columns.resize(column, width);
                e.show_columns(&window.api());
            }
        });
        Self::wire_column_moves(this, &api);
        Self::wire_map(this, &api);
    }

    /// The Columns… menu and the headers' drags (§ 4.9): a column shown, hidden or moved, the defaults restored.
    fn wire_column_moves(this: &Rc<Self>, api: &ExploreApi<'_>) {
        let e = this.clone();
        api.on_column_dragged(move |x| {
            if let Some(window) = e.window.upgrade() {
                window.api().set_drop_slot(e.columns.drop_slot(x));
            }
        });
        let e = this.clone();
        api.on_column_moved(move |from, to| e.reorder(|columns| columns.move_column(from, to)));
        let e = this.clone();
        api.on_column_toggled(move |id| e.reorder(|columns| columns.toggle(&id)));
        let e = this.clone();
        api.on_columns_restore_requested(move || e.reorder(ColumnsState::restore));
    }

    /// The map's events: its size and theme, the pointer, the selection, the keys and the zoom (§ 4.4, § 6.1).
    fn wire_map(this: &Rc<Self>, api: &ExploreApi<'_>) {
        let e = this.clone();
        api.on_map_resized(move |width, height| {
            e.map_change(|map| shown_if(map.resize(width, height), Show::Map));
        });
        let e = this.clone();
        api.on_map_restyled(move || {
            e.map_change(|map| {
                if map.size == (0, 0) {
                    Show::Nothing
                } else {
                    Show::Map
                }
            });
        });
        let e = this.clone();
        api.on_map_pointer_moved(move |x, y| {
            e.map_change(|map| {
                map.hover = map.hit(x, y);
                Show::Hover
            });
        });
        let e = this.clone();
        api.on_map_pointer_left(move || {
            e.map_change(|map| {
                map.hover = None;
                Show::Hover
            });
        });
        let e = this.clone();
        api.on_map_clicked(move |x, y, control, shift| {
            e.map_change(|map| {
                map.click(x, y, control, shift);
                Show::Selection
            });
        });
        let e = this.clone();
        api.on_map_released(move |dragged| {
            e.map_change(|map| {
                map.release(dragged);
                Show::Selection
            });
        });
        let e = this.clone();
        api.on_map_context_menu(move |x, y| {
            e.map_change(|map| {
                map.context_menu(x, y);
                Show::Selection
            });
        });
        let e = this.clone();
        api.on_map_stepped(move |direction, control, shift| {
            e.map_change(|map| {
                shown_if(
                    map.step(map_direction(direction), control, shift),
                    Show::Selection,
                )
            });
        });
        let e = this.clone();
        api.on_map_cursor_selected(move |control, shift| {
            e.map_change(|map| shown_if(map.select_cursor(control, shift), Show::Selection));
        });
        let e = this.clone();
        api.on_map_double_clicked(move |x, y| e.map_change(|map| zoom_at(map, x, y)));
        let e = this.clone();
        api.on_map_zoomed_in_at(move |x, y| e.map_change(|map| zoom_at(map, x, y)));
        let e = this.clone();
        api.on_map_zoomed_in(move || {
            e.map_change(|map| {
                let zoomed = map
                    .selected
                    .first()
                    .copied()
                    .is_some_and(|entry| map.zoom_to(entry));
                shown_if(zoomed, Show::Map)
            });
        });
        let e = this.clone();
        api.on_map_zoomed_out(move || e.map_change(|map| shown_if(map.zoom_out(), Show::Map)));
        let e = this.clone();
        api.on_trail_activated(move |index| {
            e.map_change(|map| {
                let folder = usize::try_from(index)
                    .ok()
                    .and_then(|at| map.trail().get(at).copied());
                shown_if(
                    folder.is_some_and(|folder| map.zoom_back_to(folder)),
                    Show::Map,
                )
            });
        });
    }
}

/// What a change of the map asks the screen to show again.
enum Show {
    Nothing,
    Hover,
    /// The outlines, and the table's selection.
    Selection,
    /// The buffer drawn again over the same layout, the side panel's highlight dimming the rest, and the names.
    Highlight,
    /// The buffer, the names, the breadcrumb, and everything over them.
    Map,
}

/// `show` when the change happened, nothing otherwise.
fn shown_if(changed: bool, show: Show) -> Show {
    if changed { show } else { Show::Nothing }
}

/// Zooms to the folder of the item at a pixel (a double click, Ctrl+wheel forward); nothing there, nothing to do.
fn zoom_at(map: &mut MapView, x: i32, y: i32) -> Show {
    let zoomed = map.hit(x, y).is_some_and(|hit| map.zoom_to(hit.entry));
    shown_if(zoomed, Show::Map)
}

/// The one selection, in the table's flag and count and in the map's outlines and cursor.
fn show_selection(api: &ExploreApi<'_>, explore: &Explore) {
    api.set_has_selection(!explore.selected.is_empty());
    api.set_selected_count(dome_ui::to_int(explore.selected.len()));
    api.set_map_selected_rects(ModelRc::new(VecModel::from(explore.map.selected_rects())));
    api.set_map_cursor_rect(explore.map.cursor_rect().unwrap_or(EMPTY_RECT));
}

/// A buffer just drawn, and the names over it at the window's scale (faded where the buffer is dimmed).
fn show_drawn(
    api: &ExploreApi<'_>,
    window: &impl ComponentHandle,
    map: &mut MapView,
    buffer: slint::SharedPixelBuffer<slint::Rgba8Pixel>,
) {
    api.set_map_buffer(Image::from_rgba8(buffer));
    let labels = map.labels(window.window().scale_factor());
    api.set_map_labels(ModelRc::new(VecModel::from(labels)));
}

/// The item under the pointer: its outline, and its name, size and share of the map's root for the header.
fn show_hover(api: &ExploreApi<'_>, map: &MapView) {
    api.set_map_hover_rect(map.hover.map_or(EMPTY_RECT, |hit| rect(hit.rect)));
    let (name, size, share) = map.hover.map_or_else(Default::default, |hit| {
        let size = map.drive.size(hit.entry);
        (
            map.drive.name(hit.entry).to_owned(),
            size_text(size as f64),
            percent_text(size, map.drive.size(map.root())),
        )
    });
    api.set_hovered_name(SharedString::from(name));
    api.set_hovered_size(SharedString::from(size));
    api.set_hovered_share(SharedString::from(share));
}

/// The breadcrumb: the folders from the drive down to the map's root.
fn show_trail(api: &ExploreApi<'_>, map: &MapView) {
    let items: Vec<BreadcrumbItem> = map
        .trail()
        .into_iter()
        .map(|folder| BreadcrumbItem {
            text: SharedString::from(map.drive.name(folder)),
            ..BreadcrumbItem::default()
        })
        .collect();
    api.set_trail(ModelRc::new(VecModel::from(items)));
}

/// What the screen says its theme looks like now, and the window's data colours.
fn map_colours(api: &ExploreApi<'_>, look: &dyn Look) -> Colours {
    let theme = MapTheme {
        bg: rgb(api.get_map_bg()),
        ink: rgb(api.get_map_ink()),
        surface: rgb(api.get_map_surface()),
        line: rgb(api.get_map_line()),
    };
    Colours::new(theme, api.get_map_dimmed(), look)
}

/// What a column sorts by: the share of the folder as the size (§ 4.3).
fn sort_key(id: &str) -> SortKey {
    match id {
        NAME => SortKey::Name,
        ALLOCATED => SortKey::Allocated,
        FILES => SortKey::Files,
        MODIFIED => SortKey::Modified,
        CREATED => SortKey::Created,
        _ => SortKey::Size,
    }
}

/// The entry under the table's cursor.
fn cursor_entry(explore: &Explore, api: &ExploreApi<'_>) -> Option<u32> {
    usize::try_from(api.get_cursor_row())
        .ok()
        .and_then(|row| explore.rows.entry(row))
}

/// Puts the cursor back on `entry` once the rows moved (none when it left the view).
fn put_cursor(explore: &Explore, api: &ExploreApi<'_>, entry: Option<u32>) {
    if let Some(entry) = entry {
        api.set_cursor_row(explore.rows.row_of(entry).map_or(-1, dome_ui::to_int));
    }
}

/// Opens or closes the folder at `row` as the table asks (`None`: Enter or a double click, which flips it); a cursor
/// inside a folder that closes goes to the folder.
fn open_or_close(
    explore: &mut Explore,
    api: &ExploreApi<'_>,
    row: i32,
    action: Option<TableTreeAction>,
) {
    let Ok(row) = usize::try_from(row) else {
        return;
    };
    let cursor = cursor_entry(explore, api);
    let action = action.unwrap_or(if explore.rows.expanded(row) {
        TableTreeAction::Collapse
    } else {
        TableTreeAction::Expand
    });
    match action {
        TableTreeAction::Expand => {
            explore.rows.expand(row);
        }
        TableTreeAction::Collapse => {
            explore.rows.collapse(row);
        }
        TableTreeAction::ExpandAll => explore.rows.expand_all(row),
    }
    let kept = cursor.filter(|&entry| explore.rows.row_of(entry).is_some());
    put_cursor(explore, api, kept.or(explore.rows.entry(row)));
}
