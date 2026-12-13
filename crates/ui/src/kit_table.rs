//! The Kit table's fake rows (`docs/design-system.md` § 5.10, § 9): millions of rows, each built only when the
//! table asks for it, the selection kept by `dome_ui::table`. The table's test window (`tests/table_headless.rs`)
//! uses them too. Sorting only flips the order: the fake rows are already largest first on every column.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use dome_ui::table::{TableGesture as Gesture, TableSelection};

use crate::kit_tree::KitTree;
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
const LARGEST: f64 = 2.0e12;
const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
const STEP: f64 = 1024.0;

/// The fake rows and their selection.
pub struct FakeRows {
    count: u32,
    /// Smallest first: the order a sort reversed.
    reversed: Cell<bool>,
    selection: RefCell<TableSelection>,
    notify: ModelNotify,
}

impl FakeRows {
    pub fn new(count: u32) -> Rc<Self> {
        Rc::new(Self {
            count,
            reversed: Cell::new(false),
            selection: RefCell::new(TableSelection::default()),
            notify: ModelNotify::default(),
        })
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
        let row = u32::try_from(row).ok().filter(|&row| row < self.count)?;
        let item = if self.reversed.get() {
            self.count - 1 - row
        } else {
            row
        };
        Some(fake_row(item, self.selection.borrow().contains(row)))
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
        TableGesture::Clear => Gesture::Clear,
    }
}

/// Wires the Kit's table: its rows, the selection, the sort and the line that says what happened.
pub fn install(kit: &KitWindow) {
    let rows = FakeRows::new(KIT_ROWS);
    let data = kit.global::<KitTableData>();
    data.set_rows(ModelRc::from(rows.clone()));

    let weak = kit.as_weak();
    let selecting = rows.clone();
    data.on_select(move |row, gesture| {
        selecting.select(row, gesture);
        say(
            &weak,
            format!(
                "{gesture:?} on row {row}: {} selected",
                selecting.selected()
            ),
        );
    });

    let weak = kit.as_weak();
    data.on_sort(move |column, direction| {
        rows.sort(direction);
        if let Some(kit) = weak.upgrade() {
            let data = kit.global::<KitTableData>();
            data.set_sort_column(column);
            data.set_sort_direction(direction);
        }
        say(&weak, format!("sorted on column {column}, {direction:?}"));
    });

    let weak = kit.as_weak();
    data.on_activated(move |row| say(&weak, format!("opened row {row}")));
    let weak = kit.as_weak();
    data.on_context_menu(move |row| say(&weak, format!("menu on row {row}")));

    install_tree(kit);
    crate::table_columns::wire_section(kit, &crate::table_columns::section_columns());
}

/// The Kit's tree: its rows, and the folders it opens and closes when the table asks.
fn install_tree(kit: &KitWindow) {
    let tree = Rc::new(RefCell::new(KitTree::sample()));
    let model = Rc::new(VecModel::from(tree.borrow().rows()));
    let data = kit.global::<KitTableData>();
    data.set_tree_rows(ModelRc::from(model.clone()));
    let weak = kit.as_weak();
    data.on_tree_requested(move |row, action| {
        if let Ok(row) = usize::try_from(row) {
            tree.borrow_mut().apply(row, action);
            model.set_vec(tree.borrow().rows());
        }
        say(&weak, format!("tree: {action:?} on row {row}"));
    });
}

fn say(kit: &slint::Weak<KitWindow>, text: String) {
    if let Some(kit) = kit.upgrade() {
        kit.global::<KitTableData>().set_said(text.into());
    }
}

/// Row `item` of the fake drive: sizes shrink down the rows, the other values vary.
fn fake_row(item: u32, selected: bool) -> TableRow {
    let bytes = LARGEST / f64::from(item + 1);
    let size_tone = if item % NOT_COUNTED_EVERY == NOT_COUNTED_EVERY - 1 {
        InkTone::Faint
    } else {
        InkTone::Normal
    };
    let cells = [
        cell(format!("file-{item:08}.dat"), InkTone::Normal),
        size_cell(bytes, size_tone),
        cell((item % 997).to_string(), InkTone::Normal),
        cell(
            format!(
                "2026-{:02}-{:02} {:02}:{:02}",
                item % 12 + 1,
                item % 28 + 1,
                item % 24,
                item % 60
            ),
            InkTone::Normal,
        ),
        cell(attributes(item).to_owned(), InkTone::Muted),
        share_cell(item),
    ];
    TableRow {
        cells: ModelRc::new(VecModel::from(cells.to_vec())),
        selected,
        // The Kit's rows are flat: no tree, no state, no badge.
        depth: 0,
        parent: -1,
        expandable: false,
        expanded: false,
        kind: TableEntryKind::File,
        swatch: Color::default(),
        state: TableRowState::Normal,
        progress: 0.0,
        after: SharedString::default(),
        badges: ModelRc::new(VecModel::from(Vec::new())),
    }
}

fn cell(text: String, tone: InkTone) -> TableCell {
    TableCell {
        text: SharedString::from(text),
        tone,
        tooltip: SharedString::default(),
        unit: SharedString::default(),
        share: 0.0,
    }
}

/// A size's cell (§ 4.1): the number, and its unit in a slot of its own.
fn size_cell(bytes: f64, tone: InkTone) -> TableCell {
    let text = size_text(bytes);
    let (number, unit) = text.rsplit_once(' ').unwrap_or((text.as_str(), ""));
    TableCell {
        unit: SharedString::from(unit),
        ..cell(number.to_owned(), tone)
    }
}

/// A percent's cell (§ 4.2): the share of the parent as a number and as the bar's fill.
fn share_cell(item: u32) -> TableCell {
    let share = f64::from(item % SHARE_STEPS) / f64::from(SHARE_STEPS);
    TableCell {
        // One decimal, as § 4.1 says.
        share: share as f32,
        ..cell(format!("{:.1}%", share * 100.0), InkTone::Normal)
    }
}

/// Three significant figures, binary steps labelled as File Explorer does (§ 4.1).
pub fn size_text(bytes: f64) -> String {
    let mut value = bytes;
    let mut unit = 0;
    while value >= 1000.0 && unit + 1 < UNITS.len() {
        value /= STEP;
        unit += 1;
    }
    let decimals = if unit == 0 || value >= 100.0 {
        0
    } else if value >= 10.0 {
        1
    } else {
        2
    };
    format!("{value:.decimals$} {}", UNITS[unit])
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

#[cfg(test)]
mod tests {
    use super::size_text;

    #[test]
    fn sizes_keep_three_figures() {
        assert_eq!(size_text(512.0), "512 B");
        assert_eq!(size_text(1260.0), "1.23 KB");
        assert_eq!(size_text(2.0e12), "1.82 TB");
    }
}
