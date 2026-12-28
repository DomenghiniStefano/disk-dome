//! Explore's one selection (`docs/screens.md` § 6.1): the entries selected in the table and the map alike, kept by entry
//! so it survives a folder opened, a sort or a redraw, and the table's gestures on it. The map's own gestures are
//! `map_view::MapView`'s; `crate::explore` keeps the two in step and shows the result.

use slint::{ModelRc, VecModel};

use crate::explore::Explore;
use crate::explore_tree::TreeRows;
use crate::generated::{ExploreApi, TableGesture};
use crate::map_view::EMPTY_RECT;

/// What the table's gestures read of a list of rows: which entry a row shows, which row shows an entry, and the entries
/// of a row's level (Ctrl+A). The Tree's rows are one (`TreeRows`).
pub trait Entries {
    /// How many rows there are.
    fn count(&self) -> usize;
    fn entry(&self, row: usize) -> Option<u32>;
    fn row_of(&self, entry: u32) -> Option<usize>;
    fn level_entries(&self, row: usize) -> Vec<u32>;
}

impl Entries for TreeRows {
    fn count(&self) -> usize {
        self.len()
    }

    fn entry(&self, row: usize) -> Option<u32> {
        TreeRows::entry(self, row)
    }

    fn row_of(&self, entry: u32) -> Option<usize> {
        TreeRows::row_of(self, entry)
    }

    fn level_entries(&self, row: usize) -> Vec<u32> {
        TreeRows::level_entries(self, row)
    }
}

/// The selected entries, sorted, and the one a Shift gesture extends from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    selected: Vec<u32>,
    anchor: Option<u32>,
}

impl Selection {
    /// The selected entries, sorted.
    pub fn entries(&self) -> &[u32] {
        &self.selected
    }

    pub fn contains(&self, entry: u32) -> bool {
        self.selected.binary_search(&entry).is_ok()
    }

    /// Selects `entries` instead; the anchor stays.
    pub fn set(&mut self, mut entries: Vec<u32>) {
        entries.sort_unstable();
        entries.dedup();
        self.selected = entries;
    }

    /// Keeps only the entries, and the anchor, `keep` says yes to (those still in the tree after an edit).
    pub fn retain(&mut self, keep: impl Fn(u32) -> bool) {
        self.selected.retain(|&entry| keep(entry));
        self.anchor = self.anchor.filter(|&entry| keep(entry));
    }

    /// § 6.1 in the table, on the entry of `row` among `rows`: a click selects one row, Ctrl+click adds or removes it,
    /// Shift+click selects from the anchor, Ctrl+Shift+click adds that range, Ctrl+A the rows of the cursor's folder,
    /// Esc clears.
    pub fn apply(&mut self, gesture: TableGesture, row: i32, rows: &impl Entries) {
        let row = usize::try_from(row).ok().filter(|&row| row < rows.count());
        let entry = row.and_then(|row| rows.entry(row));
        match (gesture, row, entry) {
            (TableGesture::Clear, _, _) => {
                self.selected.clear();
                self.anchor = None;
            }
            (TableGesture::All | TableGesture::Level, Some(row), _) => {
                self.set(rows.level_entries(row));
            }
            (TableGesture::Only, _, Some(entry)) => {
                self.selected = vec![entry];
                self.anchor = Some(entry);
            }
            (TableGesture::Toggle, _, Some(entry)) => {
                match self.selected.binary_search(&entry) {
                    Ok(at) => {
                        self.selected.remove(at);
                    }
                    Err(at) => self.selected.insert(at, entry),
                }
                self.anchor = Some(entry);
            }
            (TableGesture::Extend | TableGesture::ExtendAdd, Some(row), Some(entry)) => {
                let from = self
                    .anchor
                    .and_then(|anchor| rows.row_of(anchor))
                    .unwrap_or(row);
                let mut range = entries_between(rows, from, row);
                if gesture == TableGesture::ExtendAdd {
                    range.extend_from_slice(&self.selected);
                }
                self.set(range);
                if self.anchor.is_none() {
                    self.anchor = Some(entry);
                }
            }
            (
                TableGesture::All
                | TableGesture::Level
                | TableGesture::Only
                | TableGesture::Toggle
                | TableGesture::Extend
                | TableGesture::ExtendAdd,
                _,
                _,
            ) => {}
        }
    }
}

/// The entries of the rows from `from` to `to`, both in.
fn entries_between(rows: &impl Entries, from: usize, to: usize) -> Vec<u32> {
    (from.min(to)..=from.max(to))
        .filter_map(|row| rows.entry(row))
        .collect()
}

/// The one selection, in the table's flag and count and in the map's outlines and cursor.
pub(crate) fn show(api: &ExploreApi<'_>, explore: &Explore) {
    let selected = explore.selection.entries();
    api.set_has_selection(!selected.is_empty());
    api.set_selected_count(dome_ui::to_int(selected.len()));
    api.set_map_selected_rects(ModelRc::new(VecModel::from(explore.map.selected_rects())));
    api.set_map_cursor_rect(explore.map.cursor_rect().unwrap_or(EMPTY_RECT));
}
