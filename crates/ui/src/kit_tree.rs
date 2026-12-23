//! The Kit's sample tree of the Table (`docs/design-system.md` § 5.10, § 9): a few folders and files, with the states the
//! tree shows (a pending row, an ancestor kept for a search, the badges). Fake data, built in Rust like `kit_table`: the
//! flat rows the table reads, and what the tree does when the table asks to open or close a folder.

use slint::{Color, ModelRc, SharedString, VecModel};

use crate::generated::{
    InkTone, TableBadge, TableCell, TableEntryKind, TableRow, TableRowState, TableTreeAction,
};
use crate::table_columns::{COLUMN_NAME, COLUMN_SIZE, ColumnsState};

/// One entry of the sample: its parent by index, its kind and state, and what it shows after the name.
struct Item {
    name: &'static str,
    size: &'static str,
    unit: &'static str,
    parent: Option<usize>,
    folder: bool,
    open: bool,
    state: TableRowState,
    progress: f32,
    tooltip: &'static str,
    badges: Vec<TableBadge>,
}

/// The sample tree, in the order the screen lists it: a child after its parent.
pub struct KitTree {
    items: Vec<Item>,
}

impl KitTree {
    pub fn sample() -> Self {
        let item = |name, size, unit, parent, folder, open| Item {
            name,
            size,
            unit,
            parent,
            folder,
            open,
            state: TableRowState::Normal,
            progress: 0.0,
            tooltip: "",
            badges: Vec::new(),
        };
        let mut items = vec![
            item("Projects", "4.20", "GB", None, true, true),
            item("src", "310", "MB", Some(0), true, false),
            item("main.rs", "12", "KB", Some(1), false, false),
            item("target", "18.6", "GB", None, true, false),
            item("debug", "18.6", "GB", Some(3), true, false),
            item("build.bin", "1.40", "GB", None, false, false),
            item("Windows", "24.0", "GB", None, true, false),
            item("System32", "22.1", "GB", Some(6), true, false),
            item("Pictures", "1.10", "GB", None, true, true),
            item("holiday.jpg", "3.80", "MB", Some(8), false, false),
        ];
        items[3].badges = vec![TableBadge::Rebuildable];
        items[5].state = TableRowState::Pending;
        items[5].progress = 0.4;
        items[5].tooltip = "Deleting: 40%";
        items[6].badges = vec![TableBadge::System];
        items[8].state = TableRowState::Ancestor;
        Self { items }
    }

    fn shown(&self, index: usize) -> bool {
        match self.items[index].parent {
            None => true,
            Some(parent) => self.items[parent].open && self.shown(parent),
        }
    }

    fn depth(&self, index: usize) -> i32 {
        match self.items[index].parent {
            None => 0,
            Some(parent) => 1 + self.depth(parent),
        }
    }

    fn has_children(&self, index: usize) -> bool {
        self.items.iter().any(|item| item.parent == Some(index))
    }

    /// The entries in view, in order.
    fn visible(&self) -> Vec<usize> {
        (0..self.items.len()).filter(|&i| self.shown(i)).collect()
    }

    /// The rows the table reads: the visible entries, each with its depth and its parent's row, their cells in the
    /// order of `columns`.
    pub fn rows(&self, columns: &ColumnsState) -> Vec<TableRow> {
        let visible = self.visible();
        visible
            .iter()
            .map(|&index| {
                let item = &self.items[index];
                let parent = item
                    .parent
                    .and_then(|parent| visible.iter().position(|&shown| shown == parent))
                    .map_or(-1, |row| row as i32);
                TableRow {
                    cells: columns.cells(|id| cell(item, id)),
                    selected: false,
                    depth: self.depth(index),
                    parent,
                    expandable: item.folder && self.has_children(index),
                    expanded: item.open,
                    kind: if item.folder {
                        TableEntryKind::Folder
                    } else {
                        TableEntryKind::File
                    },
                    swatch: Color::default(),
                    state: item.state,
                    progress: item.progress,
                    after: SharedString::default(),
                    badges: ModelRc::new(VecModel::from(item.badges.clone())),
                }
            })
            .collect()
    }

    /// Does what the table asks for the row `row` in view: a folder opens, closes, or opens everything under it.
    pub fn apply(&mut self, row: usize, action: TableTreeAction) {
        let Some(&index) = self.visible().get(row) else {
            return;
        };
        match action {
            TableTreeAction::Expand => self.items[index].open = true,
            TableTreeAction::Collapse => self.items[index].open = false,
            TableTreeAction::ExpandAll => self.open_under(index),
        }
    }

    fn open_under(&mut self, index: usize) {
        self.items[index].open = true;
        let children: Vec<usize> = (0..self.items.len())
            .filter(|&child| self.items[child].parent == Some(index))
            .collect();
        for child in children {
            if self.items[child].folder {
                self.open_under(child);
            }
        }
    }
}

/// The cell of column `id`: the name, the size with its unit in its slot (§ 4.1), faint on a pending row as it is not
/// counted yet; the sample has no other values, so the other columns are empty.
fn cell(item: &Item, id: &str) -> TableCell {
    match id {
        COLUMN_NAME => TableCell {
            text: SharedString::from(item.name),
            tone: InkTone::Normal,
            tooltip: SharedString::from(item.tooltip),
            unit: SharedString::default(),
            share: 0.0,
            actions: ModelRc::default(),
        },
        COLUMN_SIZE => TableCell {
            text: SharedString::from(item.size),
            tone: if item.state == TableRowState::Pending {
                InkTone::Faint
            } else {
                InkTone::Normal
            },
            tooltip: SharedString::default(),
            unit: SharedString::from(item.unit),
            share: 0.0,
            actions: ModelRc::default(),
        },
        _ => TableCell::default(),
    }
}
