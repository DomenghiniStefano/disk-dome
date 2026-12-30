//! Explore's File list (`crates/ui/ui/screens/explore-table.slint`, `docs/screens.md` § 4.9, § 4.3, § 6.1, § 6.11):
//! every file of the shown scan, largest first, narrowed by the filters, as one `Vec<u32>` of entries (4 bytes a file),
//! built and sorted on a worker and shown as the Table's Slint `Model`, only the rows in view built. Its columns (Name,
//! Size, Allocated, Modified, Folder, Type, Created) are laid out, shown, hidden and moved as the Tree's
//! (`crate::table_columns`), and kept in the settings (`install`, `remember`); its sort is its own (§ 4.3: Folder sorts
//! by the whole path). The selection is Explore's one (`crate::explore_selection`): what the list selects the tree and
//! the map show, and the reverse. The list follows what it shows: another drive's scan, an edit of the model or a new
//! filter lists the files again, the rows already listed staying until the new ones come.
//!
//! Not built here: the list's sort kept between sessions (the settings have no key for it yet), Enter on a file, and
//! the Attributes and Owner columns (the Tree has neither yet).

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::num::NonZero;
use std::path::MAIN_SEPARATOR;
use std::rc::{Rc, Weak};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{self, Arc, RwLock};
use std::thread::JoinHandle;
use std::time::Duration;

use diskdome_core::{Extension, FilteredTotals, SharedTree, Tree, flag};
use dome_ui::table_columns::{Column, TableColumns};
use slint::{ComponentHandle, Model, ModelRc, ModelTracker, Timer, TimerMode};

use crate::explore::{Explore, ExploreWindow, Explorer};
use crate::explore_selection::{self, Entries};
use crate::explore_tree::{self, Sort, SortKey, natural, read};
use crate::generated::{
    ExploreApi, InkTone, MainWindow, TableCell, TableColumn, TableGesture, TableRow,
    TableSortDirection,
};
use crate::map_view::DriveRead;
use crate::settings::{self, SavedColumn, SavedColumns};
use crate::table_cells::{cell, date_cell, flat_row, missing_cell, size_cell};
use crate::table_columns::{ColumnId, ColumnSpec, ColumnsState};

/// The columns, in the order of `ExploreApi.list-column-specs`: Name, Size, Allocated, Modified, Folder, Type, Created.
const COLUMNS: [ColumnId; 7] = [
    ColumnId::Name,
    ColumnId::Size,
    ColumnId::Allocated,
    ColumnId::Modified,
    ColumnId::Folder,
    ColumnId::Type,
    ColumnId::Created,
];
/// The columns § 4.9 leaves hidden in the File list until the user shows them.
const HIDDEN: [ColumnId; 2] = [ColumnId::Type, ColumnId::Created];
/// The columns that take the room the others leave: Folder, or Name while Folder is hidden (§ 4.9).
const ELASTIC: [ColumnId; 2] = [ColumnId::Name, ColumnId::Folder];

/// How often the interface looks whether the worker has listed the files: a frame.
pub const POLL: Duration = Duration::from_millis(16);
/// Below this many files a sort runs on one thread.
const PARALLEL_FROM: usize = 1 << 16;

/// What the File list is sorted by (§ 4.3): the Tree's keys, the containing folder's whole path, and the extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListKey {
    Name,
    Size,
    Allocated,
    Modified,
    Created,
    Folder,
    Type,
}

/// A sort of the File list: its key and its way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListSort {
    pub key: ListKey,
    pub descending: bool,
}

impl ListSort {
    /// § 4.9: largest first.
    pub const DEFAULT: Self = Self {
        key: ListKey::Size,
        descending: true,
    };
}

/// Every file of a tree, in a sort. Pure Rust over the tree, so a worker builds and sorts it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileList {
    files: Vec<u32>,
    sort: ListSort,
}

impl FileList {
    /// Every file still in `tree` that `filtered` lets through (every one without a filter), largest first.
    pub fn build(tree: &Tree, filtered: Option<&FilteredTotals>) -> Self {
        let files = (0..u32::try_from(tree.len()).unwrap_or(u32::MAX))
            .filter(|&entry| listed(tree, filtered, entry))
            .collect();
        let mut list = Self {
            files,
            sort: ListSort::DEFAULT,
        };
        list.order(tree);
        list
    }

    /// The same files in `sort`; nothing to do when they are in it already.
    pub fn sort(&mut self, tree: &Tree, sort: ListSort) {
        if sort != self.sort {
            self.sort = sort;
            self.order(tree);
        }
    }

    /// The sort the files are in.
    pub fn sorted_by(&self) -> ListSort {
        self.sort
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// The file at `row`.
    pub fn entry(&self, row: usize) -> Option<u32> {
        self.files.get(row).copied()
    }

    /// The row of `entry`, by a walk over the list: a cursor or an anchor found again, a few milliseconds on 14 million
    /// files.
    pub fn row_of(&self, entry: u32) -> Option<usize> {
        self.files.iter().position(|&file| file == entry)
    }

    fn order(&mut self, tree: &Tree) {
        let sort = self.sort;
        let folders = if sort.key == ListKey::Folder {
            folder_ranks(tree)
        } else {
            Vec::new()
        };
        sort_files(&mut self.files, |a, b| compare(tree, sort, &folders, a, b));
    }
}

impl Entries for FileList {
    fn count(&self) -> usize {
        self.len()
    }

    fn entry(&self, row: usize) -> Option<u32> {
        FileList::entry(self, row)
    }

    fn row_of(&self, entry: u32) -> Option<usize> {
        FileList::row_of(self, entry)
    }

    /// Ctrl+A in a flat list: every file.
    fn level_entries(&self, _row: usize) -> Vec<u32> {
        self.files.clone()
    }
}

/// Whether `entry` is one of the list's files: still in the tree, not a folder, and let through by the filters.
fn listed(tree: &Tree, filtered: Option<&FilteredTotals>, entry: u32) -> bool {
    let flags = tree.flags[entry as usize];
    flags & flag::LINKED != 0
        && flags & flag::DIR == 0
        && filtered.is_none_or(|filtered| filtered.matched(entry))
}

/// § 4.3 for two files: the Tree's keys as the Tree compares them (`explore_tree::compare`: missing values last, ties
/// by name); Folder by the folder's place in the tree walked by name (`folders`), which is the order of the whole paths;
/// Type by the extension, a file without one last; then, for a total order, by entry.
fn compare(tree: &Tree, sort: ListSort, folders: &[u32], a: u32, b: u32) -> Ordering {
    let as_tree = |key| {
        explore_tree::compare(
            tree,
            Sort {
                key,
                descending: sort.descending,
            },
            a,
            b,
        )
    };
    let ordered = |order: Ordering| {
        if sort.descending {
            order.reverse()
        } else {
            order
        }
    };
    let by_name = || natural(tree.name(a), tree.name(b));
    match sort.key {
        ListKey::Name => as_tree(SortKey::Name),
        ListKey::Size => as_tree(SortKey::Size),
        ListKey::Allocated => as_tree(SortKey::Allocated),
        ListKey::Modified => as_tree(SortKey::Modified),
        ListKey::Created => as_tree(SortKey::Created),
        ListKey::Folder => {
            let folder = |entry: u32| folders[tree.parent[entry as usize] as usize];
            ordered(folder(a).cmp(&folder(b))).then_with(by_name)
        }
        ListKey::Type => {
            let (x, y) = (Extension::of(tree.name(a)), Extension::of(tree.name(b)));
            match (x.is_empty(), y.is_empty()) {
                (false, false) => ordered(x.as_str().cmp(y.as_str())),
                (false, true) => Ordering::Less,
                (true, false) => Ordering::Greater,
                (true, true) => Ordering::Equal,
            }
            .then_with(by_name)
        }
    }
    .then(a.cmp(&b))
}

/// Every folder's place in a walk of the tree from the root, each folder's subfolders in natural order: a folder comes
/// right before what it holds, so comparing places compares whole paths name by name. Indexed by entry; 0 for a file.
fn folder_ranks(tree: &Tree) -> Vec<u32> {
    let mut ranks = vec![0u32; tree.len()];
    if tree.is_empty() {
        return ranks;
    }
    let mut next = 0u32;
    let mut stack = vec![tree.root];
    while let Some(folder) = stack.pop() {
        ranks[folder as usize] = next;
        next += 1;
        let start = stack.len();
        stack.extend(
            tree.children(folder)
                .iter()
                .copied()
                .filter(|&child| tree.is_dir(child)),
        );
        // Taken from the end: the first by name goes last.
        stack[start..].sort_unstable_by(|&x, &y| natural(tree.name(y), tree.name(x)));
    }
    ranks
}

/// Sorts `files` by `compare`, split between the cores: each sorts its part, then a stable sort merges the sorted runs,
/// which it finds as they are.
fn sort_files(files: &mut [u32], compare: impl Fn(u32, u32) -> Ordering + Sync) {
    let cores = std::thread::available_parallelism().map_or(1, NonZero::get);
    let chunk = files.len().div_ceil(cores).max(PARALLEL_FROM);
    if files.len() > chunk {
        std::thread::scope(|scope| {
            for part in files.chunks_mut(chunk) {
                let compare = &compare;
                scope.spawn(move || part.sort_unstable_by(|&a, &b| compare(a, b)));
            }
        });
    }
    files.sort_by(|&a, &b| compare(a, b));
}

/// The Folder column's text (§ 4.9): the whole path of the folder holding `entry`, from the drive's root.
fn folder_text(drive: &DriveRead<'_>, entry: u32) -> String {
    let mut text = String::new();
    for folder in drive.trail(drive.tree().folder_of(entry)) {
        if !text.is_empty() && !text.ends_with(MAIN_SEPARATOR) {
            text.push(MAIN_SEPARATOR);
        }
        text.push_str(drive.name(folder));
    }
    text
}

/// The Type column's cell: the extension, lower case (§ 4.9), a dash for none (§ 4.1).
fn type_cell(name: &str) -> TableCell {
    let extension = Extension::of(name);
    if extension.is_empty() {
        missing_cell()
    } else {
        cell(extension.as_str().to_owned(), InkTone::Normal)
    }
}

/// What a list was built from: the tree (by a `Weak`, which keeps its address from another tree), its generation then
/// (each edit raises it), and the filter it was narrowed by.
#[derive(Clone)]
struct Origin {
    tree: sync::Weak<RwLock<Tree>>,
    generation: u64,
    filter: Option<sync::Weak<FilteredTotals>>,
}

impl Origin {
    fn same_tree(&self, other: &Self) -> bool {
        self.tree.ptr_eq(&other.tree)
    }

    /// Whether a list built from `self` is the one `other` asks for.
    fn same(&self, other: &Self) -> bool {
        let same_filter = match (&self.filter, &other.filter) {
            (Some(mine), Some(theirs)) => mine.ptr_eq(theirs),
            (None, None) => true,
            (Some(_), None) | (None, Some(_)) => false,
        };
        self.same_tree(other) && self.generation == other.generation && same_filter
    }

    fn of(&self, tree: &SharedTree) -> bool {
        std::ptr::eq(self.tree.as_ptr(), Arc::as_ptr(tree))
    }
}

/// The shown scan as the worker reads it, and what it is.
struct Source {
    tree: SharedTree,
    filter: Option<Arc<FilteredTotals>>,
    origin: Origin,
}

/// The list the table shows.
struct Shown {
    origin: Origin,
    list: FileList,
}

/// The list a worker is building.
struct Pending {
    ticket: u64,
    origin: Origin,
    sort: ListSort,
    worker: JoinHandle<()>,
}

/// What a worker hands back: its ticket, the tree's generation it read, and the list.
struct Built {
    ticket: u64,
    generation: u64,
    list: FileList,
}

thread_local! {
    // shortcut: one File list per thread, as one Explore (`explore::EXPLORER`).
    static LISTER: RefCell<Option<Rc<dyn Any>>> = const { RefCell::new(None) };
}

/// The File list of the Explore a window shows: the table's model, its columns and sort, and the worker's list coming.
pub(crate) struct Lister<C: ExploreWindow> {
    me: Weak<Self>,
    explorer: Rc<Explorer<C>>,
    columns: ColumnsState,
    sort: Cell<ListSort>,
    /// The column the list is sorted by, which keeps its header's arrow wherever the user moves it.
    sorted: Cell<ColumnId>,
    shown: RefCell<Option<Shown>>,
    pending: RefCell<Option<Pending>>,
    tickets: Cell<u64>,
    /// A check of what the list shows is queued for the next turn of the loop.
    queued: Cell<bool>,
    sender: Sender<Built>,
    receiver: Receiver<Built>,
    timer: Timer,
}

/// Wires the File list of `explorer`'s window (`ExploreApi.list-*`), from `Explorer::wire`.
pub(crate) fn wire<C: ExploreWindow>(explorer: &Rc<Explorer<C>>, api: &ExploreApi<'_>) {
    let (sender, receiver) = channel();
    let lister = Rc::new_cyclic(|me| Lister {
        me: me.clone(),
        explorer: explorer.clone(),
        columns: columns_of(api.get_list_column_specs()),
        sort: Cell::new(ListSort::DEFAULT),
        sorted: Cell::new(ColumnId::Size),
        shown: RefCell::default(),
        pending: RefCell::default(),
        tickets: Cell::new(0),
        queued: Cell::new(false),
        sender,
        receiver,
        timer: Timer::default(),
    });
    api.set_list_sort_direction(TableSortDirection::Descending);
    lister.show_columns(api);
    api.set_list_rows(ModelRc::from(lister.clone()));
    Lister::wire(&lister, api);
    let any: Rc<dyn Any> = lister;
    LISTER.set(Some(any));
}

/// Puts the File list's columns back as the user left them (§ 4.9), from the settings (`crate::settings`, installed
/// first); after `explore::install`.
pub fn install(window: &MainWindow) {
    let Some(lister) = lister::<MainWindow>() else {
        return;
    };
    let settings = settings::current(window);
    let saved: Vec<(&str, f32, bool)> = settings
        .list_columns
        .0
        .iter()
        .map(|column| (column.id.as_str(), column.width, column.shown))
        .collect();
    lister.columns.arrange(&saved);
    lister.show_columns(&window.global::<ExploreApi>());
}

/// Keeps the File list's columns as the user leaves them, as the window closes (§ 4.9), in the settings.
pub fn remember(window: &MainWindow) {
    let Some(lister) = lister::<MainWindow>() else {
        return;
    };
    let columns = lister
        .columns
        .all()
        .into_iter()
        .map(|column| SavedColumn {
            id: column.id.to_owned(),
            width: column.width,
            shown: column.shown,
        })
        .collect();
    settings::update(window, |settings| {
        settings.list_columns = SavedColumns(columns);
    });
}

/// The row of `entry` in the File list the main window shows; none when it does not list it.
pub fn row_of(entry: u32) -> Option<usize> {
    let lister = lister::<MainWindow>()?;
    let shown = lister.shown.borrow();
    shown.as_ref()?.list.row_of(entry)
}

/// This thread's File list, if it was wired on a window of type `C`.
fn lister<C: ExploreWindow>() -> Option<Rc<Lister<C>>> {
    LISTER
        .with_borrow(Clone::clone)
        .and_then(|any| any.downcast::<Lister<C>>().ok())
}

/// The File list's columns from what its screen says each one is (`ExploreApi.list-column-specs`, in the order of
/// `COLUMNS`): Folder takes the room the others leave, Name while Folder is hidden; the `HIDDEN` ones wait in the
/// Columns… menu.
fn columns_of(specs: ModelRc<TableColumn>) -> ColumnsState {
    let specs: Vec<TableColumn> = specs.iter().collect();
    let model = TableColumns::new(
        COLUMNS
            .iter()
            .zip(&specs)
            .map(|(&id, spec)| {
                let shown = !HIDDEN.contains(&id);
                if ELASTIC.contains(&id) {
                    Column::elastic(id.as_str(), spec.width, spec.min_width, shown)
                } else {
                    Column::new(id.as_str(), spec.width, shown).with_min(spec.min_width)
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

/// What a column sorts by.
fn list_key(id: ColumnId) -> ListKey {
    match id {
        ColumnId::Name => ListKey::Name,
        ColumnId::Size => ListKey::Size,
        ColumnId::Allocated => ListKey::Allocated,
        ColumnId::Modified => ListKey::Modified,
        ColumnId::Created => ListKey::Created,
        ColumnId::Folder => ListKey::Folder,
        ColumnId::Type => ListKey::Type,
        // Not among the File list's `COLUMNS`: never shown, so never clicked.
        ColumnId::Share | ColumnId::Files | ColumnId::Attributes => ListKey::Size,
    }
}

impl<C: ExploreWindow> Model for Lister<C> {
    type Data = TableRow;

    /// The rows of the list shown; none while it is another scan's. A list older than what it shows (an edit, a new
    /// filter) stays until the new one comes; this asks for it, or for another scan's, on the next turn of the loop.
    fn row_count(&self) -> usize {
        let Some(source) = self.source() else {
            return 0;
        };
        let shown = self.shown.borrow();
        if !shown
            .as_ref()
            .is_some_and(|shown| shown.origin.same(&source.origin))
        {
            self.queue_refresh();
        }
        shown
            .as_ref()
            .filter(|shown| shown.origin.same_tree(&source.origin))
            .map_or(0, |shown| shown.list.len())
    }

    fn row_data(&self, row: usize) -> Option<TableRow> {
        let shown = self.shown.borrow();
        let shown = shown.as_ref()?;
        let entry = shown.list.entry(row)?;
        let mut scans = self.explorer.scans.borrow_mut();
        let explore: &Explore = scans.shown_mut()?;
        if !shown.origin.of(explore.map.drive.shared()) {
            return None;
        }
        let drive = explore.map.drive.read();
        drive
            .tree()
            .contains(entry)
            .then(|| self.row(&drive, explore, entry))
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        // Explore's own: a selection made anywhere shows in the list's rows too (§ 6.1).
        &self.explorer.notify
    }
}

impl<C: ExploreWindow> Lister<C> {
    fn wire(this: &Rc<Self>, api: &ExploreApi<'_>) {
        let l = this.clone();
        api.on_list_opened(move || {
            if let Some(window) = l.explorer.window.upgrade() {
                l.show_columns(&window.api());
            }
            l.refresh();
        });
        let l = this.clone();
        api.on_list_select(move |row, gesture| l.select(row, gesture));
        let l = this.clone();
        api.on_list_sort_requested(move |column, direction| l.sort_requested(column, direction));
        let l = this.clone();
        api.on_list_room_reported(move |_| l.with_api(|api| l.show_columns(api)));
        let l = this.clone();
        api.on_list_column_resized(move |column, width| {
            l.columns.resize(column, width);
            l.with_api(|api| l.show_columns(api));
        });
        let l = this.clone();
        api.on_list_column_dragged(move |x| {
            l.with_api(|api| api.set_list_drop_slot(l.columns.drop_slot(x)));
        });
        let l = this.clone();
        api.on_list_column_moved(move |from, to| {
            l.reorder(|columns| columns.move_column(from, to))
        });
        let l = this.clone();
        api.on_list_column_toggled(move |id| l.reorder(|columns| columns.toggle(&id)));
        let l = this.clone();
        api.on_list_columns_restore_requested(move || l.reorder(ColumnsState::restore));
    }

    /// Runs `show` on the window's `ExploreApi`, while the window is open.
    fn with_api(&self, show: impl FnOnce(&ExploreApi<'_>)) {
        if let Some(window) = self.explorer.window.upgrade() {
            show(&window.api());
        }
    }

    /// The shown scan, and what a list of it is built from now.
    fn source(&self) -> Option<Source> {
        let mut scans = self.explorer.scans.borrow_mut();
        let explore = scans.shown_mut()?;
        let tree = explore.map.drive.shared().clone();
        let filter = explore.map.dim.clone();
        let generation = read(&tree).generation();
        Some(Source {
            origin: Origin {
                tree: Arc::downgrade(&tree),
                generation,
                filter: filter.as_ref().map(Arc::downgrade),
            },
            tree,
            filter,
        })
    }

    /// Row `entry` as the table draws it: its cells in the shown columns' order, and its selection.
    fn row(&self, drive: &DriveRead<'_>, explore: &Explore, entry: u32) -> TableRow {
        let tree = drive.tree();
        let at = entry as usize;
        let cells = self.columns.cells(|id| match id {
            ColumnId::Name => cell(tree.name(entry).to_owned(), InkTone::Normal),
            ColumnId::Size => size_cell(tree.size[at], InkTone::Normal),
            ColumnId::Allocated => size_cell(tree.alloc_bytes(entry), InkTone::Normal),
            ColumnId::Modified => date_cell(tree.mtime[at]),
            ColumnId::Folder => cell(folder_text(drive, entry), InkTone::Normal),
            ColumnId::Type => type_cell(tree.name(entry)),
            ColumnId::Created => date_cell(tree.ctime[at]),
            // Not among the File list's `COLUMNS`.
            ColumnId::Share | ColumnId::Files | ColumnId::Attributes => TableCell::default(),
        });
        flat_row(cells, explore.selection.contains(entry))
    }

    /// Asks for `refresh` on the next turn of the loop, once: never from inside the table's reading of the rows.
    fn queue_refresh(&self) {
        if self.queued.replace(true) {
            return;
        }
        let me = self.me.clone();
        Timer::single_shot(Duration::ZERO, move || {
            if let Some(lister) = me.upgrade() {
                lister.queued.set(false);
                lister.refresh();
            }
        });
    }

    /// Lists the shown scan's files in the sort chosen, unless the list shown or the one coming is that already. A list
    /// of another scan goes at once; one of the same scan stays until the new one comes.
    fn refresh(&self) {
        let Some(window) = self.explorer.window.upgrade() else {
            return;
        };
        let api = window.api();
        let Some(source) = self.source() else {
            return;
        };
        let sort = self.sort.get();
        let other_tree = self
            .shown
            .borrow()
            .as_ref()
            .is_some_and(|shown| !shown.origin.same_tree(&source.origin));
        if other_tree {
            *self.shown.borrow_mut() = None;
            api.set_list_cursor_row(-1);
            self.explorer.notify.reset();
        }
        let current = self.shown.borrow().as_ref().is_some_and(|shown| {
            shown.origin.same(&source.origin) && shown.list.sorted_by() == sort
        });
        if current {
            // A list asked for before (another sort, chosen and taken back) is no longer wanted.
            *self.pending.borrow_mut() = None;
            api.set_list_busy(false);
            return;
        }
        let coming = self
            .pending
            .borrow()
            .as_ref()
            .is_some_and(|pending| pending.origin.same(&source.origin) && pending.sort == sort);
        if !coming {
            self.start(source, sort, &api);
        }
    }

    /// Lists `source`'s files in `sort` on a worker; the poll installs the list when it comes.
    fn start(&self, source: Source, sort: ListSort, api: &ExploreApi<'_>) {
        let ticket = self.tickets.get().wrapping_add(1);
        self.tickets.set(ticket);
        let sender = self.sender.clone();
        let Source {
            tree: shared,
            filter,
            origin,
        } = source;
        // shortcut: the worker holds the tree's read lock while it sorts (a second on 14 million files), so an edit
        // waits that long; copy the keys out first if edits are felt to stall.
        let worker = std::thread::spawn(move || {
            let built = {
                let tree = read(&shared);
                let mut list = FileList::build(&tree, filter.as_deref());
                list.sort(&tree, sort);
                Built {
                    ticket,
                    generation: tree.generation(),
                    list,
                }
            };
            if sender.send(built).is_err() {
                eprintln!("file list: listed for a window that has closed");
            }
        });
        *self.pending.borrow_mut() = Some(Pending {
            ticket,
            origin,
            sort,
            worker,
        });
        api.set_list_busy(true);
        if !self.timer.running() {
            let me = self.me.clone();
            self.timer.start(TimerMode::Repeated, POLL, move || {
                if let Some(lister) = me.upgrade() {
                    lister.poll();
                }
            });
        }
    }

    /// Every `POLL` while a worker runs: its list, if it came and is still the one wanted; the timer stops with it.
    fn poll(&self) {
        // Read before the channel: a worker that ended after the read has sent its list by then.
        let ended = self
            .pending
            .borrow()
            .as_ref()
            .is_some_and(|pending| pending.worker.is_finished());
        while let Ok(built) = self.receiver.try_recv() {
            let wanted = self
                .pending
                .borrow()
                .as_ref()
                .is_some_and(|pending| pending.ticket == built.ticket);
            let pending = if wanted {
                self.pending.borrow_mut().take()
            } else {
                None
            };
            if let Some(pending) = pending {
                self.install(pending.origin, built);
            }
        }
        if ended && self.pending.borrow_mut().take().is_some() {
            eprintln!("file list: the worker ended without a list");
            self.with_api(|api| api.set_list_busy(false));
        }
        if self.pending.borrow().is_none() {
            self.timer.stop();
        }
    }

    /// Shows `built`, the cursor kept on its file.
    fn install(&self, origin: Origin, built: Built) {
        let Some(window) = self.explorer.window.upgrade() else {
            return;
        };
        let api = window.api();
        let cursor = usize::try_from(api.get_list_cursor_row())
            .ok()
            .and_then(|row| self.shown.borrow().as_ref()?.list.entry(row));
        let row = cursor.and_then(|entry| built.list.row_of(entry));
        *self.shown.borrow_mut() = Some(Shown {
            origin: Origin {
                generation: built.generation,
                ..origin
            },
            list: built.list,
        });
        api.set_list_cursor_row(row.map_or(-1, dome_ui::to_int));
        api.set_list_busy(false);
        self.explorer.notify.reset();
    }

    /// § 6.1 on the list's row `row`: Explore's one selection, shown in the tree and the map too.
    fn select(&self, row: i32, gesture: TableGesture) {
        let Some(window) = self.explorer.window.upgrade() else {
            return;
        };
        let api = window.api();
        {
            let shown = self.shown.borrow();
            let Some(shown) = shown.as_ref() else {
                return;
            };
            let mut scans = self.explorer.scans.borrow_mut();
            let Some(explore) = scans.shown_mut() else {
                return;
            };
            if !shown.origin.of(explore.map.drive.shared()) {
                return;
            }
            explore.selection.apply(gesture, row, &shown.list);
            explore.map.selected = explore.selection.entries().to_vec();
            explore_selection::show(&api, explore);
        }
        self.explorer.notify.reset();
    }

    /// A header was clicked: the arrow moves at once, the rows when the worker has sorted them.
    fn sort_requested(&self, column: i32, direction: TableSortDirection) {
        let Some(id) = self.columns.id_at(column) else {
            return;
        };
        self.sort.set(ListSort {
            key: list_key(id),
            descending: direction == TableSortDirection::Descending,
        });
        self.sorted.set(id);
        self.with_api(|api| {
            api.set_list_sort_column(column);
            api.set_list_sort_direction(direction);
        });
        self.refresh();
    }

    /// The columns laid out in the room the screen last reported, the Columns… menu that lists them, and the sorted
    /// column's place among them (-1 while it is hidden).
    fn show_columns(&self, api: &ExploreApi<'_>) {
        self.columns.set_room(api.get_room());
        api.set_list_columns(self.columns.columns());
        api.set_list_columns_width(self.columns.columns_width());
        api.set_list_columns_menu(
            self.columns
                .menu(api.get_list_columns_title(), api.get_columns_pinned()),
        );
        api.set_list_sort_column(self.columns.position_of(self.sorted.get()));
    }

    /// Changes which columns are shown or their order, then gives the table the columns again and every row its cells
    /// in the new order.
    fn reorder(&self, change: impl FnOnce(&ColumnsState)) {
        change(&self.columns);
        self.with_api(|api| {
            api.set_list_drop_slot(-1);
            self.show_columns(api);
        });
        self.explorer.notify.reset();
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use diskdome_core::Filter;

    use super::*;
    use crate::test_tree::{add, empty, wide_drive};

    /// `C:\` holding `Users` (`a.txt` 9 MB, `b10.txt` and `b2.txt` 1 MB each), `Games` (`big.pak` 8 MB, and `Saves`
    /// with `slot.sav` 3 MB) and `LICENSE` (2 MB, no extension). Entries: 0 root, 1 Users, 2 a.txt, 3 b10.txt,
    /// 4 b2.txt, 5 Games, 6 big.pak, 7 Saves, 8 slot.sav, 9 LICENSE. The files' Modified dates follow no order of
    /// their names, either way, so a sort by name cannot pass for one by date.
    fn sample() -> Tree {
        let mut tree = empty();
        let root = add(&mut tree, "C:\\", 0, 0, true);
        let users = add(&mut tree, "Users", root, 0, true);
        let a = add(&mut tree, "a.txt", users, 9_000_000, false);
        let b10 = add(&mut tree, "b10.txt", users, 1_000_000, false);
        let b2 = add(&mut tree, "b2.txt", users, 1_000_000, false);
        let games = add(&mut tree, "Games", root, 0, true);
        let big = add(&mut tree, "big.pak", games, 8_000_000, false);
        let saves = add(&mut tree, "Saves", games, 0, true);
        let slot = add(&mut tree, "slot.sav", saves, 3_000_000, false);
        let license = add(&mut tree, "LICENSE", root, 2_000_000, false);
        for (file, modified) in [(a, 3), (b2, 1), (b10, 5), (big, 2), (license, 6), (slot, 4)] {
            tree.mtime[file as usize] = 1_700_000_000 + modified;
        }
        tree.finish(root);
        tree
    }

    fn names(tree: &Tree, list: &FileList) -> Vec<String> {
        (0..list.len())
            .filter_map(|row| list.entry(row))
            .map(|entry| tree.name(entry).to_owned())
            .collect()
    }

    fn sorted(key: ListKey, descending: bool) -> Vec<String> {
        let tree = sample();
        let mut list = FileList::build(&tree, None);
        list.sort(&tree, ListSort { key, descending });
        names(&tree, &list)
    }

    /// § 4.9: every file of the scan, no folder, largest first; files as large by name, in natural order.
    #[test]
    fn every_file_largest_first() {
        let tree = sample();
        let list = FileList::build(&tree, None);
        assert_eq!(
            names(&tree, &list),
            [
                "a.txt", "big.pak", "slot.sav", "LICENSE", "b2.txt", "b10.txt"
            ]
        );
        assert_eq!(list.sorted_by(), ListSort::DEFAULT);
    }

    /// § 4.3: by name in File Explorer's order, case ignored.
    #[test]
    fn sorted_by_name_in_natural_order() {
        assert_eq!(
            sorted(ListKey::Name, false),
            [
                "a.txt", "b2.txt", "b10.txt", "big.pak", "LICENSE", "slot.sav"
            ]
        );
    }

    /// § 4.3: Folder sorts by the whole path of the folder, `C:\` before `C:\Games` before `C:\Games\Saves` before
    /// `C:\Users`; the files of one folder by name.
    #[test]
    fn sorted_by_folder_follows_the_whole_path() {
        assert_eq!(
            sorted(ListKey::Folder, false),
            [
                "LICENSE", "big.pak", "slot.sav", "a.txt", "b2.txt", "b10.txt"
            ]
        );
    }

    /// Descending, the folders come the other way and each one's files stay by name, as the Tree keeps its ties.
    #[test]
    fn sorted_by_folder_descending_keeps_the_names_in_order() {
        assert_eq!(
            sorted(ListKey::Folder, true),
            [
                "a.txt", "b2.txt", "b10.txt", "slot.sav", "big.pak", "LICENSE"
            ]
        );
    }

    /// § 4.9: Type is the extension; a file without one comes last both ways.
    #[test]
    fn sorted_by_type_with_no_extension_last_both_ways() {
        assert_eq!(
            sorted(ListKey::Type, false),
            [
                "big.pak", "slot.sav", "a.txt", "b2.txt", "b10.txt", "LICENSE"
            ]
        );
        assert_eq!(
            sorted(ListKey::Type, true),
            [
                "a.txt", "b2.txt", "b10.txt", "slot.sav", "big.pak", "LICENSE"
            ]
        );
    }

    /// § 4.9: the filters narrow the list; what they leave out is not listed.
    #[test]
    fn the_filters_narrow_the_list() {
        let tree = sample();
        let mut filtered = FilteredTotals::default();
        let filter = Filter {
            size: 2_000_000..=u64::MAX,
            ..Filter::default()
        };
        filtered.compute(&tree, &filter);
        let list = FileList::build(&tree, Some(&filtered));
        assert_eq!(
            names(&tree, &list),
            ["a.txt", "big.pak", "slot.sav", "LICENSE"]
        );
    }

    /// An entry taken out of the tree is not listed.
    #[test]
    fn a_removed_file_is_not_listed() {
        let mut tree = sample();
        tree.remove(6);
        let list = FileList::build(&tree, None);
        assert!(!names(&tree, &list).contains(&"big.pak".to_owned()));
        assert_eq!(list.len(), 5);
    }

    /// The sort split between the cores gives the order one thread gives.
    #[test]
    fn the_parallel_sort_matches_one_thread() {
        let tree = wide_drive(4, 4, 8_192);
        let list = FileList::build(&tree, None);
        let mut one = list.files.clone();
        one.sort_by(|&a, &b| compare(&tree, ListSort::DEFAULT, &[], a, b));
        assert!(list.len() > PARALLEL_FROM, "split between the cores");
        assert_eq!(list.files, one);
    }

    /// § 4.9's measurement: the list of a drive of about 14 million entries built and sorted by each column, each
    /// timed, with the memory the list holds (4 bytes a file). Run by the PM (about 2 GB of memory, a minute to build
    /// the tree): `cargo test -p diskdome-ui --release --lib file_list -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement, in release"]
    fn a_drive_of_14_million_entries_is_listed_and_sorted() {
        // 2,000 folders of 10 folders of 700 files: 14,022,001 entries, 14,000,000 files.
        const TOP: u64 = 2_000;
        const SUB: u64 = 10;
        const FILES: u64 = 700;
        let tree = wide_drive(TOP, SUB, FILES);

        let start = Instant::now();
        let mut list = FileList::build(&tree, None);
        let built = start.elapsed();
        assert_eq!(list.len() as u64, TOP * SUB * FILES);
        println!(
            "File list of {} files: built and sorted by size in {built:?}, {:.1} MB",
            list.len(),
            (list.files.capacity() * size_of::<u32>()) as f64 / 1e6
        );
        for key in [
            ListKey::Name,
            ListKey::Allocated,
            ListKey::Modified,
            ListKey::Created,
            ListKey::Folder,
            ListKey::Type,
            ListKey::Size,
        ] {
            let start = Instant::now();
            list.sort(
                &tree,
                ListSort {
                    key,
                    descending: false,
                },
            );
            println!("sorted by {key:?}: {:?}", start.elapsed());
        }
    }
}
