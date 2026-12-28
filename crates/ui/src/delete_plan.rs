//! What a delete confirmation acts on (`docs/screens.md` § 6.4, rule 3): the selected items, nested ones counted once,
//! sorted into those the action takes and those it leaves out: until the user includes them (system items, point 3;
//! items the filters or the search hide, point 4), for a confirmation of their own (too large for the Recycle Bin,
//! point 1), or until a file action working inside them ends (§ 4.9 «pending»); why the action has nothing to take
//! when it has none; and the special entry the dialog warns about (point 5). Pure: the window's side is
//! `crate::file_actions`.

use diskdome_core::protected::{SystemPlaces, is_protected};
use diskdome_core::{Tree, attr, flag};

use crate::explore_selection::{is_system, top_level};
use crate::generated::{DeleteBlock, DeleteKind, DeleteSpecial};

/// One item of the selection, and what keeps it out of the action until the user says otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Item {
    pub entry: u32,
    /// A system item (§ 6.4 point 3).
    pub system: bool,
    /// Hidden by the filters or the search (§ 6.4 point 4).
    pub hidden: bool,
    /// A file action works on something inside it (§ 4.9): it waits for it to end.
    pub busy: bool,
    /// The Recycle Bin cannot take it (§ 6.4 point 1); never so for a permanent delete, nor for a busy item.
    pub too_large: bool,
}

impl Item {
    /// Taken by the action with the boxes as `include` says; a busy item or one too large for the bin never is.
    fn taken(self, include: Include) -> bool {
        self.waits_for_box() && (!self.system || include.system) && (!self.hidden || include.hidden)
    }

    /// Left to the boxes: neither busy nor too large for the bin.
    fn waits_for_box(self) -> bool {
        !self.busy && !self.too_large
    }
}

/// The dialog's boxes: «Include system items», «Include the hidden ones too».
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Include {
    pub system: bool,
    pub hidden: bool,
}

/// What a confirmation shows and its action takes.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub kind: DeleteKind,
    pub items: Vec<Item>,
}

impl Plan {
    /// § 6.4 on the selected `entries` of `tree`, nested ones counted once, in their order: `hidden` (sorted) are those
    /// the filters hide, `busy` (sorted) those a file action works inside, `places` Windows' folders for this scan, and
    /// `fits` whether the Recycle Bin takes an entry (asked only for the Recycle Bin).
    pub fn new(
        kind: DeleteKind,
        tree: &Tree,
        entries: &[u32],
        places: &SystemPlaces,
        hidden: &[u32],
        busy: &[u32],
        fits: impl Fn(u32) -> bool,
    ) -> Self {
        let items = top_level(tree, entries)
            .into_iter()
            .map(|entry| {
                let busy = busy.binary_search(&entry).is_ok();
                Item {
                    entry,
                    system: is_system_item(tree, entry, places),
                    hidden: hidden.binary_search(&entry).is_ok(),
                    busy,
                    too_large: kind == DeleteKind::Recycle && !busy && !fits(entry),
                }
            })
            .collect();
        Self { kind, items }
    }

    /// The entries the action takes with the boxes as `include` says, in order.
    pub fn chosen(&self, include: Include) -> Vec<u32> {
        self.entries(|item| item.taken(include))
    }

    /// The system items the boxes decide on.
    pub fn system(&self) -> Vec<u32> {
        self.entries(|item| item.system && item.waits_for_box())
    }

    /// The items the filters hide that the boxes decide on.
    pub fn hidden(&self) -> Vec<u32> {
        self.entries(|item| item.hidden && item.waits_for_box())
    }

    /// The items too large for the Recycle Bin.
    pub fn too_large(&self) -> Vec<u32> {
        self.entries(|item| item.too_large)
    }

    /// The items a file action works inside.
    pub fn busy(&self) -> Vec<u32> {
        self.entries(|item| item.busy)
    }

    /// Why the action takes nothing with the boxes as `include` says (§ 6.4): `None` while it takes something. With
    /// items left to the boxes, «nothing visible» when every one is hidden and the hidden box is not ticked (point 4),
    /// else «only system items» (point 3); with none, a file action working inside them, else the Recycle Bin too
    /// small.
    pub fn block(&self, include: Include) -> DeleteBlock {
        if !self.chosen(include).is_empty() {
            return DeleteBlock::None;
        }
        let left: Vec<&Item> = self
            .items
            .iter()
            .filter(|item| item.waits_for_box())
            .collect();
        if left.is_empty() {
            if self.items.iter().any(|item| item.busy) {
                DeleteBlock::Busy
            } else {
                DeleteBlock::TooLarge
            }
        } else if !include.hidden && left.iter().all(|item| item.hidden) {
            DeleteBlock::Hidden
        } else {
            DeleteBlock::System
        }
    }

    /// The action takes system items: a second dialog asks (§ 6.4 point 3).
    pub fn asks_twice(&self, include: Include) -> bool {
        self.items
            .iter()
            .any(|item| item.system && item.taken(include))
    }

    /// The items' entries that `keep` says yes to, in order.
    fn entries(&self, keep: impl Fn(&Item) -> bool) -> Vec<u32> {
        self.items
            .iter()
            .filter(|item| keep(item))
            .map(|item| item.entry)
            .collect()
    }
}

/// A system item (§ 6.4 point 3): one of Windows' folders or inside one, what a drive's root holds for Windows
/// (`diskdome_core::protected`), or a protected file by its name or its attributes (`explore_selection::is_system`, the
/// selection bar's «1 system item»).
pub fn is_system_item(tree: &Tree, entry: u32, places: &SystemPlaces) -> bool {
    is_protected(tree, entry, places) || is_system(tree, entry)
}

/// The special entry § 6.4 point 5 warns about among `entries`, the first one found, and what it is. An online-only
/// file is a reparse point too: it is told apart first.
pub fn special(tree: &Tree, entries: &[u32]) -> Option<(DeleteSpecial, u32)> {
    entries.iter().find_map(|&entry| {
        let attrs = tree.attrs.get(entry as usize).copied().unwrap_or(0);
        let flags = tree.flags.get(entry as usize).copied().unwrap_or(0);
        if attrs & (attr::RECALL_ON_DATA_ACCESS | attr::OFFLINE) != 0 {
            Some((DeleteSpecial::Online, entry))
        } else if attrs & attr::REPARSE_POINT != 0 {
            Some((DeleteSpecial::Link, entry))
        } else if flags & flag::HARD_LINKS != 0 && flags & flag::DIR == 0 {
            Some((DeleteSpecial::HardLink, entry))
        } else {
            None
        }
    })
}

#[cfg(test)]
mod tests {
    use diskdome_core::protected::SystemPlaces;
    use diskdome_core::{attr, flag};

    use super::{Include, Plan, special};
    use crate::generated::{DeleteBlock, DeleteKind, DeleteSpecial};
    use crate::test_tree::{add, empty};

    /// C:\ with «Users» holding a photo, «pagefile.sys» and «notes.txt» at its root.
    fn drive() -> (diskdome_core::Tree, [u32; 4]) {
        let mut tree = empty();
        let root = add(&mut tree, "C:\\", 0, 0, true);
        let users = add(&mut tree, "Users", root, 0, true);
        let photo = add(&mut tree, "photo.jpg", users, 2_000, false);
        let pagefile = add(&mut tree, "pagefile.sys", root, 1_000, false);
        let notes = add(&mut tree, "notes.txt", root, 10, false);
        tree.finish(root);
        (tree, [users, photo, pagefile, notes])
    }

    /// § 6.4 points 3 and 4: a system item and a hidden one are left out until their box is ticked; the photo inside
    /// Users is one item with its folder.
    #[test]
    fn system_and_hidden_items_wait_for_their_box() {
        let (tree, [users, photo, pagefile, notes]) = drive();
        let places = SystemPlaces::new("C:\\", &[]);
        let plan = Plan::new(
            DeleteKind::Recycle,
            &tree,
            &[users, photo, pagefile, notes],
            &places,
            &[notes],
            &[],
            |_| true,
        );
        assert_eq!(plan.items.len(), 3, "the photo counts with Users");
        assert_eq!(plan.chosen(Include::default()), [users]);
        assert_eq!(plan.system(), [pagefile]);
        assert_eq!(plan.hidden(), [notes]);
        let both = Include {
            system: true,
            hidden: true,
        };
        assert_eq!(plan.chosen(both), [users, pagefile, notes]);
        assert!(plan.asks_twice(both));
        assert!(!plan.asks_twice(Include::default()));
    }

    /// § 6.4 point 1: what the bin cannot take is left out whatever the boxes say, and only for the Recycle Bin.
    #[test]
    fn too_large_items_are_left_out_of_the_bin_only() {
        let (tree, [users, _, _, notes]) = drive();
        let places = SystemPlaces::default();
        let recycle = Plan::new(
            DeleteKind::Recycle,
            &tree,
            &[users, notes],
            &places,
            &[],
            &[],
            |entry| entry != notes,
        );
        assert_eq!(recycle.too_large(), [notes]);
        assert_eq!(recycle.chosen(Include::default()), [users]);
        let permanent = Plan::new(
            DeleteKind::Permanent,
            &tree,
            &[users, notes],
            &places,
            &[],
            &[],
            |entry| entry != notes,
        );
        assert!(permanent.too_large().is_empty());
        assert_eq!(permanent.chosen(Include::default()), [users, notes]);
    }

    /// § 6.4 point 4: only hidden items, box unticked: nothing visible.
    #[test]
    fn only_hidden_items_leave_nothing_visible() {
        let (tree, [_, _, _, notes]) = drive();
        let plan = Plan::new(
            DeleteKind::Permanent,
            &tree,
            &[notes],
            &SystemPlaces::default(),
            &[notes],
            &[],
            |_| true,
        );
        assert_eq!(plan.block(Include::default()), DeleteBlock::Hidden);
        assert!(plan.chosen(Include::default()).is_empty());
        let ticked = Include {
            hidden: true,
            ..Include::default()
        };
        assert_eq!(plan.block(ticked), DeleteBlock::None);
    }

    /// § 4.9: a folder a file action works inside is left out whatever the boxes say, and says why; items all too
    /// large for the bin say so.
    #[test]
    fn busy_and_too_large_items_say_why_nothing_is_taken() {
        let (tree, [users, _, _, notes]) = drive();
        let places = SystemPlaces::default();
        let all = Include {
            system: true,
            hidden: true,
        };
        let busy = Plan::new(
            DeleteKind::Recycle,
            &tree,
            &[users],
            &places,
            &[],
            &[users],
            |_| false,
        );
        assert_eq!(busy.busy(), [users]);
        assert!(busy.too_large().is_empty(), "busy wins over too large");
        assert_eq!(busy.block(all), DeleteBlock::Busy);
        let large = Plan::new(
            DeleteKind::Recycle,
            &tree,
            &[notes],
            &places,
            &[],
            &[],
            |_| false,
        );
        assert_eq!(large.block(all), DeleteBlock::TooLarge);
    }

    /// § 6.4 point 5: an online-only file is told apart from a link, a hard link's other name is said too.
    #[test]
    fn the_special_entry_is_the_first_found() {
        let (mut tree, [users, photo, _, notes]) = drive();
        assert_eq!(special(&tree, &[users, notes]), None);
        tree.attrs[photo as usize] = attr::RECALL_ON_DATA_ACCESS | attr::REPARSE_POINT;
        assert_eq!(
            special(&tree, &[photo]),
            Some((DeleteSpecial::Online, photo))
        );
        tree.attrs[notes as usize] = attr::REPARSE_POINT;
        assert_eq!(
            special(&tree, &[notes, photo]),
            Some((DeleteSpecial::Link, notes))
        );
        tree.attrs[notes as usize] = 0;
        tree.flags[notes as usize] |= flag::HARD_LINKS;
        assert_eq!(
            special(&tree, &[notes]),
            Some((DeleteSpecial::HardLink, notes))
        );
    }
}
