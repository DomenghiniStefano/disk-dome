//! The table's selection (`docs/design-system.md` § 5.10, § 6.1): which rows are selected and the anchor a
//! Shift gesture extends from. It lives in Rust because a table may hold millions of rows: the rows are kept as
//! sorted, disjoint ranges, so Shift+click over ten million rows is one range, not ten million entries. The rows
//! are the table's current row indices; an app whose rows move (a sort, a folder opened) maps its selection
//! through its own item ids and builds a new one.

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
    /// Ctrl+A: every row; the anchor stays.
    All,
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
            TableGesture::All => {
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

#[cfg(test)]
mod tests {
    use super::{TableGesture, TableSelection};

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
