//! The table's columns (`docs/design-system.md` § 5.10): which are shown, their order, their widths and the rules that
//! keep them. Pure Rust, so it is unit tested here; the app and the Kit keep one `TableColumns` and give the table what
//! `displayed` says. Name is always first and never hidden; the stretch column takes the room left.

/// The minimum width of a number column (§ 5.10: numbers 72).
pub const NUMBER_MIN: f32 = 72.0;
/// The minimum width of a count column (§ 5.10: counts 48).
pub const COUNT_MIN: f32 = 48.0;
/// The minimum width of a date column (§ 5.10: dates 88).
pub const DATE_MIN: f32 = 88.0;
/// The minimum width of a text column (§ 5.10: Type and Owner 72).
pub const TEXT_MIN: f32 = 72.0;
/// The minimum width of the Folder column (§ 5.10: 160).
pub const FOLDER_MIN: f32 = 160.0;
/// What Shift+← and Shift+→ add or take from a column (§ 5.10, keyboard).
pub const KEY_STEP: f32 = 8.0;

/// What a column holds, which sets its minimum width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnKind {
    /// The name: 200 in the Tree, 160 in the File list (the caller says which).
    Name,
    Number,
    Count,
    Date,
    Text,
    /// The folder of a file in the File list.
    Folder,
}

impl ColumnKind {
    /// The narrowest a column of this kind goes. `name_min` is the Name column's own minimum (200 or 160).
    pub fn min_width(self, name_min: f32) -> f32 {
        match self {
            Self::Name => name_min,
            Self::Number => NUMBER_MIN,
            Self::Count => COUNT_MIN,
            Self::Date => DATE_MIN,
            Self::Text => TEXT_MIN,
            Self::Folder => FOLDER_MIN,
        }
    }
}

/// One column: its identity, its kind and its width as the user left it, and whether it is shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub id: &'static str,
    pub kind: ColumnKind,
    pub default_width: f32,
    pub default_shown: bool,
    /// The width the user set (never below the minimum); the stretch column ignores it and takes the room left.
    pub width: f32,
    pub shown: bool,
}

impl Column {
    pub fn new(
        id: &'static str,
        kind: ColumnKind,
        default_width: f32,
        default_shown: bool,
    ) -> Self {
        Self {
            id,
            kind,
            default_width,
            default_shown,
            width: default_width,
            shown: default_shown,
        }
    }
}

/// The columns of one table, in display order (hidden ones keep their place), with the defaults «Restore» returns to.
#[derive(Clone, Debug, PartialEq)]
pub struct TableColumns {
    columns: Vec<Column>,
    defaults: Vec<Column>,
    name_min: f32,
    /// The columns that take the room left, first shown one wins: `["folder", "name"]` in the File list.
    stretch: Vec<&'static str>,
}

impl TableColumns {
    /// `columns` in their default order; the first one is the Name. `name_min` is its minimum width.
    pub fn new(columns: Vec<Column>, name_min: f32, stretch: Vec<&'static str>) -> Self {
        Self {
            defaults: columns.clone(),
            columns,
            name_min,
            stretch,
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

    /// The id of the stretch column: the first shown one of the preference list, if any.
    pub fn stretch_id(&self) -> Option<&'static str> {
        self.stretch
            .iter()
            .copied()
            .find(|&id| self.visible().any(|column| column.id == id))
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
                    (room - others).max(self.min_of(column))
                } else {
                    column.width
                };
                (column.id, width)
            })
            .collect()
    }

    /// The width of every shown column together, at `room`.
    pub fn total_width(&self, room: f32) -> f32 {
        self.displayed(room).iter().map(|(_, width)| width).sum()
    }

    /// Sets the width the user chose for a column, never under its minimum. An unknown id changes nothing.
    pub fn set_width(&mut self, id: &str, width: f32) {
        let minimum = self.column(id).map(|column| self.min_of(column));
        if let (Some(minimum), Some(column)) = (minimum, self.column_mut(id)) {
            column.width = width.max(minimum);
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

    fn min_of(&self, column: &Column) -> f32 {
        column.kind.min_width(self.name_min)
    }

    /// Name is the first column of the list, and nothing is ever placed before it.
    fn is_pinned(&self, index: usize) -> bool {
        index == 0
    }

    fn index_of(&self, id: &str) -> Option<usize> {
        self.columns.iter().position(|column| column.id == id)
    }

    fn column(&self, id: &str) -> Option<&Column> {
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
    use super::{
        COUNT_MIN, Column, ColumnKind, DATE_MIN, FOLDER_MIN, KEY_STEP, NUMBER_MIN, TableColumns,
    };

    const NAME_TREE_MIN: f32 = 200.0;
    const FILE_LIST_NAME_MIN: f32 = 160.0;

    /// The Tree's columns: Name (the rest), Size, Allocated, Files, Modified; Folders hidden.
    fn tree() -> TableColumns {
        TableColumns::new(
            vec![
                Column::new("name", ColumnKind::Name, 300.0, true),
                Column::new("size", ColumnKind::Number, 100.0, true),
                Column::new("allocated", ColumnKind::Number, 112.0, true),
                Column::new("files", ColumnKind::Count, 80.0, true),
                Column::new("modified", ColumnKind::Date, 128.0, true),
                Column::new("folders", ColumnKind::Count, 72.0, false),
            ],
            NAME_TREE_MIN,
            vec!["name"],
        )
    }

    fn shown_ids(columns: &TableColumns) -> Vec<&'static str> {
        columns.visible().map(|column| column.id).collect()
    }

    #[test]
    fn a_column_never_goes_under_its_minimum() {
        let mut columns = tree();
        columns.set_width("size", 10.0);
        assert_eq!(columns.all()[1].width, NUMBER_MIN, "numbers stop at 72");
        columns.set_width("files", 1.0);
        assert_eq!(columns.all()[3].width, COUNT_MIN, "counts stop at 48");
        columns.set_width("modified", 1.0);
        assert_eq!(columns.all()[4].width, DATE_MIN, "dates stop at 88");
        columns.set_width("name", 10.0);
        assert_eq!(
            columns.all()[0].width,
            NAME_TREE_MIN,
            "Name stops at 200 in the Tree"
        );
        columns.set_width("size", 150.0);
        assert_eq!(columns.all()[1].width, 150.0, "a wider width is kept");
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
    fn text_columns_have_their_own_minimums() {
        let mut columns = TableColumns::new(
            vec![
                Column::new("name", ColumnKind::Name, 300.0, true),
                Column::new("folder", ColumnKind::Folder, 200.0, true),
                Column::new("type", ColumnKind::Text, 100.0, true),
                Column::new("owner", ColumnKind::Text, 100.0, true),
            ],
            FILE_LIST_NAME_MIN,
            vec!["folder", "name"],
        );
        columns.set_width("folder", 10.0);
        columns.set_width("type", 10.0);
        columns.set_width("owner", 10.0);
        assert_eq!(columns.all()[1].width, FOLDER_MIN, "Folder stops at 160");
        assert_eq!(columns.all()[2].width, 72.0, "Type stops at 72");
        assert_eq!(columns.all()[3].width, 72.0, "Owner stops at 72");
        let narrow = columns.displayed(100.0);
        assert_eq!(narrow[1].1, FOLDER_MIN, "the elastic Folder stops at 160");
    }

    #[test]
    fn the_stretch_goes_to_the_first_shown_column_of_its_list() {
        let mut columns = TableColumns::new(
            vec![
                Column::new("name", ColumnKind::Name, 300.0, true),
                Column::new("folder", ColumnKind::Text, 200.0, true),
            ],
            160.0,
            vec!["folder", "name"],
        );
        assert_eq!(columns.stretch_id(), Some("folder"));
        columns.toggle("folder");
        assert_eq!(
            columns.stretch_id(),
            Some("name"),
            "Name takes the room when Folder is hidden"
        );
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
