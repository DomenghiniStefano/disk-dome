//! The Kit table's fake rows (`crates/dome-ui/ui/components/table/table.slint`, `docs/slint.md` › The Kit): millions of
//! rows, each built only when the table asks for it, the selection kept by `dome_ui::table`. The table's test window
//! (`tests/table_headless.rs`) uses them too. Sorting only flips the order: the fake rows are already largest first on
//! every column.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use dome_ui::table::{TableGesture as Gesture, TableSelection};

use crate::kit_tree::KitTree;
use crate::table_cells::{cell, exact_percent_text, percent_text, size_cell};
use crate::table_columns::{
    COLUMN_ATTRIBUTES, COLUMN_FILES, COLUMN_MODIFIED, COLUMN_NAME, COLUMN_SHARE, COLUMN_SIZE,
    ColumnsState, section_columns,
};
use slint::{
    Color, ComponentHandle, Model, ModelNotify, ModelRc, ModelTracker, SharedString, VecModel,
};

use crate::generated::{
    InkTone, KitTableData, KitWindow, TableCell, TableEntryKind, TableGesture, TableRow,
    TableRowState, TableSortDirection,
};

/// How many rows the Kit's table holds: as many entries as the largest drive of the targets (§ Performance).
pub const KIT_ROWS: u32 = 14_000_000;
/// Every this many rows a size is shown but not counted (`ink-faint`, § 4.1), so the Kit shows the tone.
const NOT_COUNTED_EVERY: u32 = 50;
/// The shares the fake rows cycle through, in steps of 1 / this of the parent.
const SHARE_STEPS: u32 = 40;
/// The first row's size, 1.82 TB; the others shrink from it.
const LARGEST: u64 = 2_000_000_000_000;

/// The fake rows and their selection, their cells in the order of the table's columns.
pub struct FakeRows {
    count: u32,
    columns: ColumnsState,
    /// Smallest first: the order a sort reversed.
    reversed: Cell<bool>,
    selection: RefCell<TableSelection>,
    notify: ModelNotify,
}

impl FakeRows {
    /// `count` rows for a table drawing `columns`: a column moved, hidden or shown gives the table its rows again.
    pub fn new(count: u32, columns: &ColumnsState) -> Rc<Self> {
        let rows = Rc::new(Self {
            count,
            columns: columns.clone(),
            reversed: Cell::new(false),
            selection: RefCell::new(TableSelection::default()),
            notify: ModelNotify::default(),
        });
        let weak = Rc::downgrade(&rows);
        columns.on_order_changed(move |_| {
            if let Some(rows) = Weak::upgrade(&weak) {
                rows.notify.reset();
            }
        });
        rows
    }

    /// Applies a gesture the table reported; -1 (no cursor) is outside the table, so only `all` and `clear` act.
    pub fn select(&self, row: i32, gesture: TableGesture) {
        let row = u32::try_from(row).unwrap_or(u32::MAX);
        self.selection
            .borrow_mut()
            .apply(plain_gesture(gesture), row, self.count);
        self.notify.reset();
    }

    /// Sorts: the fake rows only flip. The selection goes, since every row moved.
    pub fn sort(&self, direction: TableSortDirection) {
        self.reversed
            .set(direction == TableSortDirection::Ascending);
        self.selection
            .borrow_mut()
            .apply(Gesture::Clear, 0, self.count);
        self.notify.reset();
    }

    /// Row `row`'s name, read without building the row: what the table's type-ahead reads
    /// (`dome_ui::table_typeahead::IndexedRows`).
    pub fn name(&self, row: usize) -> Option<String> {
        self.item_at(row).map(|(_, item)| fake_name(item))
    }

    /// Row `row` and the item it shows, smallest first once a sort reversed them; `None` past the last row.
    fn item_at(&self, row: usize) -> Option<(u32, u32)> {
        let row = u32::try_from(row).ok().filter(|&row| row < self.count)?;
        let item = if self.reversed.get() {
            self.count - 1 - row
        } else {
            row
        };
        Some((row, item))
    }

    /// How many rows are selected.
    pub fn selected(&self) -> u64 {
        self.selection.borrow().len()
    }
}

impl Model for FakeRows {
    type Data = TableRow;

    fn row_count(&self) -> usize {
        usize::try_from(self.count).unwrap_or(usize::MAX)
    }

    fn row_data(&self, row: usize) -> Option<TableRow> {
        let (row, item) = self.item_at(row)?;
        Some(fake_row(
            item,
            self.selection.borrow().contains(row),
            &self.columns,
        ))
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
}

/// The generated gesture as `dome_ui::table` names it.
pub fn plain_gesture(gesture: TableGesture) -> Gesture {
    match gesture {
        TableGesture::Only => Gesture::Only,
        TableGesture::Toggle => Gesture::Toggle,
        TableGesture::Extend => Gesture::Extend,
        TableGesture::ExtendAdd => Gesture::ExtendAdd,
        TableGesture::All => Gesture::All,
        TableGesture::Level => Gesture::Level,
        TableGesture::Clear => Gesture::Clear,
    }
}

/// Wires the Kit's table: its rows, the selection, the sort and the line that says what happened.
pub fn install(kit: &KitWindow) {
    // The Kit's tables share their columns: a column moved or hidden in one is moved or hidden in all.
    let columns = section_columns();
    let rows = FakeRows::new(KIT_ROWS, &columns);
    let data = kit.global::<KitTableData>();
    data.set_rows(ModelRc::from(rows.clone()));

    let weak = kit.as_weak();
    let selecting = rows.clone();
    data.on_select(move |row, gesture| {
        selecting.select(row, gesture);
        if let Some(kit) = weak.upgrade() {
            kit.global::<KitTableData>()
                .set_has_selection(selecting.selected() > 0);
        }
        say(
            &weak,
            format!(
                "{gesture:?} on row {row}: {} selected",
                selecting.selected()
            ),
        );
    });

    // The sort is kept by column, not by place: a column moved or hidden takes its arrow with it.
    let sorted = Rc::new(Cell::new(columns.id_at(data.get_sort_column())));
    let weak = kit.as_weak();
    let following = sorted.clone();
    columns.on_order_changed(move |columns| {
        if let (Some(kit), Some(id)) = (weak.upgrade(), following.get()) {
            kit.global::<KitTableData>()
                .set_sort_column(columns.position_of(id));
        }
    });
    let sorting = columns.clone();
    let weak = kit.as_weak();
    data.on_sort(move |column, direction| {
        rows.sort(direction);
        sorted.set(sorting.id_at(column));
        if let Some(kit) = weak.upgrade() {
            let data = kit.global::<KitTableData>();
            data.set_sort_column(column);
            data.set_sort_direction(direction);
            // The sort cleared the selection.
            data.set_has_selection(false);
        }
        say(&weak, format!("sorted on column {column}, {direction:?}"));
    });

    let weak = kit.as_weak();
    data.on_activated(move |row| say(&weak, format!("opened row {row}")));
    let weak = kit.as_weak();
    data.on_context_menu(move |row| say(&weak, format!("menu on row {row}")));
    install_rename(kit);

    install_tree(kit, &columns);
    install_special(kit, &columns);
    install_actions(kit);
    crate::table_columns::wire_section(kit, &columns);
}

/// The actions sample's files (`crates/dome-ui/ui/components/table/table.slint`): name and size; the cells of a row
/// share one of the Kit's lists of actions.
const ACTION_FILES: [(&str, u64); 6] = [
    ("report.pdf", 2_400_000),
    ("photos.zip", 810_000_000),
    ("setup.exe", 65_000_000),
    ("movie.mkv", 4_200_000_000),
    ("notes.txt", 12_000),
    ("backup.iso", 3_900_000_000),
];
/// The online-only file, whose Open is disabled, and the file with two actions only.
pub const ONLINE_FILE: usize = 3;
pub const TWO_ACTIONS_FILE: usize = 4;

/// The actions sample: its rows and their selection; what it reports, the Kit's Slint says.
fn install_actions(kit: &KitWindow) {
    let data = kit.global::<KitTableData>();
    let (every, online, two) = (
        data.get_file_actions(),
        data.get_online_actions(),
        data.get_two_actions(),
    );
    let rows: Vec<TableRow> = ACTION_FILES
        .iter()
        .enumerate()
        .map(|(at, &(name, size))| {
            let actions = match at {
                ONLINE_FILE => online.clone(),
                TWO_ACTIONS_FILE => two.clone(),
                _ => every.clone(),
            };
            let cells = vec![
                cell(name.to_owned(), InkTone::Normal),
                size_cell(size, InkTone::Normal),
                TableCell {
                    actions,
                    ..TableCell::default()
                },
            ];
            flat_row(ModelRc::new(VecModel::from(cells)), false)
        })
        .collect();
    let model = Rc::new(VecModel::from(rows));
    data.set_action_rows(ModelRc::from(model.clone()));

    let selection = RefCell::new(TableSelection::default());
    data.on_action_select(move |row, gesture| {
        let count = u32::try_from(model.row_count()).unwrap_or(u32::MAX);
        let mut selection = selection.borrow_mut();
        selection.apply(
            plain_gesture(gesture),
            u32::try_from(row).unwrap_or(u32::MAX),
            count,
        );
        for (at, mut row) in model.iter().enumerate() {
            let selected = u32::try_from(at).is_ok_and(|at| selection.contains(at));
            if row.selected != selected {
                row.selected = selected;
                model.set_row_data(at, row);
            }
        }
    });
}

/// The Kit's tree: its rows, and the folders it opens and closes when the table asks or its columns change.
fn install_tree(kit: &KitWindow, columns: &ColumnsState) {
    let tree = Rc::new(RefCell::new(KitTree::sample()));
    let model = Rc::new(VecModel::from(tree.borrow().rows(columns)));
    let data = kit.global::<KitTableData>();
    data.set_tree_rows(ModelRc::from(model.clone()));
    let (reordered_tree, reordered_model) = (tree.clone(), model.clone());
    columns.on_order_changed(move |columns| {
        reordered_model.set_vec(reordered_tree.borrow().rows(columns));
    });
    let columns = columns.clone();
    let weak = kit.as_weak();
    data.on_tree_requested(move |row, action| {
        if let Ok(row) = usize::try_from(row) {
            tree.borrow_mut().apply(row, action);
            model.set_vec(tree.borrow().rows(&columns));
        }
        say(&weak, format!("tree: {action:?} on row {row}"));
    });
}

/// The Kit's special entries (§ 4.9): a flat sample, its cells following the shared columns.
fn install_special(kit: &KitWindow, columns: &ColumnsState) {
    let special = KitTree::special();
    let model = Rc::new(VecModel::from(special.rows(columns)));
    kit.global::<KitTableData>()
        .set_special_rows(ModelRc::from(model.clone()));
    columns.on_order_changed(move |columns| model.set_vec(special.rows(columns)));
}

fn say(kit: &slint::Weak<KitWindow>, text: String) {
    if let Some(kit) = kit.upgrade() {
        kit.global::<KitTableData>().set_said(text.into());
    }
}

/// The characters Windows refuses in a name (§ 6.5); the Kit's rename checks only these, the app checks the rest.
const FORBIDDEN: [char; 9] = ['\\', '/', ':', '*', '?', '"', '<', '>', '|'];

/// What is wrong with a name the Kit's live table renames to: one of Windows' forbidden characters; `None` when it is
/// fine. The Kit's own words, not translated.
fn rename_error(name: &str) -> Option<String> {
    name.chars()
        .find(|c| FORBIDDEN.contains(c))
        .map(|c| format!("A name can't contain {c}"))
}

/// Wires the live table's rename: each change is checked as it is typed, Enter takes a valid name (the fake rows keep
/// theirs: the line says what would be renamed) and refuses one with a forbidden character.
fn install_rename(kit: &KitWindow) {
    let data = kit.global::<KitTableData>();
    let weak = kit.as_weak();
    data.on_rename_edited(move |_row, text| {
        if let Some(kit) = weak.upgrade() {
            kit.global::<KitTableData>()
                .set_rename_error(rename_error(&text).unwrap_or_default().into());
        }
    });
    let weak = kit.as_weak();
    data.on_rename_committed(move |row, text| {
        let error = rename_error(&text);
        if error.is_none() {
            say(&weak, format!("renamed row {row} to {text}"));
        }
        if let Some(kit) = weak.upgrade() {
            kit.global::<KitTableData>()
                .set_rename_error(error.unwrap_or_default().into());
        }
    });
    let weak = kit.as_weak();
    data.on_rename_cancelled(move |row| {
        if let Some(kit) = weak.upgrade() {
            kit.global::<KitTableData>()
                .set_rename_error(SharedString::default());
        }
        say(&weak, format!("rename of row {row} cancelled"));
    });
}

/// A flat row of the Kit's tables (and of the Table's tests): no tree, no state, no badge.
pub fn flat_row(cells: ModelRc<TableCell>, selected: bool) -> TableRow {
    TableRow {
        cells,
        selected,
        depth: 0,
        parent: -1,
        expandable: false,
        expanded: false,
        kind: TableEntryKind::File,
        swatch: Color::default(),
        state: TableRowState::Normal,
        progress: 0.0,
        after: SharedString::default(),
        badges: ModelRc::default(),
    }
}

/// Row `item` of the fake drive, its cells in the order of `columns`.
fn fake_row(item: u32, selected: bool, columns: &ColumnsState) -> TableRow {
    flat_row(columns.cells(|id| fake_cell(item, id)), selected)
}

/// The cell of column `id` in row `item`: sizes shrink down the rows, the other values vary; a column the fake drive
/// has no value for is empty.
/// A fake item's name.
fn fake_name(item: u32) -> String {
    format!("file-{item:08}.dat")
}

fn fake_cell(item: u32, id: &str) -> TableCell {
    match id {
        COLUMN_NAME => cell(fake_name(item), InkTone::Normal),
        COLUMN_SIZE => {
            let tone = if item % NOT_COUNTED_EVERY == NOT_COUNTED_EVERY - 1 {
                InkTone::Faint
            } else {
                InkTone::Normal
            };
            size_cell(LARGEST / u64::from(item + 1), tone)
        }
        COLUMN_FILES => cell((item % 997).to_string(), InkTone::Normal),
        COLUMN_MODIFIED => modified_cell(item),
        COLUMN_ATTRIBUTES => cell(attributes(item).to_owned(), InkTone::Muted),
        COLUMN_SHARE => share_cell(item),
        _ => TableCell::default(),
    }
}

/// A percent's cell (§ 4.2): the share of the parent as a number and as the bar's fill, its tooltip the exact share
/// (`crates/dome-ui/ui/components/table/table.slint`).
fn share_cell(item: u32) -> TableCell {
    let part = item % SHARE_STEPS;
    TableCell {
        share: (f64::from(part) / f64::from(SHARE_STEPS)) as f32,
        tooltip: SharedString::from(exact_percent_text(u64::from(part), u64::from(SHARE_STEPS))),
        ..cell(
            percent_text(u64::from(part), u64::from(SHARE_STEPS)),
            InkTone::Normal,
        )
    }
}

/// A date's cell (§ 4.1): the day and the minute, its tooltip the full date and time down to the second
/// (`crates/dome-ui/ui/components/table/table.slint`).
fn modified_cell(item: u32) -> TableCell {
    let minute = format!(
        "2026-{:02}-{:02} {:02}:{:02}",
        item % 12 + 1,
        item % 28 + 1,
        item % 24,
        item % 60
    );
    TableCell {
        tooltip: SharedString::from(format!("{minute}:{:02}", item * 7 % 60)),
        ..cell(minute, InkTone::Normal)
    }
}

/// A few attribute letters, so the column is not empty.
fn attributes(item: u32) -> &'static str {
    match item % 7 {
        0 => "A",
        1 => "HS",
        2 => "R",
        _ => "",
    }
}
