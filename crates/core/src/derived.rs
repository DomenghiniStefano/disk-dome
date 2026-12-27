//! What the filters and the statistics read from a finished tree besides its own arrays (`docs/architecture.md`, data
//! model): the folders in breadth-first order and every file's extension as a small number. Both depend only on the
//! links and the names, so they are built once per tree, on first use, and a filter change only reads them.

use std::collections::HashMap;
use std::hash::BuildHasherDefault;
use std::sync::OnceLock;

use crate::stats::{Fnv, Key, classify};
use crate::{Tree, flag};

/// The extension number of a file beyond the table's room ([`u16`] numbers): its name is classified again when read.
pub(crate) const OVERFLOW: u16 = u16::MAX;

/// Built on first use from the tree's links and names, and dropped by [`Tree::finish`]: code that changes the links
/// or the names finishes the tree again, as it does for the totals.
#[derive(Debug, Default)]
pub struct Derived {
    folders: OnceLock<Vec<u32>>,
    extensions: OnceLock<ExtensionIds>,
}

/// Every file's extension and category as one number: the row of `keys` it falls in.
#[derive(Debug, Default)]
pub(crate) struct ExtensionIds {
    /// Per entry, its row in `keys`, or [`OVERFLOW`]. Folders and entries not linked to the root have 0, never read.
    pub ids: Vec<u16>,
    /// Each distinct extension with its category, as [`classify`] gives them; at most [`OVERFLOW`] rows.
    pub keys: Vec<Key>,
}

impl ExtensionIds {
    /// The extension and category of file `i`, from the table or, beyond it, from the name.
    pub fn of(&self, tree: &Tree, i: usize) -> Key {
        match self.keys.get(usize::from(self.ids[i])) {
            Some(&key) => key,
            None => classify(tree.names.get(tree.name_off[i], tree.name_len[i])),
        }
    }
}

impl Derived {
    pub(crate) fn heap_bytes(&self) -> usize {
        self.folders.get().map_or(0, |f| f.capacity() * 4)
            + self.extensions.get().map_or(0, |e| {
                e.ids.capacity() * 2 + e.keys.capacity() * size_of::<Key>()
            })
    }
}

impl Tree {
    /// The linked folders, parents before children (breadth-first from the root).
    pub(crate) fn folder_order(&self) -> &[u32] {
        self.derived.folders.get_or_init(|| {
            let mut order = Vec::new();
            self.visit_order(&mut order, |i| self.flags[i as usize] & flag::DIR != 0);
            order.shrink_to_fit();
            order
        })
    }

    /// Every linked file's extension number.
    pub(crate) fn extension_ids(&self) -> &ExtensionIds {
        self.derived
            .extensions
            .get_or_init(|| number_extensions(self))
    }
}

/// One pass over the files in index order. A hash map holds one entry per distinct extension (a few thousand), and the
/// last key is tried first: the files of a folder often share their extension.
fn number_extensions(tree: &Tree) -> ExtensionIds {
    let mut ids = vec![0u16; tree.len()];
    let mut keys = Vec::new();
    let mut index: HashMap<Key, u16, BuildHasherDefault<Fnv>> = HashMap::default();
    let mut last: Option<(Key, u16)> = None;
    for (i, &flags) in tree.flags.iter().enumerate() {
        if flags & flag::LINKED == 0 || flags & flag::DIR != 0 {
            continue;
        }
        let key = classify(tree.names.get(tree.name_off[i], tree.name_len[i]));
        let id = match last {
            Some((k, id)) if k == key => id,
            Some(_) | None => match index.get(&key) {
                Some(&id) => id,
                None if keys.len() < usize::from(OVERFLOW) => {
                    let id = keys.len() as u16;
                    keys.push(key);
                    index.insert(key, id);
                    id
                }
                None => OVERFLOW,
            },
        };
        last = Some((key, id));
        ids[i] = id;
    }
    ExtensionIds { ids, keys }
}

#[cfg(test)]
mod tests {
    use super::OVERFLOW;
    use crate::stats::classify;
    use crate::testing::{add, every_file_its_own_extension};
    use crate::{Tree, flag};

    /// `.` holding `A\{x.MP4, pagefile.sys, d.sys}`, `B\{y.mp4, README}` and an orphan.
    fn drive() -> Tree {
        let mut t = Tree::default();
        let root = add(&mut t, ".", 0, 0, true);
        let a = add(&mut t, "A", root, 0, true);
        add(&mut t, "x.MP4", a, 1, false);
        add(&mut t, "pagefile.sys", a, 1, false);
        add(&mut t, "d.sys", a, 1, false);
        let b = add(&mut t, "B", root, 0, true);
        add(&mut t, "y.mp4", b, 1, false);
        add(&mut t, "README", b, 1, false);
        add(&mut t, "orphan.txt", 99, 1, false);
        t.finish(root);
        t
    }

    fn linked_files(t: &Tree) -> impl Iterator<Item = usize> + '_ {
        (0..t.len()).filter(|&i| t.flags[i] & flag::LINKED != 0 && t.flags[i] & flag::DIR == 0)
    }

    #[test]
    fn a_files_number_gives_what_classify_says() {
        let t = drive();
        let ext = t.extension_ids();
        for i in linked_files(&t) {
            let name = t.names.get(t.name_off[i], t.name_len[i]);
            assert_eq!(ext.of(&t, i), classify(name), "{}", t.name(i as u32));
        }
        assert_eq!(
            ext.keys.len(),
            4,
            "mp4, sys as System, sys as a program, none"
        );
    }

    #[test]
    fn folders_come_after_their_parent() {
        let t = drive();
        let order = t.folder_order();
        let names: Vec<&str> = order.iter().map(|&i| t.name(i)).collect();
        assert_eq!(names, [".", "A", "B"], "folders only, breadth-first");
    }

    #[test]
    fn finishing_again_builds_them_again() {
        let mut t = drive();
        assert_eq!(t.folder_order().len(), 3);
        let before = t.extension_ids().keys.len();
        let root = t.root;
        let c = add(&mut t, "C", root, 0, true);
        let doc = add(&mut t, "z.pdf", c, 1, false);
        t.finish(root);
        assert_eq!(t.folder_order().len(), 4, "the new folder is in the order");
        let ext = t.extension_ids();
        assert_eq!(ext.keys.len(), before + 1);
        assert_eq!(ext.of(&t, doc as usize), classify(b"z.pdf"));
    }

    #[test]
    fn extensions_beyond_the_table_are_classified_from_the_name() {
        let (t, files) = every_file_its_own_extension();
        let ext = t.extension_ids();
        assert_eq!(ext.keys.len(), usize::from(OVERFLOW));
        let last = files.last().map_or(usize::MAX, |&f| f as usize);
        assert_eq!(ext.ids[last], OVERFLOW);
        assert_eq!(ext.of(&t, last).0.as_str(), "effff");
    }

    #[test]
    fn the_model_counts_their_bytes() {
        let t = drive();
        let bare = t.heap_bytes();
        let least = size_of_val(t.folder_order()) + size_of_val(t.extension_ids().ids.as_slice());
        assert!(
            t.heap_bytes() >= bare + least,
            "{} bytes, then {}",
            bare,
            t.heap_bytes()
        );
    }
}
