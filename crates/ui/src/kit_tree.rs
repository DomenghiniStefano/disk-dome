//! The Kit's sample tree of the Table (`crates/dome-ui/ui/components/table/table.slint`, `docs/slint.md` › The Kit): a
//! few folders and files, with the states the tree shows (a pending row, an ancestor kept for a search, a cut row, a
//! row included in a selected folder, the badges), and the special entries (links, online-only files, a hard link, an
//! unreadable folder). Fake data, built in Rust like `kit_table`: the flat rows the table reads, and what the tree does
//! when the table asks to open or close a folder.
//! The walk itself (`FakeTree`) is shared with the tree's off-screen test, which builds its own small sample.

use slint::{ModelRc, SharedString, VecModel};

use crate::generated::{
    InkTone, TableBadge, TableCell, TableEntryKind, TableRow, TableRowState, TableTreeAction,
};
use crate::kit_table::flat_row;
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

impl TreeEntry for Item {
    fn parent(&self) -> Option<usize> {
        self.parent
    }
    fn folder(&self) -> bool {
        self.kind == TableEntryKind::Folder
    }
    fn open(&self) -> bool {
        self.open
    }
    fn set_open(&mut self, open: bool) {
        self.open = open;
    }
}

/// The sample tree, in the order the screen lists it: a child after its parent.
pub struct KitTree {
    tree: FakeTree<Item>,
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
        items[1].state = TableRowState::Cut;
        items[9].state = TableRowState::Included;
        items[9].tooltip = "Already included in «Pictures»: counted once";
        Self {
            tree: FakeTree { entries: items },
        }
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
        Self {
            tree: FakeTree { entries: items },
        }
    }

    /// The rows the table reads: the visible entries, each with its depth and its parent's row, their cells in the
    /// order of `columns`.
    pub fn rows(&self, columns: &ColumnsState) -> Vec<TableRow> {
        self.tree.rows(|item| TableRow {
            kind: item.kind,
            state: item.state,
            progress: item.progress,
            after: SharedString::from(item.after),
            badges: ModelRc::new(VecModel::from(item.badges.clone())),
            ..flat_row(columns.cells(|id| cell(item, id)), false)
        })
    }

    /// Does what the table asks for the row `row` in view: a folder opens, closes, or opens everything under it.
    pub fn apply(&mut self, row: usize, action: TableTreeAction) {
        self.tree.apply(row, action);
    }
}

/// One entry of a fake tree: its parent by index, whether it is a folder, and whether it is open.
pub trait TreeEntry {
    fn parent(&self) -> Option<usize>;
    fn folder(&self) -> bool;
    fn open(&self) -> bool;
    fn set_open(&mut self, open: bool);
}

/// A fake tree's entries in the order the screen lists them (a child after its parent, depth first), with what a
/// screen's tree does: the rows in view, and a folder opened, closed or opened whole when the table asks.
pub struct FakeTree<T> {
    pub entries: Vec<T>,
}

impl<T: TreeEntry> FakeTree<T> {
    fn shown(&self, index: usize) -> bool {
        match self.entries[index].parent() {
            None => true,
            Some(parent) => self.entries[parent].open() && self.shown(parent),
        }
    }

    fn depth(&self, index: usize) -> i32 {
        match self.entries[index].parent() {
            None => 0,
            Some(parent) => 1 + self.depth(parent),
        }
    }

    fn has_children(&self, index: usize) -> bool {
        self.entries
            .iter()
            .any(|entry| entry.parent() == Some(index))
    }

    /// The entries in view, in order.
    pub fn visible(&self) -> Vec<usize> {
        (0..self.entries.len())
            .filter(|&index| self.shown(index))
            .collect()
    }

    /// The rows the table reads: `row` gives each visible entry's own row, the tree sets where it stands (its depth,
    /// its parent's row, whether it opens and is open).
    pub fn rows(&self, row: impl Fn(&T) -> TableRow) -> Vec<TableRow> {
        let visible = self.visible();
        visible
            .iter()
            .map(|&index| {
                let entry = &self.entries[index];
                let parent = entry
                    .parent()
                    .and_then(|parent| visible.iter().position(|&shown| shown == parent))
                    .map_or(-1, |row| row as i32);
                TableRow {
                    depth: self.depth(index),
                    parent,
                    expandable: entry.folder() && self.has_children(index),
                    expanded: entry.open(),
                    ..row(entry)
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
            TableTreeAction::Expand => self.entries[index].set_open(true),
            TableTreeAction::Collapse => self.entries[index].set_open(false),
            TableTreeAction::ExpandAll => self.open_under(index),
        }
    }

    /// Opens `index` and every folder under it.
    fn open_under(&mut self, index: usize) {
        self.entries[index].set_open(true);
        let children: Vec<usize> = (0..self.entries.len())
            .filter(|&child| self.entries[child].parent() == Some(index))
            .collect();
        for child in children {
            if self.entries[child].folder() {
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
