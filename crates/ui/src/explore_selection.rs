//! Explore's one selection (`docs/screens.md` § 6.1): the entries selected in the table and the map alike, kept by entry
//! so it survives a folder opened, a sort or a redraw, and the table's gestures on it; what § 6.1 counts of it (the
//! items with the nested ones counted once, their size, the system ones). The map's own gestures are
//! `map_view::MapView`'s; `crate::explore` keeps the two in step and shows the result, and tells the listener
//! `on_shown` gave (`crate::context_menu`: the bar, the status bar and the menus).

use std::cell::RefCell;
use std::ops::RangeInclusive;
use std::rc::Rc;

use diskdome_core::category::is_system_name;
use diskdome_core::protected::{SystemPlaces, is_protected, is_protected_at};
use diskdome_core::{NONE, SharedTree, Tree, attr};
use dome_ui::table::{Picks, Rows, TableGesture as Gesture, apply_gesture};
use slint::{ModelRc, VecModel};

use crate::explore::{Explore, ExploreWindow, explorer};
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

    /// § 6.1 in the table, on the entry of `row` among `rows`: the table's one rule (`dome_ui::table::apply_gesture`),
    /// kept by entry; Ctrl+A selects the entries of the cursor's level.
    pub fn apply(&mut self, gesture: TableGesture, row: i32, rows: &impl Entries) {
        apply_gesture(
            self,
            plain_gesture(gesture),
            usize::try_from(row).ok(),
            &ByEntry(rows),
        );
    }
}

/// [`Entries`] as the table's rule reads rows: a row's key is its entry.
struct ByEntry<'a, E: ?Sized>(&'a E);

impl<E: Entries + ?Sized> Rows for ByEntry<'_, E> {
    type Key = u32;

    fn count(&self) -> usize {
        self.0.count()
    }

    fn key(&self, row: usize) -> Option<u32> {
        self.0.entry(row)
    }

    fn row_of(&self, key: u32) -> Option<usize> {
        self.0.row_of(key)
    }
}

impl<'a, E: Entries + ?Sized> Picks<ByEntry<'a, E>> for Selection {
    fn anchor(&self) -> Option<u32> {
        self.anchor
    }

    fn set_anchor(&mut self, anchor: Option<u32>) {
        self.anchor = anchor;
    }

    fn clear(&mut self) {
        self.selected.clear();
    }

    /// With no cursor, nothing: the level is the cursor's folder.
    fn level(&mut self, rows: &ByEntry<'a, E>, row: Option<usize>) {
        if let Some(row) = row {
            self.set(rows.0.level_entries(row));
        }
    }

    fn only(&mut self, key: u32) {
        self.selected = vec![key];
    }

    fn toggle(&mut self, key: u32) {
        match self.selected.binary_search(&key) {
            Ok(at) => {
                self.selected.remove(at);
            }
            Err(at) => self.selected.insert(at, key),
        }
    }

    fn span(&mut self, rows: &ByEntry<'a, E>, span: RangeInclusive<usize>, add: bool) {
        let mut entries: Vec<u32> = span.filter_map(|row| rows.0.entry(row)).collect();
        if add {
            entries.extend_from_slice(&self.selected);
        }
        self.set(entries);
    }
}

/// The table's gesture as `dome_ui::table` names it.
pub fn plain_gesture(gesture: TableGesture) -> Gesture {
    match gesture {
        TableGesture::Only => Gesture::Only,
        TableGesture::Toggle => Gesture::Toggle,
        TableGesture::Extend => Gesture::Extend,
        TableGesture::ExtendAdd => Gesture::ExtendAdd,
        TableGesture::All => Gesture::All,
        TableGesture::Level => Gesture::Level,
        TableGesture::Clear => Gesture::Clear,
    }
}

/// A walk up the parents stops there, as `Tree::path`'s does: a tree whose parents loop is never walked for ever.
const DEEPEST: usize = 4096;

/// What § 6.1 counts of a selection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SelectionSummary {
    /// The items, a nested one counted once (with the folder that holds it).
    pub count: usize,
    /// Their size, each byte once.
    pub bytes: u64,
    /// The selected entries inside another selected one: «1 already included».
    pub included: usize,
    /// The items that are system items (§ 6.4).
    pub system: usize,
}

/// The entries of `entries` that no other one of them holds (§ 6.1: «totals and actions take the folder only»), in
/// the order given.
pub fn top_level(tree: &Tree, entries: &[u32]) -> Vec<u32> {
    let mut chosen = entries.to_vec();
    chosen.sort_unstable();
    chosen.dedup();
    entries
        .iter()
        .copied()
        .filter(|&entry| !held_by(tree, entry, &chosen))
        .collect()
}

/// Whether `entry` or a folder above it is among `sorted`: an item a file action works on, or inside one (§ 4.9 «pending»).
pub(crate) fn covered(tree: &Tree, entry: u32, sorted: &[u32]) -> bool {
    !sorted.is_empty() && (sorted.binary_search(&entry).is_ok() || held_by(tree, entry, sorted))
}

/// Whether a folder above `entry` is among `chosen` (sorted).
fn held_by(tree: &Tree, entry: u32, chosen: &[u32]) -> bool {
    let mut node = entry;
    for _ in 0..DEEPEST {
        let Some(&folder) = tree.parent.get(node as usize) else {
            return false;
        };
        if folder == node || folder == NONE {
            return false;
        }
        if chosen.binary_search(&folder).is_ok() {
            return true;
        }
        node = folder;
    }
    false
}

/// A system item (§ 6.4 point 3, rule 3): one of Windows' folders or inside one, what a drive's root holds for Windows
/// (`diskdome_core::protected`), an NTFS metafile or one of Windows' own files by its name, or what Windows hides as a
/// protected operating-system file (system and hidden at once). The one rule the selection bar's «1 system item» and
/// the delete's, rename's and move's second question follow, so they never disagree.
pub fn is_system(tree: &Tree, entry: u32, places: &SystemPlaces) -> bool {
    let attrs = tree.attrs.get(entry as usize).copied().unwrap_or(0);
    is_protected(tree, entry, places) || is_system_file(u32::from(attrs), tree.name(entry))
}

/// [`is_system`]'s rule for a place the tree does not hold (the item a move would replace): its `names` below the root
/// of `places`' scan and its Windows `attributes`.
pub fn is_system_at(names: &[&str], attributes: u32, places: &SystemPlaces) -> bool {
    let name = names.last().copied().unwrap_or_default();
    is_protected_at(names, places) || is_system_file(attributes, name)
}

/// The part of [`is_system`] a file tells by itself: its Windows attributes and its name.
fn is_system_file(attrs: u32, name: &str) -> bool {
    let protected = u32::from(attr::SYSTEM | attr::HIDDEN);
    attrs & protected == protected || is_system_name(name.as_bytes())
}

/// What § 6.1 counts of `entries`, `places` those of their scan: the bar's «2 items · 349 GB», «1 already included»,
/// «1 system item».
pub fn summary(tree: &Tree, entries: &[u32], places: &SystemPlaces) -> SelectionSummary {
    let mut chosen = entries.to_vec();
    chosen.sort_unstable();
    chosen.dedup();
    let items = top_level(tree, &chosen);
    SelectionSummary {
        count: items.len(),
        bytes: items.iter().map(|&entry| tree.size[entry as usize]).sum(),
        included: chosen.len() - items.len(),
        system: items
            .iter()
            .filter(|&&entry| is_system(tree, entry, places))
            .count(),
    }
}

/// The scan Explore shows and its selected entries in the order on screen: those with a row in the table's order, then
/// those without one (inside a closed folder, chosen in the map) by entry.
pub(crate) struct Shown {
    pub tree: SharedTree,
    pub entries: Vec<u32>,
}

/// [`Shown`] in a window of type `C`; none before a scan is shown. Never called while Explore's state is borrowed: the
/// listener of [`on_shown`] only schedules its work.
pub(crate) fn shown<C: ExploreWindow>() -> Option<Shown> {
    let explorer = explorer::<C>()?;
    let mut scans = explorer.scans.borrow_mut();
    let explore = scans.shown_mut()?;
    let mut entries = explore.selection.entries().to_vec();
    entries.sort_by_key(|&entry| (explore.rows.row_of(entry).unwrap_or(usize::MAX), entry));
    Some(Shown {
        tree: explore.map.drive.shared().clone(),
        entries,
    })
}

thread_local! {
    static ON_SHOWN: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
}

/// Calls `listener` each time Explore shows a selection (a change, another drive, Back), on this thread. It runs while
/// Explore's state is borrowed: it schedules its work and never reads Explore at once.
pub fn on_shown(listener: impl Fn() + 'static) {
    ON_SHOWN.set(Some(Rc::new(listener)));
}

/// Takes out of the selection, and out of the map's outlines, what a file action works on and what is inside it (§ 4.9:
/// a pending row is not selectable), whatever gesture or call selected it.
pub(crate) fn drop_pending(explore: &mut Explore) {
    if explore.pending.is_empty() {
        return;
    }
    {
        let tree = explore.rows.tree();
        let pending = &explore.pending;
        explore
            .selection
            .retain(|entry| !covered(&tree, entry, pending));
    }
    explore.map.selected = explore.selection.entries().to_vec();
}

/// The one selection, in the table's flag and count and in the map's outlines and cursor; then the listener hears it.
pub(crate) fn show(api: &ExploreApi<'_>, explore: &mut Explore) {
    drop_pending(explore);
    let selected = explore.selection.entries();
    api.set_has_selection(!selected.is_empty());
    api.set_selected_count(dome_ui::to_int(selected.len()));
    api.set_map_selected_rects(ModelRc::new(VecModel::from(explore.map.selected_rects())));
    api.set_map_cursor_rect(explore.map.cursor_rect().unwrap_or(EMPTY_RECT));
    if let Some(listener) = ON_SHOWN.with_borrow(Clone::clone) {
        listener();
    }
}

#[cfg(test)]
mod tests {
    use diskdome_core::attr;
    use diskdome_core::protected::SystemPlaces;

    use super::{SelectionSummary, is_system, is_system_at, summary, top_level};
    use crate::test_tree::{add, empty};

    /// § 6.4 point 3, rule 3: the selection bar counts as system items what the delete asks twice about, Windows'
    /// folders and what a drive's root holds for Windows included, not only the files told by their name or attributes;
    /// a place the tree does not hold follows the same rule.
    #[test]
    fn the_bar_counts_every_item_the_delete_asks_twice_about() {
        let mut tree = empty();
        let root = add(&mut tree, "C:\\", 0, 0, true);
        let windows = add(&mut tree, "Windows", root, 0, true);
        let system32 = add(&mut tree, "System32", windows, 0, true);
        let program_files = add(&mut tree, "Program Files", root, 0, true);
        let recovery = add(&mut tree, "Recovery", root, 0, true);
        let users = add(&mut tree, "Users", root, 0, true);
        let notes = add(&mut tree, "notes.txt", users, 10, false);
        tree.finish(root);
        let places = SystemPlaces::new("C:\\", &["C:\\Windows".into(), "C:\\Program Files".into()]);

        let picked = summary(&tree, &[system32, program_files, recovery, users], &places);
        assert_eq!(picked.system, 3, "all but Users are Windows'");
        let places_and_entries: [(&[&str], u32); 5] = [
            (&["Windows", "System32"], system32),
            (&["Program Files"], program_files),
            (&["Recovery"], recovery),
            (&["Users"], users),
            (&["Users", "notes.txt"], notes),
        ];
        for (names, entry) in places_and_entries {
            assert_eq!(
                is_system_at(names, 0, &places),
                is_system(&tree, entry, &places),
                "{names:?}: one rule for a place and an entry"
            );
        }
    }

    /// § 6.1 «nested items are counted once»: a folder and a file inside it are one item of the folder's size; the
    /// system files beside them (by name, by Windows' protected attributes) are system items.
    #[test]
    fn a_nested_item_is_counted_once_with_its_folder() {
        let mut tree = empty();
        let root = add(&mut tree, "C:\\", 0, 0, true);
        let users = add(&mut tree, "Users", root, 0, true);
        let photo = add(&mut tree, "photo.jpg", users, 2_000, false);
        let pagefile = add(&mut tree, "pagefile.sys", root, 1_000, false);
        let volume = add(&mut tree, "System Volume Information", root, 0, true);
        tree.attrs[volume as usize] = attr::SYSTEM | attr::HIDDEN;
        tree.finish(root);

        assert_eq!(
            top_level(&tree, &[photo, users, pagefile]),
            [users, pagefile]
        );
        assert_eq!(
            summary(
                &tree,
                &[photo, users, pagefile, volume],
                &SystemPlaces::default()
            ),
            SelectionSummary {
                count: 3,
                bytes: 3_000,
                included: 1,
                system: 2,
            }
        );
    }
}
