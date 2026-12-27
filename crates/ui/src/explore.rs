//! Explore on a scanned drive (`crates/ui/ui/screens/explore.slint`, `docs/screens.md` § 2.1, § 4.9, § 6.1): the
//! tree's rows as the Table's Slint `Model` (`explore_tree::TreeRows`, only the rows in view built), the columns laid out
//! in the table's room (`dome_ui::table_columns`), the sort, and the selection, kept by entry so it survives a folder
//! opened or a sort. `install` wires the screen's `ExploreApi` once; `show` gives it a scan (the scan's worker calls
//! it when a scan ends, `crate::scan`).

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use diskdome_core::Tree;
use dome_ui::table_columns::{Column, TableColumns};
use slint::{ComponentHandle, Model, ModelNotify, ModelRc, ModelTracker, VecModel, Weak};

use crate::explore_tree::{Sort, SortKey, TreeRows};
use crate::generated::{
    ExploreApi, InkTone, MainWindow, TableCell, TableColumn, TableEntryKind, TableGesture,
    TableRow, TableSortDirection, TableTreeAction,
};
use crate::table_cells::{cell, flat_row, percent_cell, size_cell};

/// The columns' ids, in the order of `ExploreApi.column-specs`: Name, Size, % of the folder, Allocated.
const NAME: &str = "name";
const SIZE: &str = "size";
const SHARE: &str = "share";
const ALLOCATED: &str = "allocated";
const COLUMNS: [&str; 4] = [NAME, SIZE, SHARE, ALLOCATED];

/// A window that shows Explore: the main window, and its test window.
pub trait ExploreWindow: ComponentHandle + 'static {
    fn api(&self) -> ExploreApi<'_>;
}

macro_rules! explore_window {
    ($window:ty) => {
        impl ExploreWindow for $window {
            fn api(&self) -> ExploreApi<'_> {
                self.global::<ExploreApi>()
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

/// Shows `tree` in the main window's Explore: a new scan, its root open, nothing selected.
pub fn show(window: &MainWindow, tree: Arc<Tree>) {
    show_on(window, tree);
}

/// [`install`] on any window that shows Explore.
pub fn install_on<C: ExploreWindow>(window: &C) {
    let explorer = Rc::new(Explorer {
        window: window.as_weak(),
        state: RefCell::new(None),
        notify: ModelNotify::default(),
    });
    Explorer::wire(&explorer, window);
    let any: Rc<dyn Any> = explorer;
    EXPLORER.set(Some(any));
}

/// [`show`] on any window that shows Explore; wires it first if [`install_on`] was not called.
pub fn show_on<C: ExploreWindow>(window: &C, tree: Arc<Tree>) {
    let explorer = || {
        EXPLORER
            .with_borrow(Clone::clone)
            .and_then(|any| any.downcast::<Explorer<C>>().ok())
    };
    if explorer().is_none() {
        install_on(window);
    }
    if let Some(explorer) = explorer() {
        explorer.show(window, tree);
    }
}

/// One scan as Explore shows it.
struct Explore {
    rows: TreeRows,
    columns: TableColumns,
    /// What each column is, in the order of `COLUMNS`.
    specs: Vec<TableColumn>,
    /// The selected entries, sorted (§ 6.1: one selection, kept by entry).
    selected: Vec<u32>,
    /// The entry a Shift gesture extends from.
    anchor: Option<u32>,
}

impl Explore {
    fn new(tree: Arc<Tree>, specs: Vec<TableColumn>) -> Self {
        let columns = TableColumns::new(
            COLUMNS
                .iter()
                .zip(&specs)
                .enumerate()
                .map(|(at, (&id, spec))| {
                    if at == 0 {
                        Column::elastic(id, spec.width, spec.min_width, true)
                    } else {
                        Column::new(id, spec.width, true)
                    }
                })
                .collect(),
        );
        Self {
            rows: TreeRows::new(tree),
            columns,
            specs,
            selected: Vec::new(),
            anchor: None,
        }
    }

    /// The shown columns laid out in `room`, and their width together.
    fn laid_out(&self, room: f32) -> (Vec<TableColumn>, f32) {
        let columns = self
            .columns
            .displayed(room)
            .into_iter()
            .filter_map(|(id, width)| {
                let at = COLUMNS.iter().position(|&known| known == id)?;
                self.specs.get(at).map(|spec| TableColumn {
                    width,
                    ..spec.clone()
                })
            })
            .collect();
        (columns, self.columns.total_width(room))
    }

    /// The id of the shown column at visible position `column`.
    fn column_id(&self, column: i32, room: f32) -> Option<&'static str> {
        let at = usize::try_from(column).ok()?;
        self.columns.displayed(room).get(at).map(|&(id, _)| id)
    }

    /// The visible position of the column `id`, -1 while hidden.
    fn position_of(&self, id: &str) -> i32 {
        self.columns
            .visible()
            .position(|column| column.id == id)
            .map_or(-1, dome_ui::to_int)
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
                let folder = self.rows.parent(row);
                let level = (0..self.rows.len())
                    .filter(|&other| self.rows.parent(other) == folder)
                    .filter_map(|other| self.rows.entry(other))
                    .collect();
                self.set_selected(level);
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
    fn row(&self, row: usize) -> Option<TableRow> {
        let entry = self.rows.entry(row)?;
        let tree = self.rows.tree();
        let size = tree.size[entry as usize];
        let folder_size = self
            .rows
            .parent(row)
            .and_then(|parent| self.rows.entry(parent))
            .map_or(size, |parent| tree.size[parent as usize]);
        let cells = self.columns.shown_cells(|id| match id {
            NAME => cell(tree.name(entry).to_owned(), InkTone::Normal),
            SIZE => size_cell(size, InkTone::Normal),
            SHARE => percent_cell(size, folder_size),
            ALLOCATED => size_cell(tree.alloc_bytes(entry), InkTone::Normal),
            _ => TableCell::default(),
        });
        Some(TableRow {
            depth: i32::try_from(self.rows.depth(row)).unwrap_or(i32::MAX),
            parent: self.rows.parent(row).map_or(-1, dome_ui::to_int),
            expandable: self.rows.expandable(row),
            expanded: self.rows.expanded(row),
            kind: if tree.is_dir(entry) {
                TableEntryKind::Folder
            } else {
                TableEntryKind::File
            },
            ..flat_row(ModelRc::new(VecModel::from(cells)), self.is_selected(entry))
        })
    }
}

/// Explore's state in a window, the table's model, and the window it answers.
struct Explorer<C: ExploreWindow> {
    window: Weak<C>,
    state: RefCell<Option<Explore>>,
    notify: ModelNotify,
}

impl<C: ExploreWindow> Model for Explorer<C> {
    type Data = TableRow;

    fn row_count(&self) -> usize {
        self.state
            .borrow()
            .as_ref()
            .map_or(0, |explore| explore.rows.len())
    }

    fn row_data(&self, row: usize) -> Option<TableRow> {
        self.state.borrow().as_ref()?.row(row)
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
}

impl<C: ExploreWindow> Explorer<C> {
    /// Runs `change` on the scan shown (nothing before one), then gives the table its rows again and tells it what is
    /// selected.
    fn change(&self, change: impl FnOnce(&mut Explore, &ExploreApi<'_>)) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let api = window.api();
        let has_selection = {
            let mut state = self.state.borrow_mut();
            let Some(explore) = state.as_mut() else {
                return;
            };
            change(explore, &api);
            !explore.selected.is_empty()
        };
        api.set_has_selection(has_selection);
        self.notify.reset();
    }

    /// The columns laid out in the room the screen last reported.
    fn show_columns(&self, api: &ExploreApi<'_>, explore: &Explore) {
        let (columns, width) = explore.laid_out(api.get_room());
        api.set_columns(ModelRc::new(VecModel::from(columns)));
        api.set_columns_width(width);
    }

    fn show(self: &Rc<Self>, window: &C, tree: Arc<Tree>) {
        let api = window.api();
        let explore = Explore::new(tree, api.get_column_specs().iter().collect());
        self.show_columns(&api, &explore);
        api.set_sort_column(explore.position_of(SIZE));
        api.set_sort_direction(TableSortDirection::Descending);
        api.set_cursor_row(-1);
        api.set_has_selection(false);
        *self.state.borrow_mut() = Some(explore);
        api.set_rows(ModelRc::from(self.clone()));
        self.notify.reset();
        api.set_shown(api.get_shown().wrapping_add(1));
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
                let Some(key) = explore.column_id(column, api.get_room()).map(sort_key) else {
                    return;
                };
                let cursor = cursor_entry(explore, api);
                explore.rows.sort_by(Sort {
                    key,
                    descending: direction == TableSortDirection::Descending,
                });
                api.set_sort_column(column);
                api.set_sort_direction(direction);
                put_cursor(explore, api, cursor);
            });
        });
        let e = this.clone();
        api.on_room_reported(move |_| {
            if let (Some(window), Some(explore)) = (e.window.upgrade(), e.state.borrow().as_ref()) {
                e.show_columns(&window.api(), explore);
            }
        });
        let e = this.clone();
        api.on_column_resized(move |column, width| {
            let Some(window) = e.window.upgrade() else {
                return;
            };
            let api = window.api();
            let mut state = e.state.borrow_mut();
            if let Some(explore) = state.as_mut() {
                if let Some(id) = explore.column_id(column, api.get_room()) {
                    explore.columns.set_width(id, width);
                }
                e.show_columns(&api, explore);
            }
        });
    }
}

/// What a column sorts by: the share of the folder as the size (§ 4.3).
fn sort_key(id: &str) -> SortKey {
    match id {
        NAME => SortKey::Name,
        ALLOCATED => SortKey::Allocated,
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
