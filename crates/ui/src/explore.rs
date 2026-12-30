//! Explore on a scanned drive (`crates/ui/ui/screens/explore.slint`, `docs/screens.md` § 2.1, § 4.4, § 4.9, § 6.1): the
//! coordinator of its parts, per drive. The tree's rows as the Table's Slint `Model` (`explore_tree::TreeRows`, only
//! the rows in view built), the columns laid out in the table's room (`crate::table_columns`) and shown, hidden or moved
//! by its Columns… menu and its headers, the sort; the map under the table is `crate::explore_map`'s, and the one
//! selection both share is `crate::explore_selection`'s. Each scanned drive keeps its own Explore (§ 2.1: «switching
//! tab is instant: each scanned tab keeps its model, selection, expanded folders and zoom»), its side panel's list
//! included; the columns and the sort are the window's, one table look for every drive (§ 4.9). `install` wires the
//! screen's `ExploreApi` once and puts back the columns, the sort and the layout the settings keep, which `remember`
//! saves as the window closes; `show` gives it a drive's scan (the poll timer of `crate::scan` calls it when the current
//! tab's scan ends or the tab becomes current) with what `prepare` read of it on the scan's worker, `forget` drops a
//! drive's (its tree replaced, or its tab closed). Under the filters (§ 6.6, `crate::filters`) `set_filter` gives a
//! drive's Explore what passes: the rows and their figures, the side panel's file types, the map's dim. A folder read again
//! (F5, § 6.17, `set_reading`) shows its words and faint numbers in its row and its veiled box in the map.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use diskdome_core::SharedTree;
use diskdome_core::stats::Stats;
use dome_ui::table_columns::{Column, TableColumns};
use slint::{
    ComponentHandle, Image, Model, ModelNotify, ModelRc, ModelTracker, SharedString, Weak,
};

use crate::explore_map::{self, Show};
use crate::explore_selection::{self, Selection};
use crate::explore_tree::{RowFilter, Sort, SortKey, TreeRows, figures, in_tree, read};
use crate::file_types::{FileTypes, Highlight, Look, WindowLook};
use crate::generated::{
    ExploreApi, FileTypesFilter, InkTone, MainWindow, Size, TableCell, TableColumn, TableEntryKind,
    TableRow, TableRowState, TableSortDirection, TableTreeAction,
};
use crate::map_view::{MapView, TreeDrive};
use crate::settings::{self, SavedColumn, SavedColumns, SavedLayout, SavedSort, Settings};
use crate::table_cells::{cell, count_cell, date_cell, flat_row, percent_cell, size_cell};
use crate::table_columns::{ColumnId, ColumnSpec, ColumnsState};

/// The columns, in the order of `ExploreApi.column-specs`: Name, Size, % of the folder, Allocated, Files, Modified,
/// Created.
const COLUMNS: [ColumnId; 7] = [
    ColumnId::Name,
    ColumnId::Size,
    ColumnId::Share,
    ColumnId::Allocated,
    ColumnId::Files,
    ColumnId::Modified,
    ColumnId::Created,
];
/// The columns § 4.9 leaves hidden in the Tree until the user shows them.
const HIDDEN: [ColumnId; 1] = [ColumnId::Created];

/// A window that shows Explore: the main window, and its test window.
pub trait ExploreWindow: ComponentHandle + 'static {
    fn api(&self) -> ExploreApi<'_>;
    /// The window's data colours, which the map is drawn with (the side panel's swatches').
    fn look(&self) -> Box<dyn Look>;
    /// The side panel's list of the file types of `stats`, in the panel's mode now.
    fn file_types(&self, stats: &Stats) -> Rc<FileTypes>;
    /// Gives the window's side panel `types`; a click on one is heard by `on_highlight`, a double click or Enter by
    /// `on_filter`.
    fn show_file_types(
        &self,
        types: Rc<FileTypes>,
        on_highlight: Box<dyn Fn(Option<Highlight>)>,
        on_filter: Box<dyn Fn(Highlight)>,
    );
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
                on_filter: Box<dyn Fn(Highlight)>,
            ) {
                crate::file_types::attach(
                    self,
                    types,
                    on_highlight,
                    move |highlight: Highlight, _: FileTypesFilter| on_filter(highlight),
                );
            }
        }
    };
}

explore_window!(MainWindow);
#[cfg(feature = "kit")]
explore_window!(crate::generated::KitExploreHarness);

/// A double click or Enter on a file type asks for its filter (§ 6.6, § 2.1): the drive and what it stands for.
type TypeFilter = Rc<dyn Fn(&str, Highlight)>;

thread_local! {
    // shortcut: one Explore per thread, the main window's (each test runs its own thread); a second window showing
    // Explore would need its explorer kept with it.
    static EXPLORER: RefCell<Option<Rc<dyn Any>>> = const { RefCell::new(None) };
    static ON_TYPE_FILTER: RefCell<Option<TypeFilter>> = const { RefCell::new(None) };
}

/// Calls `listener` with the drive and the file type each time the side panel asks for a file type's filter, on this
/// thread (`crate::filters` makes it a chip).
pub fn on_type_filter(listener: impl Fn(&str, Highlight) + 'static) {
    ON_TYPE_FILTER.set(Some(Rc::new(listener)));
}

/// What the filters keep of a drive's scan (`crate::filters`, made on their worker).
pub struct Filtered {
    pub rows: Arc<RowFilter>,
    /// The totals per file type of what passes: the side panel's.
    pub stats: Stats,
    /// A name is searched: every folder on the way to a match opens (§ 6.6, Search).
    pub search: bool,
}

/// Gives `drive`'s Explore in the main window what the filters keep of its scan (none: every entry, § 6.6 «What
/// changes»): the table's rows and figures, the side panel's file types and the map's dim, shown at once when it is the
/// drive shown.
pub fn set_filter(window: &MainWindow, drive: &str, filtered: Option<Filtered>) {
    set_filter_on(window, drive, filtered);
    // The Overview counts what passes too (§ 6.6).
    crate::overview::show(window);
    crate::timeline::show(window);
    crate::statistics::show(window);
}

/// [`set_filter`] on any window that shows Explore.
pub fn set_filter_on<C: ExploreWindow>(window: &C, drive: &str, filtered: Option<Filtered>) {
    let Some(explorer) = explorer::<C>() else {
        return;
    };
    let dim = filtered.as_ref().map(|kept| kept.rows.totals.clone());
    let sort = explorer.sort.get();
    let mut shown_types = None;
    explorer.update(window, drive, |explore, api| {
        let cursor = api.map_or(explore.cursor, |api| cursor_entry(explore, api));
        let (row_filter, stats, search) = match filtered {
            Some(kept) => (Some(kept.rows), Some(kept.stats), kept.search),
            None => (None, None, false),
        };
        // A search opens every folder on its way (§ 6.6); the folders open before it come back once it ends. The rows
        // kept for that hold no totals: only the shown ones do.
        let base = explore.before_search.take();
        let rows = base.as_ref().unwrap_or(&explore.rows).filtered(row_filter);
        let before = std::mem::replace(&mut explore.rows, rows);
        if search {
            let mut kept = base.unwrap_or(before);
            kept.drop_filter();
            explore.before_search = Some(kept);
            explore.rows.expand_all(0);
        }
        if explore.rows.sort() != sort {
            explore.rows.sort_by(sort);
        }
        explore.cursor = cursor.filter(|&entry| explore.rows.row_of(entry).is_some());
        explore.types = window.file_types(stats.as_ref().unwrap_or(&explore.stats));
        if let Some(api) = api {
            // A new list starts on the file types: «File ages» again while the map is coloured by age (§ 4.5).
            explore_map::show_ages(api, explore);
            api.set_cursor_row(
                explore
                    .cursor
                    .and_then(|entry| explore.rows.row_of(entry))
                    .map_or(-1, dome_ui::to_int),
            );
            shown_types = Some(explore.types.clone());
        }
        Show::Nothing
    });
    if let Some(types) = shown_types {
        explorer.show_types(window, drive, types);
    }
    explore_map::set_dim_on::<C>(drive, dim);
}

/// `drive`'s scan as Explore keeps it, and the totals per file type of the whole scan, read by `read`; none before
/// Explore has shown it.
pub fn with_scan<T>(drive: &str, read: impl FnOnce(&SharedTree, &Stats) -> T) -> Option<T> {
    let explorer = explorer::<MainWindow>()?;
    let scans = explorer.scans.borrow();
    let at = scans.position(drive)?;
    let explore = &scans.list[at];
    Some(read(explore.rows.shared(), &explore.stats))
}

/// `drive`'s map colours as Explore keeps them, a clone that shares them: the Overview draws its small map from it
/// (§ 4.5). None before Explore has shown the drive.
pub fn map_drive(drive: &str) -> Option<TreeDrive> {
    let explorer = explorer::<MainWindow>()?;
    let scans = explorer.scans.borrow();
    let at = scans.position(drive)?;
    Some(scans.list[at].map.drive.clone())
}

/// `highlight` in the shown scan's side panel and map, as a click on its row there does (§ 4.4); the Overview's file
/// types ask for it (§ 4.5).
pub fn highlight(highlight: Highlight) {
    let Some(explorer) = explorer::<MainWindow>() else {
        return;
    };
    let types = explorer
        .scans
        .borrow()
        .shown()
        .map(|explore| explore.types.clone());
    if let Some(types) = types {
        types.highlight_rows(Some(highlight));
    }
    explorer.map_change(|map| {
        map.highlight = Some(highlight);
        Show::Highlight
    });
}

/// What `drive`'s map highlights; none before Explore has shown it.
pub fn highlighted(drive: &str) -> Option<Highlight> {
    let explorer = explorer::<MainWindow>()?;
    let scans = explorer.scans.borrow();
    let at = scans.position(drive)?;
    scans.list[at].map.highlight
}

/// Wires the main window's Explore once, before any scan, as the user left it (§ 4.9, § 2.1): the Tree's columns and
/// sort, the view and the splitters, from the settings (`crate::settings`, installed first).
pub fn install(window: &MainWindow) {
    install_on(window);
    let Some(explorer) = explorer::<MainWindow>() else {
        return;
    };
    explorer.put_back(&window.api(), &settings::current(window));
}

/// Keeps Explore as the user leaves it, as the window closes (§ 4.9, § 2.1): the Tree's columns and sort, the view and
/// the splitters, in the settings.
pub fn remember(window: &MainWindow) {
    let Some(explorer) = explorer::<MainWindow>() else {
        return;
    };
    let api = window.api();
    let columns = explorer
        .columns
        .all()
        .into_iter()
        .map(|column| SavedColumn {
            id: column.id.to_owned(),
            width: column.width,
            shown: column.shown,
        })
        .collect();
    let sort = SavedSort {
        id: explorer.sorted.get().as_str().to_owned(),
        descending: explorer.sort.get().descending,
    };
    // A splitter the user never moved keeps no value, so a new default reaches them.
    let panel_width = api.get_panel_width();
    let layout = SavedLayout {
        view: api.get_view(),
        table_share: Some(api.get_table_share()),
        panel_width: (panel_width != window.global::<Size>().get_side_panel())
            .then_some(panel_width),
        panel_hidden: api.get_panel_hidden(),
    };
    settings::update(window, |settings| {
        settings.tree_columns = SavedColumns(columns);
        settings.tree_sort = Some(sort);
        settings.explore_layout = layout;
    });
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
pub fn prepare(tree: SharedTree) -> Prepared {
    let stats = diskdome_core::stats(&read(&tree));
    Prepared {
        rows: TreeRows::new(tree.clone()),
        drive: TreeDrive::new(tree, &stats),
        stats,
    }
}

/// Shows `drive`'s scan `tree` in the main window's Explore: as the user left it when Explore has shown this tree for
/// the drive before, else a new scan, its root open, nothing selected, built from `prepared` when it was prepared for
/// this tree (computed here otherwise).
pub fn show(window: &MainWindow, drive: &str, tree: SharedTree, prepared: Option<Prepared>) {
    show_on(window, drive, tree, prepared);
    // The filters follow a new scan of the drive (§ 6.6).
    crate::filters::scan_shown(window, drive);
    crate::overview::show(window);
    crate::timeline::show(window);
    crate::statistics::show(window);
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

/// The entries selected in `drive`'s Explore in the main window, sorted (none before it was shown): what the file
/// actions act on (§ 6.1).
pub fn selection(drive: &str) -> Vec<u32> {
    selection_on::<MainWindow>(drive)
}

/// [`selection`] on any window that shows Explore.
pub fn selection_on<C: ExploreWindow>(drive: &str) -> Vec<u32> {
    explorer::<C>()
        .and_then(|explorer| {
            let scans = explorer.scans.borrow();
            let at = scans.position(drive)?;
            Some(scans.list[at].selection.entries().to_vec())
        })
        .unwrap_or_default()
}

/// The row of `entry` in `drive`'s Tree in the main window; none when it has no row (its folder closed).
pub fn row_of(drive: &str, entry: u32) -> Option<usize> {
    let explorer = explorer::<MainWindow>()?;
    let scans = explorer.scans.borrow();
    let at = scans.position(drive)?;
    scans.list[at].rows.row_of(entry)
}

/// Selects `entries` in `drive`'s Explore in the main window, in the table and the map alike (§ 6.1), the table's cursor
/// on the first one that has a row; entries no longer in the tree are left out. Shown at once when it is the drive
/// shown.
pub fn select(window: &MainWindow, drive: &str, entries: &[u32]) {
    select_on(window, drive, entries);
}

/// [`select`] on any window that shows Explore.
pub fn select_on<C: ExploreWindow>(window: &C, drive: &str, entries: &[u32]) {
    let Some(explorer) = explorer::<C>() else {
        return;
    };
    explorer.update(window, drive, |explore, api| {
        let kept: Vec<u32> = {
            let tree = explore.rows.tree();
            entries
                .iter()
                .copied()
                .filter(|&entry| in_tree(&tree, entry))
                .collect()
        };
        let first = kept.first().copied();
        explore.selection = Selection::default();
        explore.selection.set(kept);
        if let Some(first) = first.filter(|&entry| explore.rows.row_of(entry).is_some()) {
            match api {
                Some(api) => put_cursor(explore, api, Some(first)),
                None => explore.cursor = Some(first),
            }
        }
        Show::Selection
    });
}

/// Marks `entries` of `drive`'s Explore in the main window as worked on by a file action (`on`), or as done with
/// (§ 4.9, § 6.4 point 6): their rows and those inside them are `pending`, and they leave the selection and cannot join
/// it until the file system is done.
pub fn set_pending(window: &MainWindow, drive: &str, entries: &[u32], on: bool) {
    let Some(explorer) = explorer::<MainWindow>() else {
        return;
    };
    let mut given = entries.to_vec();
    given.sort_unstable();
    explorer.update(window, drive, |explore, _| {
        if on {
            explore.pending.extend_from_slice(&given);
            explore.pending.sort_unstable();
            explore.pending.dedup();
        } else {
            explore
                .pending
                .retain(|entry| given.binary_search(entry).is_err());
        }
        explore_selection::drop_pending(explore);
        Show::Selection
    });
}

/// The entries of `entries` no file action works on in `drive`'s Explore in the main window, neither them nor a folder
/// above them, in their order.
pub fn without_pending(drive: &str, entries: &[u32]) -> Vec<u32> {
    let Some(explorer) = explorer::<MainWindow>() else {
        return entries.to_vec();
    };
    let scans = explorer.scans.borrow();
    let Some(at) = scans.position(drive) else {
        return entries.to_vec();
    };
    let explore = &scans.list[at];
    let tree = explore.rows.tree();
    entries
        .iter()
        .copied()
        .filter(|&entry| !explore_selection::covered(&tree, entry, &explore.pending))
        .collect()
}

/// The entries of `entries` that hold, below them, something a file action works on in `drive`'s Explore in the main
/// window (§ 4.9: such a folder waits for it to end), sorted.
pub fn pending_below(drive: &str, entries: &[u32]) -> Vec<u32> {
    let Some(explorer) = explorer::<MainWindow>() else {
        return Vec::new();
    };
    let scans = explorer.scans.borrow();
    let Some(at) = scans.position(drive) else {
        return Vec::new();
    };
    let explore = &scans.list[at];
    let tree = explore.rows.tree();
    // Every folder above a pending entry: the pending few walk up once, the many entries only look them up.
    let mut above: Vec<u32> = Vec::new();
    for &pending in &explore.pending {
        let mut node = pending;
        while node != tree.root && in_tree(&tree, node) {
            node = tree.parent[node as usize];
            above.push(node);
        }
    }
    above.sort_unstable();
    above.dedup();
    let mut held: Vec<u32> = entries
        .iter()
        .copied()
        .filter(|entry| above.binary_search(entry).is_ok())
        .collect();
    held.sort_unstable();
    held
}

/// Shows `drive`'s folder `entry` being read again in the main window (F5, § 6.17), `share` of it read (0 to 1, written
/// `share_text`): its row's words, its numbers faint, its box veiled in the map with the growing line; `None`
/// once the reading ends.
pub fn set_reading(window: &MainWindow, drive: &str, reading: Option<(u32, f32, &str)>) {
    let Some(explorer) = explorer::<MainWindow>() else {
        return;
    };
    let row = reading.map_or_else(ReadingRow::default, |(_, share, text)| ReadingRow {
        share,
        // No percentage yet (a folder that held nothing): no words.
        after: if text.is_empty() {
            SharedString::default()
        } else {
            window.global::<ExploreApi>().invoke_rescanning(text.into())
        },
    });
    let entry = reading.map(|(entry, ..)| entry);
    if explorer.read_further(window, drive, entry, &row) {
        return;
    }
    explorer.update(window, drive, |explore, api| {
        explore.map.reading = entry;
        if let Some(api) = api {
            api.set_map_reading_progress(row.share);
            explore_map::show_reading(api, &explore.map);
        }
        explore.reading = row;
        Show::Nothing
    });
}

/// Shows `drive`'s Explore in the main window again after an edit of its tree (`docs/architecture.md` › Keeping the
/// model current): the rows read again with the same folders open and the same sort, the selection and the cursor
/// without the entries taken out, the map drawn again, zoomed out to the nearest folder still in the tree; the filters
/// count the edited tree again (`crate::filters`).
pub fn refresh(window: &MainWindow, drive: &str) {
    refresh_on(window, drive);
    crate::filters::scan_shown(window, drive);
}

/// [`refresh`] on any window that shows Explore.
pub fn refresh_on<C: ExploreWindow>(window: &C, drive: &str) {
    let Some(explorer) = explorer::<C>() else {
        return;
    };
    explorer.update(window, drive, |explore, api| {
        let cursor = api.map_or(explore.cursor, |api| cursor_entry(explore, api));
        explore.rows = explore.rows.refreshed();
        // The rows kept from before a search open again on the edited tree, with the folder counts just read.
        explore.before_search = explore
            .before_search
            .as_ref()
            .map(|kept| kept.refreshed_beside(&explore.rows));
        {
            let tree = explore.rows.tree();
            explore.selection.retain(|entry| in_tree(&tree, entry));
            explore.cursor = cursor.filter(|&entry| in_tree(&tree, entry));
        }
        explore.map.refresh();
        if let Some(api) = api {
            api.set_cursor_row(
                explore
                    .cursor
                    .and_then(|entry| explore.rows.row_of(entry))
                    .map_or(-1, dome_ui::to_int),
            );
            explore_map::show_hover(api, &explore.map);
            explore_map::show_trail(api, &explore.map);
        }
        Show::Map
    });
}

/// Zooms `drive`'s map in the main window to the folder of `entry` (Explore's «Show in map», § 4.4), drawn at once
/// when it is the drive shown.
pub fn zoom_to(window: &MainWindow, drive: &str, entry: u32) {
    zoom_to_on(window, drive, entry);
}

/// [`zoom_to`] on any window that shows Explore.
pub fn zoom_to_on<C: ExploreWindow>(window: &C, drive: &str, entry: u32) {
    let Some(explorer) = explorer::<C>() else {
        return;
    };
    explorer.update(window, drive, |explore, _| {
        let fits = in_tree(&explore.rows.tree(), entry);
        if fits && explore.map.zoom_to(entry) {
            Show::Map
        } else {
            Show::Nothing
        }
    });
}

/// The identity a place keeps of its tree.
fn tree_id(tree: &SharedTree) -> usize {
    Arc::as_ptr(tree).addr()
}

/// [`install`] on any window that shows Explore.
pub fn install_on<C: ExploreWindow>(window: &C) {
    let api = window.api();
    let explorer = Rc::new(Explorer {
        window: window.as_weak(),
        columns: columns_of(api.get_column_specs()),
        sort: Cell::new(Sort::DEFAULT),
        sorted: Cell::new(ColumnId::Size),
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
    tree: SharedTree,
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
pub(crate) fn explorer<C: ExploreWindow>() -> Option<Rc<Explorer<C>>> {
    EXPLORER
        .with_borrow(Clone::clone)
        .and_then(|any| any.downcast::<Explorer<C>>().ok())
}

/// One drive's scan as Explore shows it.
pub(crate) struct Explore {
    /// The drive it belongs to («C:»).
    drive: SharedString,
    pub(crate) rows: TreeRows,
    /// § 6.1: one selection, kept by entry.
    pub(crate) selection: Selection,
    /// The table's cursor while another drive is shown, by entry.
    cursor: Option<u32>,
    /// The map under the table; its `selected` follows `selection` (§ 6.1: one selection).
    pub(crate) map: MapView,
    /// The side panel's list of the same scan (of what passes the filters), with its mode, open categories and highlight.
    pub(crate) types: Rc<FileTypes>,
    /// The totals per file type of the whole scan, which the side panel lists again when the filters go.
    stats: Stats,
    /// The rows as they were before a name search opened every folder on its way (§ 6.6), put back when it ends.
    before_search: Option<TreeRows>,
    /// The entries a file action works on (§ 4.9 «pending», § 6.4 point 6), sorted: their rows and those inside them
    /// are `pending`, and none of them can be selected until the file system is done.
    pub(crate) pending: Vec<u32>,
    /// The folder being read again (F5, § 6.17), its entry in `map.reading`: how its row shows it.
    reading: ReadingRow,
}

/// A folder being read again as its row shows it (§ 6.17): the ring's progress, 0 to 1, and «rescanning 35%» after
/// its name.
#[derive(Clone, Default)]
struct ReadingRow {
    share: f32,
    after: SharedString,
}

impl Explore {
    fn new(drive: &str, prepared: Prepared, types: Rc<FileTypes>) -> Self {
        Self {
            drive: SharedString::from(drive),
            map: MapView::new(prepared.drive),
            rows: prepared.rows,
            selection: Selection::default(),
            cursor: None,
            types,
            stats: prepared.stats,
            before_search: None,
            pending: Vec::new(),
            reading: ReadingRow::default(),
        }
    }

    /// Whether this is a scan of `tree` itself.
    fn shows(&self, tree: &SharedTree) -> bool {
        Arc::ptr_eq(self.rows.shared(), tree)
    }

    /// Row `row` as the table draws it: its cells in the shown columns' order, its place in the tree, its selection.
    fn row(&self, row: usize, columns: &ColumnsState) -> Option<TableRow> {
        let place = self.rows.locate(row)?;
        let (expandable, expanded) = (self.rows.expandable(row), self.rows.expanded(row));
        let entry = place.entry;
        // After the rows' own calls: each takes the read lock, and none is taken twice at once.
        let matched = self.rows.matched(entry);
        let tree = self.rows.tree();
        let at = entry as usize;
        let pending = explore_selection::covered(&tree, entry, &self.pending);
        // § 6.17: «rescanning 35%» after its name, its numbers kept but faint until the new ones; unlike a pending row it
        // stays selectable and usable (§ 6.17: only its file actions wait, `commands::blocker`).
        let reading = self.map.reading == Some(entry);
        // Under the filters a folder shows what passes inside it, and its share is of its folder's (§ 6.6).
        let totals = self.rows.totals();
        let own = figures(&tree, totals, entry);
        let folder_size = place
            .folder
            .map_or(own.size, |folder| figures(&tree, totals, folder).size);
        let cells = columns.cells(|id| {
            let made = match id {
                ColumnId::Name => cell(tree.name(entry).to_owned(), InkTone::Normal),
                ColumnId::Size => size_cell(own.size, InkTone::Normal),
                ColumnId::Share => percent_cell(own.size, folder_size),
                ColumnId::Allocated => size_cell(own.alloc, InkTone::Normal),
                ColumnId::Files => count_cell(own.files),
                ColumnId::Modified => date_cell(tree.mtime[at]),
                ColumnId::Created => date_cell(tree.ctime[at]),
                // Not among the Tree's `COLUMNS`.
                ColumnId::Folder | ColumnId::Type | ColumnId::Attributes => TableCell::default(),
            };
            if reading && id != ColumnId::Name {
                TableCell {
                    tone: InkTone::Faint,
                    ..made
                }
            } else {
                made
            }
        });
        Some(TableRow {
            depth: i32::try_from(place.depth).unwrap_or(i32::MAX),
            parent: place.parent.map_or(-1, dome_ui::to_int),
            expandable,
            expanded,
            kind: if tree.is_dir(entry) {
                TableEntryKind::Folder
            } else {
                TableEntryKind::File
            },
            // § 4.9: a row a file action works on is pending; § 6.6 Search: a folder kept only on the way to a match, its
            // name `ink-faint`.
            state: if pending {
                TableRowState::Pending
            } else if matched {
                TableRowState::Normal
            } else {
                TableRowState::Ancestor
            },
            progress: if reading { self.reading.share } else { 0.0 },
            after: if reading {
                self.reading.after.clone()
            } else {
                SharedString::default()
            },
            ..flat_row(cells, self.selection.contains(entry))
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
                if id == ColumnId::Name {
                    Column::elastic(id.as_str(), spec.width, spec.min_width, true)
                } else {
                    Column::new(id.as_str(), spec.width, !HIDDEN.contains(&id))
                        .with_min(spec.min_width)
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
pub(crate) struct Scans {
    list: Vec<Explore>,
    shown: Option<usize>,
}

impl Scans {
    fn shown(&self) -> Option<&Explore> {
        self.list.get(self.shown?)
    }

    pub(crate) fn shown_mut(&mut self) -> Option<&mut Explore> {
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
pub(crate) struct Explorer<C: ExploreWindow> {
    pub(crate) window: Weak<C>,
    /// The table's columns, the window's: one table look for every drive (§ 4.9).
    columns: ColumnsState,
    /// The table's sort, the window's too: a drive shown again is sorted by it.
    sort: Cell<Sort>,
    /// The column the rows are sorted by, which keeps its header's arrow wherever the user moves it.
    sorted: Cell<ColumnId>,
    pub(crate) scans: RefCell<Scans>,
    pub(crate) notify: ModelNotify,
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
            explore.map.selected = explore.selection.entries().to_vec();
            explore_selection::show(&api, explore);
        }
        self.notify.reset();
    }

    /// The Tree's columns and sort, the view and the splitters as `settings` keep them; a value they do not hold keeps
    /// the screen's default.
    fn put_back(&self, api: &ExploreApi<'_>, settings: &Settings) {
        let saved: Vec<(&str, f32, bool)> = settings
            .tree_columns
            .0
            .iter()
            .map(|column| (column.id.as_str(), column.width, column.shown))
            .collect();
        self.columns.arrange(&saved);
        if let Some(sort) = &settings.tree_sort
            && let Some(id) = ColumnId::parse(&sort.id).filter(|id| COLUMNS.contains(id))
        {
            self.sort.set(Sort {
                key: sort_key(id),
                descending: sort.descending,
            });
            self.sorted.set(id);
            api.set_sort_direction(if sort.descending {
                TableSortDirection::Descending
            } else {
                TableSortDirection::Ascending
            });
        }
        self.show_columns(api);
        let layout = settings.explore_layout;
        api.set_view(layout.view);
        if let Some(share) = layout.table_share {
            api.set_table_share(share);
        }
        if let Some(width) = layout.panel_width {
            api.set_panel_width(width);
        }
        api.set_panel_hidden(layout.panel_hidden);
    }

    /// Runs `change` on `drive`'s Explore, shown or not (`api` only when it is the one shown); when shown, the screen
    /// shows what it changed: the map as `change` says, the selection, the rows.
    pub(crate) fn update(
        &self,
        window: &C,
        drive: &str,
        change: impl FnOnce(&mut Explore, Option<&ExploreApi<'_>>) -> Show,
    ) {
        let api = window.api();
        {
            let mut scans = self.scans.borrow_mut();
            let Some(at) = scans.position(drive) else {
                return;
            };
            let shown = scans.shown == Some(at);
            let explore = &mut scans.list[at];
            let show = change(explore, shown.then_some(&api));
            explore.map.selected = explore.selection.entries().to_vec();
            if !shown {
                return;
            }
            // A map not measured yet is drawn when the screen hands its size over.
            if explore.map.size != (0, 0) {
                explore_map::repaint(&api, window, &mut explore.map, &show);
            }
            explore_selection::show(&api, explore);
        }
        self.notify.reset();
    }

    /// The folder `entry` of `drive` read further on (F5, § 6.17): when it was already the one read, only its row and
    /// the line's progress change, not the whole model nor the box placed when the reading started; whether it was.
    fn read_further(&self, window: &C, drive: &str, entry: Option<u32>, row: &ReadingRow) -> bool {
        let changed = {
            let mut scans = self.scans.borrow_mut();
            let Some(at) = scans.position(drive) else {
                return false;
            };
            let shown = scans.shown == Some(at);
            let explore = &mut scans.list[at];
            let Some(entry) = entry.filter(|&entry| explore.map.reading == Some(entry)) else {
                return false;
            };
            explore.reading = row.clone();
            if !shown {
                return true;
            }
            window.api().set_map_reading_progress(row.share);
            explore.rows.row_of(entry)
        };
        if let Some(changed) = changed {
            self.notify.row_changed(changed);
        }
        true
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
    fn show(
        self: &Rc<Self>,
        window: &C,
        drive: &str,
        tree: SharedTree,
        prepared: Option<Prepared>,
    ) {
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
                    .filter(|parts| Arc::ptr_eq(parts.drive.shared(), &tree))
                    .unwrap_or_else(|| prepare(tree.clone()));
                let types = window.file_types(&prepared.stats);
                let explore = Explore::new(drive, prepared, types);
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
            explore_selection::show(&api, explore);
            explore_map::show_hover(&api, &explore.map);
            explore_map::show_trail(&api, &explore.map);
            // A new scan's list, or one made under a filter while another drive was shown, follows the map's colours.
            explore_map::show_ages(&api, explore);
            explore.types.clone()
        };
        self.show_columns(&api);
        api.set_map_buffer(Image::default());
        api.set_map_labels(ModelRc::default());
        api.set_rows(ModelRc::from(self.clone()));
        self.notify.reset();
        self.show_types(window, drive, types);
        api.set_shown(api.get_shown().wrapping_add(1));
    }

    /// Gives the side panel `types`, of `drive`'s scan: a click there dims the map but for that extension or category
    /// (§ 4.4), a double click or Enter asks for its filter (§ 6.6).
    fn show_types(self: &Rc<Self>, window: &C, drive: &str, types: Rc<FileTypes>) {
        let e = self.clone();
        let drive = drive.to_owned();
        window.show_file_types(
            types,
            Box::new(move |highlight| {
                e.map_change(|map| {
                    map.highlight = highlight;
                    Show::Highlight
                });
            }),
            Box::new(move |highlight| {
                if let Some(listener) = ON_TYPE_FILTER.with_borrow(Clone::clone) {
                    listener(&drive, highlight);
                }
            }),
        );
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
            selected: explore.selection.entries().to_vec(),
            cursor,
            zoom: explore.map.root(),
            tree: tree_id(explore.rows.shared()),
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
            let entries = explore.rows.tree().len();
            let fits = |entry: &u32| (*entry as usize) < entries;
            if tree_id(explore.rows.shared()) != place.tree
                || !fits(&place.zoom)
                || !place.selected.iter().all(fits)
                || !place.cursor.iter().all(fits)
            {
                return;
            }
            let zoomed = explore.map.zoom_back_to(place.zoom);
            explore.selection.set(place.selected.clone());
            explore.map.selected = explore.selection.entries().to_vec();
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
                explore_map::draw(&api, window, &mut explore.map);
            }
            explore_selection::show(&api, explore);
        }
        self.notify.reset();
    }

    fn wire(this: &Rc<Self>, window: &C) {
        let api = window.api();
        let e = this.clone();
        api.on_select(move |row, gesture| {
            e.change(|explore, _| explore.selection.apply(gesture, row, &explore.rows));
        });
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
        explore_map::wire(this, &api);
        crate::file_list::wire(this, &api);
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
}

/// What a column sorts by: the share of the folder as the size (§ 4.3).
fn sort_key(id: ColumnId) -> SortKey {
    match id {
        ColumnId::Name => SortKey::Name,
        ColumnId::Size | ColumnId::Share => SortKey::Size,
        ColumnId::Allocated => SortKey::Allocated,
        ColumnId::Files => SortKey::Files,
        ColumnId::Modified => SortKey::Modified,
        ColumnId::Created => SortKey::Created,
        // Not among the Tree's `COLUMNS`: never shown, so never clicked.
        ColumnId::Folder | ColumnId::Type | ColumnId::Attributes => SortKey::Size,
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
