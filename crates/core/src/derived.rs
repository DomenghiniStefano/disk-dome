//! What the filters and the statistics read from a finished tree besides its own arrays (`docs/architecture.md`, data
//! model): the folders in breadth-first order and every file's extension as a small number. Both depend only on the
//! links and the names, so they are built once per tree, on first use, and a filter change only reads them.

use std::collections::HashMap;
use std::hash::BuildHasherDefault;
use std::sync::OnceLock;

use crate::edit::grow;
use crate::stats::{Fnv, Key, classify};
use crate::{Tree, flag};

/// The extension number of a file beyond the table's room ([`u16`] numbers): its name is classified again when read.
pub(crate) const OVERFLOW: u16 = u16::MAX;

/// Built on first use from the tree's links and names, and dropped by [`Tree::finish`]. The edits
/// (`crates/core/src/edit.rs`) keep each right for the entries they touch, or drop it to be built again on next use.
#[derive(Debug, Default)]
pub struct Derived {
    /// A removed folder may stay in it: it adds only zeros to its old parent, whose index is still valid.
    folders: OnceLock<Vec<u32>>,
    extensions: OnceLock<ExtensionIds>,
    /// The extra hard links present when it was built, sorted by [`LinkKey`]; read through [`Tree::names_like`], which
    /// skips the ones removed or holding the clusters since.
    links: OnceLock<Vec<u32>>,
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

    /// The number of `key`: its row, else a new one. A linear search: one edit at a time, a few thousand rows.
    fn number(&mut self, key: Key) -> u16 {
        match self.keys.iter().position(|&k| k == key) {
            Some(row) => row as u16,
            None => new_row(&mut self.keys, key),
        }
    }
}

impl Derived {
    pub(crate) fn heap_bytes(&self) -> usize {
        self.folders.get().map_or(0, |f| f.capacity() * 4)
            + self.extensions.get().map_or(0, |e| {
                e.ids.capacity() * 2 + e.keys.capacity() * size_of::<Key>()
            })
            + self.links.get().map_or(0, |l| l.capacity() * 4)
    }

    /// A folder moved: the order may list it before its new parent, so it is built again on next use.
    pub(crate) fn forget_folder_order(&mut self) {
        self.folders = OnceLock::new();
    }

    /// Many files arrive at once (a folder scanned again): one numbering pass on next use beats a search per file.
    pub(crate) fn forget_extensions(&mut self) {
        self.extensions = OnceLock::new();
    }

    /// An extra link arrived or the shared fields of a file's names changed: the sorted list is built again on next use.
    pub(crate) fn forget_links(&mut self) {
        self.links = OnceLock::new();
    }
}

impl Tree {
    /// The linked folders, parents before children (breadth-first from the root).
    pub(crate) fn folder_order(&self) -> &[u32] {
        self.derived.folders.get_or_init(|| {
            let mut order = Vec::new();
            self.visit_order(self.root, &mut order, |i| self.is_dir(i));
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

    /// The other names of file `i` that still show its size with no clusters: the linked extra hard links sharing its
    /// [`LinkKey`]. The tree keeps no record number per name, so the key stands for it: two different files with the
    /// same size, times to the second, attributes and owner, one of them hard-linked, would be taken for one.
    pub(crate) fn names_like(&self, i: u32) -> impl Iterator<Item = u32> + '_ {
        let links = self.derived.links.get_or_init(|| {
            let extra = flag::PRESENT | flag::EXTRA_LINK;
            let mut links: Vec<u32> = (0..self.len() as u32)
                .filter(|&l| self.flags[l as usize] & extra == extra)
                .collect();
            links.sort_unstable_by_key(|&l| self.link_key(l));
            links.shrink_to_fit();
            links
        });
        let key = self.link_key(i);
        let from = links.partition_point(|&l| self.link_key(l) < key);
        let wanted = flag::LINKED | flag::EXTRA_LINK;
        links[from..]
            .iter()
            .copied()
            .take_while(move |&l| self.link_key(l) == key)
            .filter(move |&l| l != i && self.flags[l as usize] & wanted == wanted)
    }

    fn link_key(&self, i: u32) -> LinkKey {
        let i = i as usize;
        (
            self.size[i],
            self.mtime[i],
            self.ctime[i],
            self.attrs[i],
            self.security[i],
        )
    }

    /// Keeps the derived data right for slot `i`, the last one, just pushed by an edit: a folder joins the order after
    /// its parent, a file gets its extension's number, an extra link drops the sorted list.
    pub(crate) fn derive_pushed(&mut self, i: u32) {
        let key = (!self.is_dir(i)).then(|| self.key_of(i));
        if let (Some(order), None) = (self.derived.folders.get_mut(), key) {
            grow(order, 1);
            order.push(i);
        }
        if let Some(numbers) = self.derived.extensions.get_mut() {
            let id = key.map_or(0, |key| numbers.number(key));
            grow(&mut numbers.ids, 1);
            numbers.ids.push(id);
        }
        if self.flags[i as usize] & flag::EXTRA_LINK != 0 {
            self.derived.forget_links();
        }
    }

    /// Gives renamed file `i` its new extension's number.
    pub(crate) fn derive_renamed(&mut self, i: u32) {
        if self.is_dir(i) {
            return;
        }
        let key = self.key_of(i);
        if let Some(numbers) = self.derived.extensions.get_mut() {
            numbers.ids[i as usize] = numbers.number(key);
        }
    }

    fn key_of(&self, i: u32) -> Key {
        classify(
            self.names
                .get(self.name_off[i as usize], self.name_len[i as usize]),
        )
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
                None => {
                    let id = new_row(&mut keys, key);
                    index.insert(key, id);
                    id
                }
            },
        };
        last = Some((key, id));
        ids[i] = id;
    }
    ExtensionIds { ids, keys }
}

/// Adds `key` as the table's next row and returns its number, or [`OVERFLOW`] once the table is full.
fn new_row(keys: &mut Vec<Key>, key: Key) -> u16 {
    if keys.len() >= usize::from(OVERFLOW) {
        return OVERFLOW;
    }
    keys.push(key);
    (keys.len() - 1) as u16
}

/// What every name of one file shares: the scanners copy the record's size, times, attributes and owner to each name.
type LinkKey = (u64, u32, u32, u16, u16);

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
