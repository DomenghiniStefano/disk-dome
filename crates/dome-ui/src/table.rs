//! The table's selection (`crates/dome-ui/ui/components/table/table.slint`, § 6.1): which rows are selected and the
//! anchor a Shift gesture extends from. It lives in Rust because a table may hold millions of rows: the rows are kept
//! as sorted, disjoint ranges, so Shift+click over ten million rows is one range, not ten million entries. The rows
//! are the table's current row indices; an app whose rows move (a sort, a folder opened) maps its selection
//! through its own item ids and builds a new one.
//!
//! Also what Slint cannot compute for the table, which has no loops (`TableNav`, wired by [`table_nav!`]): the next
//! column of row actions for the keys, where a column starts, the Columns… menu joined from its two lists, a `path`
//! cell's text shortened in the middle and the part of a name a rename selects.

use std::ops::Range;

/// What a click or a key asks of the selection, as the table reports it (§ 6.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableGesture {
    /// A plain click: this row only, and the anchor moves here.
    Only,
    /// Ctrl+click or Ctrl+Space: the row flips in or out, and the anchor moves here.
    Toggle,
    /// Shift+click or Shift+arrow: from the anchor to this row, instead of what was selected.
    Extend,
    /// Ctrl+Shift+click: from the anchor to this row, added to what was selected (Windows' rule).
    ExtendAdd,
    /// Ctrl+A in a flat list: every row; the anchor stays.
    All,
    /// Ctrl+A in a tree: the rows of the cursor's level (§ 6.1). The selection alone cannot find them: the app, which
    /// knows its tree, answers with [`TableSelection::select_level`]. A flat list is one level, so `apply` selects
    /// every row, as `All`.
    Level,
    /// Esc: nothing; the anchor goes too.
    Clear,
}

/// The selected rows of one table and the anchor of its Shift gestures.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TableSelection {
    /// Sorted, disjoint and never touching: two ranges that meet are merged.
    ranges: Vec<Range<u32>>,
    anchor: Option<u32>,
}

impl TableSelection {
    /// Applies a gesture made on `row` of a table of `count` rows. A row outside the table changes nothing.
    pub fn apply(&mut self, gesture: TableGesture, row: u32, count: u32) {
        match gesture {
            TableGesture::Clear => {
                self.ranges.clear();
                self.anchor = None;
            }
            TableGesture::All | TableGesture::Level => {
                self.ranges.clear();
                if count > 0 {
                    self.ranges.push(0..count);
                }
            }
            TableGesture::Only
            | TableGesture::Toggle
            | TableGesture::Extend
            | TableGesture::ExtendAdd
                if row >= count => {}
            TableGesture::Only => {
                self.replace(row..row + 1);
                self.anchor = Some(row);
            }
            TableGesture::Toggle => {
                if self.contains(row) {
                    self.remove(row..row + 1);
                } else {
                    self.add(row..row + 1);
                }
                self.anchor = Some(row);
            }
            TableGesture::Extend => {
                let anchor = self.anchor_within(count).unwrap_or(row);
                self.replace(span(anchor, row));
                self.anchor = Some(anchor);
            }
            TableGesture::ExtendAdd => {
                let anchor = self.anchor_within(count).unwrap_or(row);
                self.add(span(anchor, row));
                self.anchor = Some(anchor);
            }
        }
    }

    /// Ctrl+A in a tree (`TableGesture::Level`, § 6.1): the rows that share `row`'s parent, instead of what was
    /// selected; the anchor stays. `parent_of` gives a row's parent, `None` at the top. The tree is a flat list where a
    /// folder's rows come right after it, so the level ends at the first row whose parent comes before the folder.
    pub fn select_level(&mut self, row: u32, count: u32, parent_of: impl Fn(u32) -> Option<u32>) {
        if row >= count {
            return;
        }
        let parent = parent_of(row);
        let first = parent.map_or(0, |folder| folder + 1);
        let past_level = |at: u32| match (parent, parent_of(at)) {
            (Some(folder), Some(up)) => up < folder,
            (Some(_), None) => true,
            (None, Some(_) | None) => false,
        };
        self.ranges.clear();
        for at in (first..count).take_while(|&at| !past_level(at)) {
            if parent_of(at) == parent {
                self.add(at..at + 1);
            }
        }
    }

    /// Whether `row` is selected.
    pub fn contains(&self, row: u32) -> bool {
        let after = self.ranges.partition_point(|range| range.end <= row);
        self.ranges
            .get(after)
            .is_some_and(|range| range.start <= row)
    }

    /// How many rows are selected.
    pub fn len(&self) -> u64 {
        self.ranges
            .iter()
            .map(|range| u64::from(range.end - range.start))
            .sum()
    }

    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    /// The row Shift gestures extend from, if any.
    pub fn anchor(&self) -> Option<u32> {
        self.anchor
    }

    /// The selected rows as sorted, disjoint ranges.
    pub fn ranges(&self) -> &[Range<u32>] {
        &self.ranges
    }

    /// The anchor if it is still a row of the table (the table may have shrunk since).
    fn anchor_within(&self, count: u32) -> Option<u32> {
        self.anchor.filter(|&anchor| anchor < count)
    }

    /// Adds `rows`, merging every range it overlaps or touches.
    fn add(&mut self, rows: Range<u32>) {
        let first = self.ranges.partition_point(|range| range.end < rows.start);
        let last = self.ranges.partition_point(|range| range.start <= rows.end);
        let merged = self.ranges[first..last].iter().fold(rows, |all, range| {
            all.start.min(range.start)..all.end.max(range.end)
        });
        self.ranges.splice(first..last, [merged]);
    }

    /// Makes `rows` the whole selection.
    fn replace(&mut self, rows: Range<u32>) {
        self.ranges.clear();
        self.ranges.push(rows);
    }

    /// Removes `rows`, cutting the ranges it overlaps: what they held on either side of `rows` stays.
    fn remove(&mut self, rows: Range<u32>) {
        let first = self.ranges.partition_point(|range| range.end <= rows.start);
        let last = self.ranges.partition_point(|range| range.start < rows.end);
        let overlapped = &self.ranges[first..last];
        let before = overlapped
            .first()
            .map(|range| range.start..rows.start)
            .filter(|kept| !kept.is_empty());
        let after = overlapped
            .last()
            .map(|range| rows.end..range.end)
            .filter(|kept| !kept.is_empty());
        let kept: Vec<Range<u32>> = before.into_iter().chain(after).collect();
        self.ranges.splice(first..last, kept);
    }
}

/// The rows from `a` to `b`, both included, in either order.
fn span(a: u32, b: u32) -> Range<u32> {
    a.min(b)..a.max(b) + 1
}

/// The next of `marked` from `from` going `step` (1 forward, anything else back), `from` itself left out; -1 for none.
/// The table's next `actions` column with an action in the cursor's row
/// (`crates/dome-ui/ui/components/table/table.slint`, `TableNav.actions-column`).
pub fn next_marked(marked: &[bool], from: i32, step: i32) -> i32 {
    let found = if step > 0 {
        let after = usize::try_from(from.saturating_add(1)).unwrap_or(0);
        marked
            .iter()
            .enumerate()
            .skip(after)
            .find(|(_, marked)| **marked)
    } else {
        let before = usize::try_from(from).unwrap_or(0).min(marked.len());
        marked[..before]
            .iter()
            .enumerate()
            .rev()
            .find(|(_, marked)| **marked)
    };
    found
        .and_then(|(at, _)| i32::try_from(at).ok())
        .unwrap_or(-1)
}

/// Where column `at` starts: the widths before it together (`TableNav.column-x`).
pub fn start_of(widths: &[f32], at: i32) -> f32 {
    let at = usize::try_from(at).unwrap_or(0).min(widths.len());
    widths[..at].iter().sum()
}

/// What a screen reader hears of a row after its name and kind (`TableNav.cells-said`): each cell as its column's
/// title, its text and its unit, «, » between them. A title is given only where the value means nothing alone («Files
/// 1204», as Explorer's details view says it); a size or a percent reads fine bare, so its title is empty. An empty cell
/// is left out.
pub fn cells_said<'a>(cells: impl IntoIterator<Item = (&'a str, &'a str, &'a str)>) -> String {
    cells
        .into_iter()
        .filter(|(_, text, _)| !text.is_empty())
        .map(|(title, text, unit)| {
            [title, text, unit]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Where a file's name ends before its extension, in bytes: what a rename selects (§ 6.5), as Explorer does
/// (`TableNav.stem-end`). A name with no dot, or whose only dot leads it (`.gitignore`), is all stem.
pub fn stem_end(name: &str) -> usize {
    match name.rfind('.') {
        Some(dot) if dot > 0 => dot,
        Some(_) | None => name.len(),
    }
}

/// Writes `pub fn install_table_nav(window)`, wiring the window's `TableNav` global (the table's columns and their kind,
/// from the app's generated code) to [`next_marked`] and [`start_of`], joins two lists of menu entries and shortens a
/// `path` cell's text in the middle ([`crate::elide::middle`]), says a row's cells ([`cells_said`]), finds a row by the
/// letters typed ([`crate::menu::typeahead_over`], through [`crate::table_typeahead::IndexedRows`] when the rows come
/// with their names' index) and where a file's name ends before its extension ([`stem_end`]).
///
/// ```ignore
/// use crate::generated::{TableColumnKind, TableNav};
/// dome_ui::table_nav!(TableNav, TableColumnKind);
/// ```
#[macro_export]
macro_rules! table_nav {
    ($nav:ident, $kind:ident) => {
        /// Wires the window's `TableNav` global to `dome_ui::table`.
        pub fn install_table_nav<'a, T>(window: &'a T)
        where
            T: slint::ComponentHandle,
            $nav<'a>: slint::Global<'a, T>,
        {
            let nav = window.global::<$nav>();
            nav.on_actions_column(|columns, cells, from, step| {
                let marked: Vec<bool> = slint::Model::iter(&columns)
                    .enumerate()
                    .map(|(at, column)| {
                        column.kind == $kind::Actions
                            && slint::Model::row_data(&cells, at)
                                .is_some_and(|cell| slint::Model::row_count(&cell.actions) > 0)
                    })
                    .collect();
                $crate::table::next_marked(&marked, from, step)
            });
            nav.on_column_x(|columns, at| {
                let widths: Vec<f32> = slint::Model::iter(&columns)
                    .map(|column| column.width)
                    .collect();
                $crate::table::start_of(&widths, at)
            });
            nav.on_joined(|first, second| {
                let entries: Vec<_> = slint::Model::iter(&first)
                    .chain(slint::Model::iter(&second))
                    .collect();
                slint::ModelRc::new(slint::VecModel::from(entries))
            });
            nav.on_middle_elided(|text, max_chars| {
                slint::SharedString::from($crate::elide::middle(
                    &text,
                    usize::try_from(max_chars).unwrap_or(0),
                ))
            });
            nav.on_cells_said(|columns, cells| {
                // A size and a percent read fine bare; any other value is said after its column's title.
                let parts: Vec<(
                    slint::SharedString,
                    slint::SharedString,
                    slint::SharedString,
                )> = slint::Model::iter(&columns)
                    .zip(slint::Model::iter(&cells))
                    .skip(1)
                    .filter(|(column, _)| column.kind != $kind::Actions)
                    .map(|(column, cell)| {
                        let title = if matches!(column.kind, $kind::Size | $kind::Percent) {
                            slint::SharedString::default()
                        } else {
                            column.title
                        };
                        (title, cell.text, cell.unit)
                    })
                    .collect();
                slint::SharedString::from($crate::table::cells_said(
                    parts
                        .iter()
                        .map(|(title, text, unit)| (title.as_str(), text.as_str(), unit.as_str())),
                ))
            });
            nav.on_stem_end(|name| $crate::to_int($crate::table::stem_end(&name)));
            nav.on_typeahead(|rows, from, typed| {
                // Rows handed with their names' index read only the names of the letter typed.
                if let Some(indexed) = $crate::table_typeahead::IndexedRows::of(&rows) {
                    return indexed.typeahead(from, &typed);
                }
                $crate::menu::typeahead_over(
                    slint::Model::row_count(&rows),
                    |k| i32::try_from(k).unwrap_or(-1),
                    from,
                    &typed,
                    |row| {
                        usize::try_from(row)
                            .ok()
                            .and_then(|row| slint::Model::row_data(&rows, row))
                            .and_then(|row| slint::Model::row_data(&row.cells, 0))
                            .map(|cell| cell.text.to_string())
                    },
                )
            });
        }
    };
}

#[cfg(test)]
mod tests {
    use super::{TableGesture, TableSelection, cells_said, next_marked, start_of, stem_end};

    #[test]
    fn a_rows_cells_are_said_with_their_units_and_empty_ones_left_out() {
        assert_eq!(
            cells_said([
                ("", "310", "GB"),
                ("Files", "", ""),
                ("", "46.4%", ""),
                ("", "12/03/2026", "")
            ]),
            "310 GB, 46.4%, 12/03/2026"
        );
        assert_eq!(cells_said(std::iter::empty()), "", "no cell, nothing");
    }

    /// Table 3 of the component QA, round 2: «1204», a date or «HS» mean nothing without their column, as Explorer's
    /// details view says them.
    #[test]
    fn a_cell_is_said_after_its_columns_title_when_it_has_one() {
        assert_eq!(
            cells_said([
                ("", "310", "GB"),
                ("Files", "1204", ""),
                ("Modified", "2026-03-03 02:02", ""),
                ("Attributes", "HS", "")
            ]),
            "310 GB, Files 1204, Modified 2026-03-03 02:02, Attributes HS"
        );
    }

    /// § 6.5: a rename selects the name without its extension, as Explorer.
    #[test]
    fn a_names_stem_ends_at_its_last_dot() {
        assert_eq!(stem_end("report.pdf"), 6);
        assert_eq!(
            stem_end("archive.tar.gz"),
            11,
            "only the last extension is left out"
        );
        assert_eq!(stem_end("README"), 6, "no dot: the whole name");
        assert_eq!(
            stem_end(".gitignore"),
            10,
            "a leading dot alone: the whole name"
        );
        assert_eq!(stem_end("perché.txt"), 7, "in bytes: «é» is two");
        assert_eq!(stem_end(""), 0);
    }

    #[test]
    fn the_next_marked_column_skips_the_others_both_ways() {
        let marked = [false, true, false, true, false];
        assert_eq!(next_marked(&marked, 0, 1), 1, "from the Name, the first");
        assert_eq!(next_marked(&marked, 1, 1), 3, "past the one it starts on");
        assert_eq!(next_marked(&marked, 3, 1), -1, "none after the last");
        assert_eq!(next_marked(&marked, 3, -1), 1, "back");
        assert_eq!(next_marked(&marked, 1, -1), -1, "none before the first");
        assert_eq!(
            next_marked(&marked, -1, 1),
            1,
            "from before the first column"
        );
        assert_eq!(next_marked(&marked, 9, -1), 3, "from past the last");
        assert_eq!(next_marked(&[], 0, 1), -1);
    }

    #[test]
    fn a_column_starts_after_the_widths_before_it() {
        let widths = [300.0, 100.0, 80.0];
        assert_eq!(start_of(&widths, 0), 0.0);
        assert_eq!(start_of(&widths, 2), 400.0);
        assert_eq!(start_of(&widths, 9), 480.0, "past the end: every width");
        assert_eq!(start_of(&widths, -1), 0.0);
    }

    const COUNT: u32 = 100;

    /// The selected ranges as (start, end) pairs, end excluded.
    fn pairs(selection: &TableSelection) -> Vec<(u32, u32)> {
        selection
            .ranges()
            .iter()
            .map(|range| (range.start, range.end))
            .collect()
    }

    fn after(gestures: &[(TableGesture, u32)]) -> TableSelection {
        let mut selection = TableSelection::default();
        for &(gesture, row) in gestures {
            selection.apply(gesture, row, COUNT);
        }
        selection
    }

    #[test]
    fn a_plain_click_selects_that_row_only() {
        let selection = after(&[(TableGesture::Only, 3), (TableGesture::Only, 7)]);
        assert_eq!(pairs(&selection), [(7, 8)]);
        assert_eq!(selection.anchor(), Some(7));
    }

    #[test]
    fn ctrl_click_adds_and_removes() {
        let selection = after(&[
            (TableGesture::Only, 3),
            (TableGesture::Toggle, 5),
            (TableGesture::Toggle, 4),
        ]);
        assert_eq!(pairs(&selection), [(3, 6)]);
        let selection = after(&[
            (TableGesture::Only, 3),
            (TableGesture::Extend, 9),
            (TableGesture::Toggle, 6),
        ]);
        assert_eq!(pairs(&selection), [(3, 6), (7, 10)]);
        assert_eq!(selection.len(), 6);
        assert!(!selection.contains(6));
        assert!(selection.contains(9));
    }

    #[test]
    fn shift_extends_from_the_anchor_in_either_direction() {
        let selection = after(&[(TableGesture::Only, 10), (TableGesture::Extend, 4)]);
        assert_eq!(pairs(&selection), [(4, 11)]);
        // A second Shift gesture starts from the same anchor and replaces the first range.
        let selection = after(&[
            (TableGesture::Only, 10),
            (TableGesture::Extend, 4),
            (TableGesture::Extend, 12),
        ]);
        assert_eq!(pairs(&selection), [(10, 13)]);
        assert_eq!(selection.anchor(), Some(10));
    }

    #[test]
    fn shift_without_an_anchor_selects_the_row() {
        let selection = after(&[(TableGesture::Extend, 6)]);
        assert_eq!(pairs(&selection), [(6, 7)]);
        assert_eq!(selection.anchor(), Some(6));
    }

    #[test]
    fn ctrl_shift_adds_the_range_to_the_selection() {
        let selection = after(&[
            (TableGesture::Only, 1),
            (TableGesture::Toggle, 20),
            (TableGesture::ExtendAdd, 24),
        ]);
        assert_eq!(pairs(&selection), [(1, 2), (20, 25)]);
    }

    #[test]
    fn ranges_that_touch_are_merged() {
        let selection = after(&[
            (TableGesture::Only, 2),
            (TableGesture::Toggle, 4),
            (TableGesture::Toggle, 3),
        ]);
        assert_eq!(pairs(&selection), [(2, 5)]);
    }

    #[test]
    fn toggling_the_middle_of_a_range_splits_it() {
        let selection = after(&[(TableGesture::All, 0), (TableGesture::Toggle, 50)]);
        assert_eq!(pairs(&selection), [(0, 50), (51, COUNT)]);
        assert_eq!(selection.len(), u64::from(COUNT) - 1);
    }

    #[test]
    fn all_and_clear() {
        let selection = after(&[(TableGesture::Only, 9), (TableGesture::All, 0)]);
        assert_eq!(pairs(&selection), [(0, COUNT)]);
        assert_eq!(selection.anchor(), Some(9));
        let selection = after(&[(TableGesture::All, 0), (TableGesture::Clear, 0)]);
        assert!(selection.is_empty());
        assert_eq!(selection.anchor(), None);
    }

    /// A tree as a flat list: 0 a, 1 a/x, 2 a/x/deep, 3 a/y, 4 b, 5 b/z, 6 c; each row's parent.
    const TREE: [Option<u32>; 7] = [None, Some(0), Some(1), Some(0), None, Some(4), None];

    fn level_of(row: u32) -> Vec<(u32, u32)> {
        let mut selection = after(&[(TableGesture::Only, 2)]);
        let count = u32::try_from(TREE.len()).unwrap_or(0);
        selection.select_level(row, count, |at| {
            usize::try_from(at)
                .ok()
                .and_then(|at| TREE.get(at).copied().flatten())
        });
        pairs(&selection)
    }

    /// § 6.1: Ctrl+A selects the items of the cursor's level, in a tree its siblings only, not the rows nested in
    /// them nor those of another folder.
    #[test]
    fn a_level_is_the_rows_sharing_a_parent() {
        assert_eq!(level_of(3), [(1, 2), (3, 4)], "a/x and a/y, not a/x/deep");
        assert_eq!(level_of(0), [(0, 1), (4, 5), (6, 7)], "the top: a, b, c");
        assert_eq!(level_of(5), [(5, 6)], "b's only child");
        assert_eq!(
            level_of(9),
            [(2, 3)],
            "a row outside the table changes nothing"
        );
    }

    #[test]
    fn a_row_outside_the_table_changes_nothing() {
        let selection = after(&[(TableGesture::Only, 2), (TableGesture::Only, COUNT)]);
        assert_eq!(pairs(&selection), [(2, 3)]);
    }

    #[test]
    fn millions_of_rows_stay_one_range() {
        let mut selection = TableSelection::default();
        let count = 14_000_000;
        selection.apply(TableGesture::Only, 3, count);
        selection.apply(TableGesture::Extend, count - 1, count);
        assert_eq!(pairs(&selection), [(3, count)]);
        assert_eq!(selection.len(), u64::from(count - 3));
    }
}
