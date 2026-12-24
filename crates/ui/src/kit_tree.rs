//! The Kit's sample tree of the Table (`crates/dome-ui/ui/components/table/table.slint`, `docs/slint.md` › The Kit): a
//! few folders and files, with the states the tree shows (a pending row, an ancestor kept for a search, the badges),
//! and the special entries (links, online-only files, a hard link, an unreadable folder). Fake data, built in Rust like
//! `kit_table`: the flat rows the table reads, and what the tree does when the table asks to open or close a folder.

use slint::{Color, ModelRc, SharedString, VecModel};

use crate::generated::{
    InkTone, TableBadge, TableCell, TableEntryKind, TableRow, TableRowState, TableTreeAction,
};
use crate::table_columns::{COLUMN_NAME, COLUMN_SIZE, ColumnsState};

/// What a special entry shows in place of a size it does not count (§ 4.9: `—`).
const NOT_COUNTED: &str = "—";

/// One entry of the sample: its parent by index, its kind and state, and what it shows after the name.
struct Item {
    name: &'static str,
    size: &'static str,
    unit: &'static str,
    /// `faint` for a size shown but not counted (§ 4.1).
    size_tone: InkTone,
    parent: Option<usize>,
    kind: TableEntryKind,
    open: bool,
    state: TableRowState,
    progress: f32,
    tooltip: &'static str,
    after: &'static str,
    badges: Vec<TableBadge>,
}

impl Item {
    fn new(
        name: &'static str,
        size: &'static str,
        unit: &'static str,
        parent: Option<usize>,
        kind: TableEntryKind,
    ) -> Self {
        Self {
            name,
            size,
            unit,
            size_tone: InkTone::Normal,
            parent,
            kind,
            open: false,
            state: TableRowState::Normal,
            progress: 0.0,
            tooltip: "",
            after: "",
            badges: Vec::new(),
        }
    }

    /// A folder whose children show.
    fn opened(self) -> Self {
        Self { open: true, ..self }
    }

    /// A size shown but not counted (§ 4.1).
    fn not_counted(self) -> Self {
        Self {
            size_tone: InkTone::Faint,
            ..self
        }
    }

    fn with_tooltip(self, tooltip: &'static str) -> Self {
        Self { tooltip, ..self }
    }
}

/// The sample tree, in the order the screen lists it: a child after its parent.
pub struct KitTree {
    items: Vec<Item>,
}

impl KitTree {
    pub fn sample() -> Self {
        use TableEntryKind::{File, Folder};
        let mut items = vec![
            Item::new("Projects", "4.20", "GB", None, Folder).opened(),
            Item::new("src", "310", "MB", Some(0), Folder),
            Item::new("main.rs", "12", "KB", Some(1), File),
            Item::new("target", "18.6", "GB", None, Folder),
            Item::new("debug", "18.6", "GB", Some(3), Folder),
            Item::new("build.bin", "1.40", "GB", None, File).not_counted(),
            Item::new("Windows", "24.0", "GB", None, Folder),
            Item::new("System32", "22.1", "GB", Some(6), Folder),
            Item::new("Pictures", "1.10", "GB", None, Folder).opened(),
            Item::new("holiday.jpg", "3.80", "MB", Some(8), File),
        ];
        items[3].badges = vec![TableBadge::Rebuildable];
        items[5].state = TableRowState::Pending;
        items[5].progress = 0.4;
        items[5].tooltip = "Deleting: 40%";
        items[6].badges = vec![TableBadge::System];
        items[8].state = TableRowState::Ancestor;
        Self { items }
    }

    /// The special entries of § 4.9, one of each, with their icons, what follows their name and their tooltips (the
    /// screen's words: the Kit's own English).
    pub fn special() -> Self {
        let mut items = vec![
            Item::new(
                "Documents",
                NOT_COUNTED,
                "",
                None,
                TableEntryKind::FolderLink,
            )
            .not_counted(),
            Item::new(
                "latest.log",
                NOT_COUNTED,
                "",
                None,
                TableEntryKind::FileLink,
            )
            .not_counted(),
            Item::new("movie.mkv", "7.82", "GB", None, TableEntryKind::OnlineFile)
                .not_counted()
                .with_tooltip("Online only: 7.82 GB on OneDrive, nothing on this drive"),
            Item::new("OneDrive", "3.40", "GB", None, TableEntryKind::Folder)
                .with_tooltip("Another 12.6 GB online only, not counted"),
            Item::new("report-copy.pdf", "2.40", "MB", None, TableEntryKind::File)
                .not_counted()
                .with_tooltip("Hard link: counted on C:\\Work\\report.pdf"),
            Item::new(
                "System Volume Information",
                NOT_COUNTED,
                "",
                None,
                TableEntryKind::UnreadableFolder,
            )
            .not_counted()
            .with_tooltip(
                "Access denied: we don't know how much it holds. Scan as administrator to read it",
            ),
        ];
        items[0].after = "→ C:\\Users\\Public\\Documents";
        items[1].after = "→ logs\\2026-12-23.log";
        items[3].badges = vec![TableBadge::OnlineContent];
        items[4].badges = vec![TableBadge::HardLink];
        items[5].badges = vec![TableBadge::Unreadable];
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
                    expandable: item.kind == TableEntryKind::Folder && self.has_children(index),
                    expanded: item.open,
                    kind: item.kind,
                    swatch: Color::default(),
                    state: item.state,
                    progress: item.progress,
                    after: SharedString::from(item.after),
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
            if self.items[child].kind == TableEntryKind::Folder {
                self.open_under(child);
            }
        }
    }
}

/// The cell of column `id`: the name with its tooltip, the size with its unit in its slot (§ 4.1) and its tone; the
/// sample has no other values, so the other columns are empty.
fn cell(item: &Item, id: &str) -> TableCell {
    match id {
        COLUMN_NAME => TableCell {
            text: SharedString::from(item.name),
            tone: InkTone::Normal,
            tooltip: SharedString::from(item.tooltip),
            ..TableCell::default()
        },
        COLUMN_SIZE => TableCell {
            text: SharedString::from(item.size),
            tone: item.size_tone,
            unit: SharedString::from(item.unit),
            ..TableCell::default()
        },
        _ => TableCell::default(),
    }
}
