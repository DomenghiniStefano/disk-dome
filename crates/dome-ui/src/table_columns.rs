//! The table's columns (`crates/dome-ui/ui/components/table/table.slint`): which are shown, their order, their widths
//! and the rules that keep them. Pure Rust, so it is unit tested here; the app and the Kit keep one `TableColumns` and
//! give the table what `displayed` says. Name is always first and never hidden; the stretch column (the last shown
//! elastic one) takes the room left.

/// What Shift+← and Shift+→ add or take from a column (`crates/dome-ui/ui/components/table/table.slint`, keyboard).
pub const KEY_STEP: f32 = 8.0;

/// One column: its identity, its own minimum width and its width as the user left it, and whether it is shown. What
/// the column holds (its kind) is the table's `TableColumnKind`, kept by the screen with the title.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub id: &'static str,
    /// The narrowest the column goes when its kind's minimum (the table's) is not right for it; 0 for the kind's. An
    /// elastic column always has one (`Column::elastic`): it is the least room it keeps.
    pub min_width: f32,
    pub default_width: f32,
    pub default_shown: bool,
    /// The width the user set (never below `min_width`); the stretch column ignores it and takes the room left.
    pub width: f32,
    pub shown: bool,
    /// Whether it may take the room the others leave. Private, so only `Column::elastic` sets it, with its minimum: the
    /// table cannot know its kind's, and without one the stretch column would shrink to nothing.
    elastic: bool,
}

impl Column {
    /// A column of the width the user sets.
    pub fn new(id: &'static str, default_width: f32, default_shown: bool) -> Self {
        Self {
            id,
            min_width: 0.0,
            default_width,
            default_shown,
            width: default_width,
            shown: default_shown,
            elastic: false,
        }
    }

    /// A column that takes the room the others leave when it is the last shown elastic one (Name in the Tree, Folder
    /// in the File list and Name when Folder is hidden), never narrower than `min_width`.
    pub fn elastic(
        id: &'static str,
        default_width: f32,
        min_width: f32,
        default_shown: bool,
    ) -> Self {
        Self {
            elastic: true,
            ..Self::new(id, default_width, default_shown).with_min(min_width)
        }
    }

    /// The same column with its own minimum width.
    pub fn with_min(self, min_width: f32) -> Self {
        Self { min_width, ..self }
    }
}

/// The columns of one table, in display order (hidden ones keep their place), with the defaults «Restore» returns to.
#[derive(Clone, Debug, PartialEq)]
pub struct TableColumns {
    columns: Vec<Column>,
    defaults: Vec<Column>,
}

impl TableColumns {
    /// `columns` in their default order; the first one is the Name.
    pub fn new(columns: Vec<Column>) -> Self {
        Self {
            defaults: columns.clone(),
            columns,
        }
    }

    /// Every column in display order, shown or not: what the Columns… menu lists.
    pub fn all(&self) -> &[Column] {
        &self.columns
    }

    /// The shown columns in display order.
    pub fn visible(&self) -> impl Iterator<Item = &Column> {
        self.columns.iter().filter(|column| column.shown)
    }

    /// The id of the stretch column: the last shown elastic one, if any.
    pub fn stretch_id(&self) -> Option<&'static str> {
        self.columns
            .iter()
            .rev()
            .find(|column| column.shown && column.elastic)
            .map(|column| column.id)
    }

    /// The width each shown column is drawn at, in order, when the table has `room` for them. The stretch column
    /// takes what the others leave and shrinks to its minimum before the table scrolls sideways.
    pub fn displayed(&self, room: f32) -> Vec<(&'static str, f32)> {
        let stretch = self.stretch_id();
        let others: f32 = self
            .visible()
            .filter(|column| Some(column.id) != stretch)
            .map(|column| column.width)
            .sum();
        self.visible()
            .map(|column| {
                let width = if Some(column.id) == stretch {
                    (room - others).max(column.min_width)
                } else {
                    column.width
                };
                (column.id, width)
            })
            .collect()
    }

    /// A row's cells as the table draws them: one per shown column, in display order, `cell` giving a column's cell
    /// by its id. The table draws the cells by position (`crates/dome-ui/ui/components/table/table.slint`), so every
    /// model builds its rows through this and a moved or hidden column takes its cells with it.
    pub fn shown_cells<T>(&self, cell: impl FnMut(&'static str) -> T) -> Vec<T> {
        self.visible().map(|column| column.id).map(cell).collect()
    }

    /// The width of every shown column together, at `room`.
    pub fn total_width(&self, room: f32) -> f32 {
        self.displayed(room).iter().map(|(_, width)| width).sum()
    }

    /// Sets the width the user chose for a column, never under its own minimum (the table keeps its kind's). An unknown
    /// id changes nothing.
    pub fn set_width(&mut self, id: &str, width: f32) {
        if let Some(column) = self.column_mut(id) {
            column.width = width.max(column.min_width);
        }
    }

    /// Moves a shown column to `to`, a position among the shown ones. Name is pinned at 0: it never moves, and nothing
    /// lands before it. Hidden columns keep their places.
    pub fn move_to(&mut self, id: &str, to: usize) {
        let Some(from) = self.index_of(id) else {
            return;
        };
        if !self.columns[from].shown || self.is_pinned(from) {
            return;
        }
        let visible_count = self.visible().count();
        let to = to.clamp(1, visible_count.max(1));
        let column = self.columns.remove(from);
        // The index in the list without the column of the shown one at `to`, or just after the last shown one.
        let target = self
            .columns
            .iter()
            .enumerate()
            .filter(|(_, column)| column.shown)
            .nth(to)
            .map(|(index, _)| index)
            .unwrap_or_else(|| self.after_last_shown());
        self.columns.insert(target, column);
    }

    /// Shows a hidden column at the right end of the shown ones, or hides a shown one. Name cannot be hidden.
    pub fn toggle(&mut self, id: &str) {
        let Some(index) = self.index_of(id) else {
            return;
        };
        if self.is_pinned(index) {
            return;
        }
        if self.columns[index].shown {
            self.columns[index].shown = false;
        } else {
            let column = self.columns.remove(index);
            let at = self.after_last_shown();
            self.columns.insert(
                at,
                Column {
                    shown: true,
                    ..column
                },
            );
        }
    }

    /// «Restore the default columns»: order, shown columns and widths as they were.
    pub fn restore(&mut self) {
        self.columns = self.defaults.clone();
    }

    /// The position a dragged column lands at when its pointer is at `x`, in the content's coordinates (the Name starts
    /// at 0): before the first shown column whose middle lies right of `x`, never before the Name. In shown positions.
    pub fn drop_slot(&self, x: f32, room: f32) -> usize {
        let mut slot = 1;
        let mut left = 0.0;
        for (position, (_, width)) in self.displayed(room).into_iter().enumerate() {
            if position >= 1 && left + width / 2.0 < x {
                slot = position + 1;
            }
            left += width;
        }
        slot
    }

    /// Name is the first column of the list, and nothing is ever placed before it.
    fn is_pinned(&self, index: usize) -> bool {
        index == 0
    }

    fn index_of(&self, id: &str) -> Option<usize> {
        self.columns.iter().position(|column| column.id == id)
    }

    /// The column with this id, shown or not.
    pub fn column(&self, id: &str) -> Option<&Column> {
        self.columns.iter().find(|column| column.id == id)
    }

    fn column_mut(&mut self, id: &str) -> Option<&mut Column> {
        self.columns.iter_mut().find(|column| column.id == id)
    }

    /// The list index just after the last shown column (0 when none is shown).
    fn after_last_shown(&self) -> usize {
        self.columns
            .iter()
            .rposition(|column| column.shown)
            .map_or(0, |index| index + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::{Column, KEY_STEP, TableColumns};

    const NAME_TREE_MIN: f32 = 200.0;
    const COUNT_MIN: f32 = 48.0;
    const FOLDER_MIN: f32 = 160.0;
    const NAME_FILE_LIST_MIN: f32 = 160.0;

    /// The Tree's columns: Name (the rest), Size, Allocated, Files, Modified; Folders hidden. Only Name and the counts
    /// declare a minimum: the others take their kind's, which the table keeps.
    fn tree() -> TableColumns {
        TableColumns::new(vec![
            Column::elastic("name", 300.0, NAME_TREE_MIN, true),
            Column::new("size", 100.0, true),
            Column::new("allocated", 112.0, true),
            Column::new("files", 80.0, true).with_min(COUNT_MIN),
            Column::new("modified", 128.0, true),
            Column::new("folders", 72.0, false).with_min(COUNT_MIN),
        ])
    }

    /// The File list's columns: Name and Folder both elastic, Type at its kind's minimum.
    fn file_list() -> TableColumns {
        TableColumns::new(vec![
            Column::elastic("name", 300.0, NAME_FILE_LIST_MIN, true),
            Column::elastic("folder", 200.0, FOLDER_MIN, true),
            Column::new("type", 100.0, true),
        ])
    }

    fn shown_ids(columns: &TableColumns) -> Vec<&'static str> {
        columns.visible().map(|column| column.id).collect()
    }

    #[test]
    fn the_cells_follow_the_shown_columns_order() {
        let mut columns = tree();
        let cells = |columns: &TableColumns| columns.shown_cells(|id| format!("{id} cell"));
        assert_eq!(
            cells(&columns),
            [
                "name cell",
                "size cell",
                "allocated cell",
                "files cell",
                "modified cell"
            ],
            "one cell per shown column, none for the hidden Folders"
        );
        columns.move_to("files", 1);
        columns.toggle("allocated");
        columns.toggle("folders");
        assert_eq!(
            cells(&columns),
            [
                "name cell",
                "files cell",
                "size cell",
                "modified cell",
                "folders cell"
            ],
            "a moved column takes its cells, a hidden one drops them, a shown one adds them at the end"
        );
    }

    #[test]
    fn a_column_never_goes_under_its_own_minimum() {
        let mut columns = tree();
        columns.set_width("files", 1.0);
        assert_eq!(columns.all()[3].width, COUNT_MIN, "counts stop at 48");
        columns.set_width("name", 10.0);
        assert_eq!(
            columns.all()[0].width,
            NAME_TREE_MIN,
            "Name stops at 200 in the Tree"
        );
        columns.set_width("size", 150.0);
        assert_eq!(columns.all()[1].width, 150.0, "a wider width is kept");
        columns.set_width("size", 10.0);
        assert_eq!(
            columns.all()[1].width,
            10.0,
            "a column without its own minimum is left to its kind's, which the table keeps"
        );
    }

    #[test]
    fn name_stays_first_when_a_column_is_dragged_before_it() {
        let mut columns = tree();
        columns.move_to("size", 0);
        assert_eq!(shown_ids(&columns)[0], "name", "nothing lands before Name");
        columns.move_to("name", 2);
        assert_eq!(shown_ids(&columns)[0], "name", "Name does not move");
    }

    #[test]
    fn a_column_moves_to_the_slot_it_is_dropped_at() {
        let mut columns = tree();
        columns.move_to("modified", 1);
        assert_eq!(
            shown_ids(&columns),
            ["name", "modified", "size", "allocated", "files"]
        );
        columns.move_to("size", 4);
        assert_eq!(
            shown_ids(&columns),
            ["name", "modified", "allocated", "files", "size"]
        );
    }

    #[test]
    fn a_shown_column_is_added_at_the_right_end_and_a_hidden_one_is_kept() {
        let mut columns = tree();
        columns.toggle("folders");
        assert_eq!(
            shown_ids(&columns),
            ["name", "size", "allocated", "files", "modified", "folders"],
            "a column shown again goes to the right end"
        );
        columns.toggle("size");
        assert!(!columns.all()[1].shown, "a shown column is hidden");
        assert_eq!(columns.all().len(), 6, "hidden columns stay in the list");
    }

    #[test]
    fn name_cannot_be_hidden() {
        let mut columns = tree();
        columns.toggle("name");
        assert!(columns.all()[0].shown);
    }

    #[test]
    fn restore_gives_back_the_default_order_shown_and_widths() {
        let mut columns = tree();
        columns.move_to("modified", 1);
        columns.toggle("folders");
        columns.set_width("size", 150.0);
        columns.restore();
        assert_eq!(columns, tree());
    }

    #[test]
    fn the_stretch_column_takes_the_room_left_and_keeps_its_minimum() {
        let columns = tree();
        let widths = columns.displayed(900.0);
        assert_eq!(widths[0], ("name", 900.0 - (100.0 + 112.0 + 80.0 + 128.0)));
        let tight = columns.displayed(700.0);
        assert_eq!(
            tight[0].1, 280.0,
            "less room than the user's width: Name shrinks before the table scrolls"
        );
        let narrow = columns.displayed(300.0);
        assert_eq!(narrow[0].1, NAME_TREE_MIN, "and stops at its minimum");
        assert_eq!(
            narrow[1].1, 100.0,
            "the others keep their widths and the table scrolls"
        );
        assert_eq!(
            columns.total_width(300.0),
            NAME_TREE_MIN + 420.0,
            "the table scrolls only by what the minimum leaves out"
        );
    }

    #[test]
    fn the_elastic_folder_stops_at_its_minimum() {
        let mut columns = file_list();
        columns.set_width("folder", 10.0);
        assert_eq!(columns.all()[1].width, FOLDER_MIN, "Folder stops at 160");
        let narrow = columns.displayed(100.0);
        assert_eq!(narrow[1].1, FOLDER_MIN, "the elastic Folder stops at 160");
    }

    #[test]
    fn the_stretch_goes_to_the_last_shown_elastic_column() {
        let mut columns = file_list();
        assert_eq!(columns.stretch_id(), Some("folder"));
        columns.move_to("type", 1);
        assert_eq!(
            columns.stretch_id(),
            Some("folder"),
            "moved or not, Folder is the last elastic column"
        );
        columns.toggle("folder");
        assert_eq!(
            columns.stretch_id(),
            Some("name"),
            "Name takes the room when Folder is hidden"
        );
        let narrow = columns.displayed(0.0);
        assert_eq!(
            narrow[0],
            ("name", NAME_FILE_LIST_MIN),
            "and keeps its own minimum"
        );
        let fixed = TableColumns::new(vec![Column::new("name", 300.0, true)]);
        assert_eq!(fixed.stretch_id(), None, "no elastic column, no stretch");
    }

    #[test]
    fn a_drop_lands_before_the_first_column_whose_middle_is_right_of_the_pointer() {
        let columns = tree();
        // Name 900 wide at 900 room is the stretch: use a room that keeps Name at its own width.
        let room = 300.0 + 100.0 + 112.0 + 80.0 + 128.0;
        assert_eq!(
            columns.drop_slot(10.0, room),
            1,
            "left of Size's middle: before Size"
        );
        assert_eq!(
            columns.drop_slot(300.0 + 50.0 + 1.0, room),
            2,
            "past Size's middle: before Allocated"
        );
        assert_eq!(
            columns.drop_slot(10_000.0, room),
            5,
            "past every column: at the end"
        );
    }

    #[test]
    fn a_key_step_is_eight_pixels() {
        assert_eq!(KEY_STEP, 8.0);
    }
}
