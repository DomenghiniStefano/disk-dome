//! The table's selection (`crates/dome-ui/ui/components/table/table.slint`, § 6.1): Windows' rules for what a gesture
//! selects, written once ([`apply_gesture`]) over any selection ([`Picks`]) and any rows ([`Rows`]), and the selection
//! of row indices ([`TableSelection`]). It lives in Rust because a table may hold millions of rows: `TableSelection`
//! keeps them as sorted, disjoint ranges, so Shift+click over ten million rows is one range, not ten million entries.
//! An app whose rows move (a sort, a folder opened) keeps its own selection by item id under the same rules.
//!
//! Also what Slint cannot compute for the table, which has no loops (`TableNav`, wired by [`table_nav!`]): the next
//! column of row actions for the keys, where a column starts, a row's cells said and the part of a name a rename selects.

use std::ops::{Range, RangeInclusive};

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
    /// Ctrl+A in a tree: the rows of the cursor's level (§ 6.1), which only the rows know ([`Picks::level`]). A flat
    /// list is one level: every row, as `All`.
    Level,
    /// Esc: nothing; the anchor goes too.
    Clear,
}

/// The rows a table shows, as the gestures read them: the key a selection keeps for a row (the row itself, or an app's
/// item id that survives a sort) and the row that shows a key.
pub trait Rows {
    type Key: Copy;
    /// How many rows there are.
    fn count(&self) -> usize;
    fn key(&self, row: usize) -> Option<Self::Key>;
    fn row_of(&self, key: Self::Key) -> Option<usize>;
}

/// A selection over the keys of `R`, and the anchor of its Shift gestures: how it changes, [`apply_gesture`] decides
/// when.
pub trait Picks<R: Rows> {
    fn anchor(&self) -> Option<R::Key>;
    fn set_anchor(&mut self, anchor: Option<R::Key>);
    /// Nothing selected; the anchor is the caller's.
    fn clear(&mut self);
    /// Ctrl+A on `row` (`None`: no cursor): the keys of its level instead of what was selected.
    fn level(&mut self, rows: &R, row: Option<usize>);
    /// `key` only.
    fn only(&mut self, key: R::Key);
    /// `key` in if it was out, out if it was in.
    fn toggle(&mut self, key: R::Key);
    /// The keys of the rows `span`: instead of what was selected, or added to it.
    fn span(&mut self, rows: &R, span: RangeInclusive<usize>, add: bool);
}

/// § 6.1, the one rule of every table: a gesture made on `row` (`None`: no cursor) of `rows`. A plain click selects that
/// row and moves the anchor there, Ctrl+click flips it and moves the anchor, Shift+click selects from the anchor's row
/// (the row itself when the anchor has none) and Ctrl+Shift+click adds that span, the anchor set only where there was
/// none; Ctrl+A selects the cursor's level, the anchor kept; Esc clears both. A row outside the rows changes nothing
/// but Esc and Ctrl+A, which the rows may answer without a cursor ([`Picks::level`]).
pub fn apply_gesture<R: Rows, P: Picks<R>>(
    picks: &mut P,
    gesture: TableGesture,
    row: Option<usize>,
    rows: &R,
) {
    let row = row.filter(|&row| row < rows.count());
    let key = row.and_then(|row| rows.key(row));
    match (gesture, row, key) {
        (TableGesture::Clear, _, _) => {
            picks.clear();
            picks.set_anchor(None);
        }
        (TableGesture::All | TableGesture::Level, _, _) => picks.level(rows, row),
        (TableGesture::Only, _, Some(key)) => {
            picks.only(key);
            picks.set_anchor(Some(key));
        }
        (TableGesture::Toggle, _, Some(key)) => {
            picks.toggle(key);
            picks.set_anchor(Some(key));
        }
        (TableGesture::Extend | TableGesture::ExtendAdd, Some(row), Some(key)) => {
            let anchor = picks.anchor();
            let from = anchor.and_then(|anchor| rows.row_of(anchor)).unwrap_or(row);
            picks.span(
                rows,
                from.min(row)..=from.max(row),
                gesture == TableGesture::ExtendAdd,
            );
            if anchor.is_none() {
                picks.set_anchor(Some(key));
            }
        }
        (
            TableGesture::Only
            | TableGesture::Toggle
            | TableGesture::Extend
            | TableGesture::ExtendAdd,
            _,
            _,
        ) => {}
    }
}

/// A table of this many rows whose selection keeps the row indices themselves ([`TableSelection`]).
pub struct RowIndices(pub u32);

impl Rows for RowIndices {
    type Key = u32;

    fn count(&self) -> usize {
        usize::try_from(self.0).unwrap_or(usize::MAX)
    }

    fn key(&self, row: usize) -> Option<u32> {
        u32::try_from(row).ok().filter(|&row| row < self.0)
    }

    fn row_of(&self, key: u32) -> Option<usize> {
        usize::try_from(key).ok().filter(|_| key < self.0)
    }
}

/// The selected rows of one table and the anchor of its Shift gestures.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TableSelection {
    /// Sorted, disjoint and never touching: two ranges that meet are merged.
    ranges: Vec<Range<u32>>,
    anchor: Option<u32>,
}

impl Picks<RowIndices> for TableSelection {
    fn anchor(&self) -> Option<u32> {
        self.anchor
    }

    fn set_anchor(&mut self, anchor: Option<u32>) {
        self.anchor = anchor;
    }

    fn clear(&mut self) {
        self.ranges.clear();
    }

    /// A table of row indices is a flat list, one level: every row, with or without a cursor.
    fn level(&mut self, rows: &RowIndices, _row: Option<usize>) {
        self.ranges.clear();
        if rows.0 > 0 {
            self.ranges.push(0..rows.0);
        }
    }

    fn only(&mut self, key: u32) {
        self.replace(key..key + 1);
    }

    fn toggle(&mut self, key: u32) {
        if self.contains(key) {
            self.remove(key..key + 1);
        } else {
            self.add(key..key + 1);
        }
    }

    fn span(&mut self, _rows: &RowIndices, span: RangeInclusive<usize>, add: bool) {
        let (Ok(first), Ok(last)) = (u32::try_from(*span.start()), u32::try_from(*span.end()))
        else {
            return;
        };
        if add {
            self.add(first..last + 1);
        } else {
            self.replace(first..last + 1);
        }
    }
}

impl TableSelection {
    /// Applies a gesture made on `row` of a table of `count` rows ([`apply_gesture`]). A row outside the table changes
    /// nothing but `All`, `Level` and `Clear`.
    pub fn apply(&mut self, gesture: TableGesture, row: u32, count: u32) {
        apply_gesture(self, gesture, usize::try_from(row).ok(), &RowIndices(count));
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
/// from the app's generated code) to this module: the next actions column ([`next_marked`]), where a column starts
/// ([`crate::child_widths::total`]), a row's cells said ([`cells_said`]), the row the letters typed reach
/// ([`crate::menu::typeahead_over`], through [`crate::table_typeahead::IndexedRows`] when the rows come with their names'
/// index) and where a file's name ends before its extension ([`stem_end`]).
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
                // Where column `at` starts: the widths before it together.
                $crate::child_widths::total(&widths, $crate::to_count(at).min(widths.len()))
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
    use super::{TableGesture, TableSelection, cells_said, next_marked, stem_end};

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

    /// The Kit's table reports -1 (no cursor) as a row past the last: Ctrl+A still selects the flat list's one level.
    #[test]
    fn ctrl_a_without_a_cursor_selects_every_row() {
        let selection = after(&[(TableGesture::Level, u32::MAX)]);
        assert_eq!(pairs(&selection), [(0, COUNT)]);
        assert_eq!(selection.anchor(), None, "the anchor stays as it was");
    }

    /// A Shift gesture whose anchor is no longer a row (the table shrank; in Explore, a closed folder) spans the
    /// clicked row alone and keeps that anchor, so it counts again once its row is back.
    #[test]
    fn a_gone_anchor_is_kept() {
        let mut selection = TableSelection::default();
        selection.apply(TableGesture::Only, 50, COUNT);
        selection.apply(TableGesture::Extend, 5, 10);
        assert_eq!(pairs(&selection), [(5, 6)]);
        assert_eq!(selection.anchor(), Some(50));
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
