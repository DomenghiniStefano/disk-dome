//! The tree's side of the interface's file actions (`docs/screens.md` § 6.4, § 6.5): an item sent to the Recycle Bin
//! and put back by Undo, an item moved in, merged into the folder of its name or moved back, each edit changing the
//! totals of every folder above it at once (`docs/architecture.md` › Keeping the model current).

use std::path::{Path, PathBuf};

use crate::paths::{find, same_name};
use crate::{Entry, NONE, Tree, flag};

/// How an item sent to the Recycle Bin comes back ([`Tree::restore`]): with the clusters its name counted, or without
/// them, another name of its file (a hard link, § 6.4 point 5) having taken them when it left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clusters {
    Own,
    Handed,
}

/// Whether Undo brought the item «Replace» had sent to the Recycle Bin back out of it (§ 6.5), or it stays there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Replaced {
    Restored,
    LeftInBin,
}

/// Where a moved item arrived, as the move's outcome says: its path, whether it merged into the folder of its name, the
/// items inside kept both on the way (each old path and its numbered one), and whether «Replace» recycled an item in
/// its place.
#[derive(Debug, Clone, Copy)]
pub struct Arrived<'a> {
    pub path: &'a Path,
    pub merged: bool,
    pub kept_both: &'a [(PathBuf, PathBuf)],
    pub replaced: bool,
}

/// An item an Undo moves back: its entry (taken out of the tree when it had left the scan), the folder it left (its
/// entry, and its path for when that folder was taken out and put back since), and the entry «Replace» took out of
/// the tree in its place (`NONE` for none).
#[derive(Debug, Clone, Copy)]
pub struct Returning<'a> {
    pub entry: u32,
    pub parent: u32,
    pub folder: Option<&'a Path>,
    pub partner: u32,
}

/// The last part of `path`, as the tree names an entry.
pub fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

impl Tree {
    /// Takes entry `i` out as the Recycle Bin takes it ([`Tree::remove`]): the space on disk freed, bytes, and whether
    /// a file's clusters went to another of its names instead, so that Undo brings it back without them.
    pub fn recycle(&mut self, i: u32) -> (u64, Clusters) {
        let own = !self.is_dir(i)
            && self.flags[i as usize] & flag::EXTRA_LINK == 0
            && self.alloc[i as usize] != 0;
        let freed = self.remove(i).alloc;
        let clusters = if own && freed == 0 {
            Clusters::Handed
        } else {
            Clusters::Own
        };
        (freed, clusters)
    }

    /// The child of folder `folder` named `name`, case ignored as Windows does; `NONE` when there is none.
    pub fn child_named(&self, folder: u32, name: &str) -> u32 {
        if !self.is_linked(folder) {
            return NONE;
        }
        self.children(folder)
            .iter()
            .copied()
            .find(|&child| self.is_linked(child) && same_name(self.name(child), name))
            .unwrap_or(NONE)
    }

    /// Folder `parent` when it is still in the tree, else the folder now at path `folder` below `root`; `NONE` when
    /// there is none.
    pub fn folder_now(&self, parent: u32, folder: Option<&Path>, root: &Path) -> u32 {
        if self.is_linked(parent) {
            return parent;
        }
        let Some(names) = folder
            .and_then(|folder| folder.strip_prefix(root).ok())
            .map(|below| {
                below
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<String>>()
            })
        else {
            return NONE;
        };
        find(self, &names).unwrap_or(NONE)
    }

    /// Puts entry `i`, taken out of the tree with its content, back into folder `parent` with every folder's totals: a
    /// copy in new slots, since what was removed is unlinked. A file whose clusters another name took
    /// ([`Clusters::Handed`]) comes back as an extra name without them. Its new entry; `NONE` when the folder is gone
    /// too.
    pub fn restore(&mut self, i: u32, parent: u32, clusters: Clusters) -> u32 {
        if parent == NONE {
            return NONE;
        }
        let k = i as usize;
        let copy = self.is_dir(i).then(|| self.subtree(i));
        let name = self.name(i).to_owned();
        let name_off = self.names.push(name.as_bytes());
        let mut flags =
            self.flags[k] & (flag::DIR | flag::EXTRA_LINK | flag::HARD_LINKS | flag::FRAGMENTED);
        let mut alloc = self.alloc[k];
        if clusters == Clusters::Handed {
            flags |= flag::EXTRA_LINK;
            alloc = 0;
        }
        let restored = Entry {
            name_off,
            name_len: self.name_len[k],
            parent,
            size: self.size[k],
            alloc,
            mtime: self.mtime[k],
            ctime: self.ctime[k],
            flags,
            attrs: self.attrs[k],
            security: self.security[k],
        };
        let back = self.insert(parent, restored);
        if back != NONE
            && let Some(copy) = copy
        {
            self.replace_subtree(back, &copy, copy.root);
        }
        back
    }

    /// Folder `top` and everything below it as a finished tree of its own, `top` its root: what
    /// [`Tree::replace_subtree`] takes. A removed folder keeps its own list of children ([`Tree::remove`]), so its
    /// content is read as it was.
    fn subtree(&self, top: u32) -> Tree {
        let mut copy = Tree {
            cluster_size: self.cluster_size,
            ..Tree::default()
        };
        // The root is the first entry pushed, its own parent.
        let mut stack = vec![(top, 0u32)];
        while let Some((node, parent)) = stack.pop() {
            let k = node as usize;
            let name = self.name(node);
            let dir = self.is_dir(node);
            let name_off = copy.names.push(name.as_bytes());
            let at = copy.push(Entry {
                name_off,
                name_len: u16::try_from(name.len()).unwrap_or(u16::MAX),
                parent,
                size: if dir { 0 } else { self.size[k] },
                alloc: if dir { 0 } else { self.alloc[k] },
                mtime: self.mtime[k],
                ctime: self.ctime[k],
                flags: (self.flags[k] & !flag::LINKED) | flag::PRESENT,
                attrs: self.attrs[k],
                security: self.security[k],
            });
            if dir {
                stack.extend(self.children(node).iter().map(|&child| (child, at)));
            }
        }
        copy.finish(0);
        copy
    }

    /// Edits the tree for entry `i`, at `from` on disk, moved to `moved.path` in folder `dest` (`NONE`: outside the
    /// scan, the item leaves it): the item «Replace» recycled there taken out first (its entry, for Undo), then the item
    /// moved in with the name it got (a numbered one for «Keep both»). A folder merged into the folder of its name hands
    /// its children over as the disk named them ([`Tree::merge`]) and goes.
    pub fn move_in(&mut self, i: u32, from: &Path, dest: u32, moved: &Arrived<'_>) -> u32 {
        if !self.is_linked(dest) {
            self.remove(i);
            return NONE;
        }
        let name = file_name(moved.path);
        if moved.merged {
            let existing = self.child_named(dest, &name);
            if existing != NONE {
                self.merge(i, existing, from, moved.kept_both);
            }
            self.remove(i);
            return NONE;
        }
        let partner = if moved.replaced {
            self.child_named(dest, &name)
        } else {
            NONE
        };
        if partner != NONE {
            self.remove(partner);
        }
        self.move_to(i, dest);
        if self.name(i) != name {
            self.rename(i, &name);
        }
        partner
    }

    /// The tree's side of a merge: each child of folder `from` (at `from_path` on disk) goes into folder `into` with the
    /// name the disk gave it: the numbered one `kept_both` says, else its own; two folders of one name merge again. An
    /// entry the tree still shows at a name the disk gave a child (the tree is older than the disk) leaves the tree, the
    /// child takes its place: no two entries of a folder share a name and no entry names what the disk does not have
    /// there (rule 3).
    fn merge(&mut self, from: u32, into: u32, from_path: &Path, kept_both: &[(PathBuf, PathBuf)]) {
        for child in self.children(from).to_vec() {
            if !self.is_linked(child) {
                continue;
            }
            let old_path = from_path.join(self.name(child));
            let numbered = kept_both
                .iter()
                .find(|(old, _)| same_name(&old.to_string_lossy(), &old_path.to_string_lossy()))
                .map(|(_, new)| file_name(new));
            let name = numbered
                .clone()
                .unwrap_or_else(|| self.name(child).to_owned());
            let met = self.child_named(into, &name);
            if met != NONE && numbered.is_none() && self.is_dir(child) && self.is_dir(met) {
                self.merge(child, met, &old_path, kept_both);
                continue;
            }
            // The disk is the truth: an entry the tree still shows at that name is gone from it (deleted or renamed
            // outside DiskDome since the scan), since the disk put this child there. Kept, it would name the moved item.
            if met != NONE {
                self.remove(met);
            }
            self.move_to(child, into);
            if numbered.is_some() {
                self.rename(child, &name);
            }
        }
    }

    /// Edits the tree for `item` moved back to `path`, in the folder it had left: moved there in the tree, or put back
    /// when it had left the scan, with the name it has now; the item «Replace» had recycled in its place comes back too
    /// when Undo [`Replaced::Restored`] it. The entry put back, `NONE` when it only moved.
    pub fn move_back(
        &mut self,
        item: &Returning<'_>,
        path: &Path,
        root: &Path,
        replaced: Replaced,
    ) -> u32 {
        let parent = self.folder_now(item.parent, item.folder, root);
        let name = file_name(path);
        let partner_parent = self
            .parent
            .get(item.entry as usize)
            .copied()
            .unwrap_or(NONE);
        let back = if self.is_linked(item.entry) {
            self.move_to(item.entry, parent);
            if self.name(item.entry) != name {
                self.rename(item.entry, &name);
            }
            NONE
        } else {
            let back = self.restore(item.entry, parent, Clusters::Own);
            if back != NONE && self.name(back) != name {
                self.rename(back, &name);
            }
            back
        };
        // The item «Replace» had recycled comes back only when Undo restored it: else it stays in the bin, out of the
        // tree and its totals.
        if replaced == Replaced::Restored && item.partner != NONE && self.is_linked(partner_parent)
        {
            self.restore(item.partner, partner_parent, Clusters::Own);
        }
        back
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Clusters, Replaced, Returning};
    use crate::testing::add;
    use crate::{NONE, Tree, flag};

    /// § 6.5 Undo: the item «Replace» had recycled comes back into the tree beside the item moved back only when the
    /// queue restored it; one left in the Recycle Bin stays out of the tree and its totals.
    #[test]
    fn an_undo_puts_back_the_replaced_item_only_once_restored() {
        for replaced in [Replaced::Restored, Replaced::LeftInBin] {
            let mut tree = Tree::default();
            let root = add(&mut tree, "C:\\", 0, 0, true);
            let work = add(&mut tree, "work", root, 0, true);
            let archive = add(&mut tree, "archive", root, 0, true);
            let moved = add(&mut tree, "a.txt", archive, 3, false);
            let partner = add(&mut tree, "a.txt", archive, 5, false);
            tree.finish(root);
            tree.remove(partner);
            let work_path = Path::new("C:\\").join("work");
            let item = Returning {
                entry: moved,
                parent: work,
                folder: Some(work_path.as_path()),
                partner,
            };
            tree.move_back(&item, &work_path.join("a.txt"), Path::new("C:\\"), replaced);
            assert_eq!(tree.parent[moved as usize], work, "{replaced:?}");
            // The restored item comes back as a new entry, so it is looked for by its place and name.
            let back_in_archive = (0..tree.parent.len() as u32).any(|entry| {
                entry != moved
                    && tree.is_linked(entry)
                    && tree.parent[entry as usize] == archive
                    && tree.name(entry) == "a.txt"
            });
            assert_eq!(
                back_in_archive,
                replaced == Replaced::Restored,
                "{replaced:?}"
            );
        }
    }

    /// § 6.5, rule 3: after a merge the moved files carry the names the disk gave them (a kept-both one its numbered
    /// name); where the tree still showed an entry at a name the disk gave a moved file (the tree older than the disk),
    /// the old entry leaves and the moved file stays: no folder holds two entries of one name, and none names what the
    /// disk does not have.
    #[test]
    fn a_merge_names_the_items_as_the_disk_does() {
        let mut tree = Tree::default();
        let root = add(&mut tree, "C:\\", 0, 0, true);
        let from = add(&mut tree, "photos", root, 0, true);
        let a = add(&mut tree, "a.jpg", from, 3, false);
        let b = add(&mut tree, "b.jpg", from, 4, false);
        let c = add(&mut tree, "c.jpg", from, 6, false);
        let archive = add(&mut tree, "archive", root, 0, true);
        let into = add(&mut tree, "photos", archive, 0, true);
        let old_a = add(&mut tree, "a.jpg", into, 5, false);
        let old_c = add(&mut tree, "c.jpg", into, 7, false);
        tree.finish(root);
        let from_path = Path::new("C:\\").join("photos");
        let numbered = Path::new("C:\\")
            .join("archive")
            .join("photos")
            .join("a (2).jpg");
        tree.merge(
            from,
            into,
            &from_path,
            &[(from_path.join("a.jpg"), numbered)],
        );
        assert_eq!(tree.name(a), "a (2).jpg");
        assert_eq!(tree.parent[a as usize], into);
        assert_eq!(tree.parent[b as usize], into);
        assert_eq!(
            tree.child_named(into, "a.jpg"),
            old_a,
            "the one there keeps its name"
        );
        assert_eq!(tree.parent[c as usize], into, "the moved file stays");
        assert!(!tree.is_linked(old_c), "the old entry at its name leaves");
    }

    /// § 6.4 point 5: a file whose clusters go to another of its names on the way to the Recycle Bin is told apart
    /// (Undo brings it back without them); a file that frees its own clusters is not.
    #[test]
    fn recycling_tells_whether_the_clusters_went_to_another_name() {
        // `with_slots` for a real cluster size: `Tree::default()` has 0, which frees no bytes at all.
        let mut tree = Tree::with_slots(0);
        let root = add(&mut tree, "C:\\", 0, 0, true);
        let a = add(&mut tree, "A", root, 0, true);
        let b = add(&mut tree, "B", root, 0, true);
        let first = add(&mut tree, "f.dll", a, 8, false);
        let other = add(&mut tree, "g.dll", b, 8, false);
        let plain = add(&mut tree, "p.txt", root, 4, false);
        tree.flags[first as usize] |= flag::HARD_LINKS;
        tree.flags[other as usize] |= flag::HARD_LINKS | flag::EXTRA_LINK;
        tree.alloc[other as usize] = 0;
        tree.finish(root);
        assert_eq!(tree.recycle(first), (0, Clusters::Handed));
        let (freed, clusters) = tree.recycle(plain);
        assert!(freed > 0, "its own clusters are freed");
        assert_eq!(clusters, Clusters::Own);
    }

    /// § 6.5 Undo of the Recycle Bin: a folder comes back in new slots with its content and every folder's totals, and a
    /// file whose clusters another of its names took comes back as an extra name without them.
    #[test]
    fn a_restored_item_comes_back_with_its_content_and_totals() {
        let mut tree = Tree::default();
        let root = add(&mut tree, "C:\\", 0, 0, true);
        let docs = add(&mut tree, "docs", root, 0, true);
        let inner = add(&mut tree, "inner", docs, 0, true);
        add(&mut tree, "a.txt", inner, 3, false);
        add(&mut tree, "b.txt", docs, 4, false);
        let file = add(&mut tree, "c.dll", root, 8, false);
        tree.finish(root);
        tree.remove(docs);
        tree.remove(file);
        assert_eq!(tree.size[root as usize], 0);

        let back = tree.restore(docs, root, Clusters::Own);
        assert_ne!(back, NONE);
        assert_eq!(tree.name(back), "docs");
        assert_eq!(
            (tree.size[back as usize], tree.files_inside(back)),
            (7, Some(2))
        );
        let names: Vec<&str> = tree.children(back).iter().map(|&c| tree.name(c)).collect();
        assert_eq!(names.len(), 2, "{names:?}");
        assert!(
            names.contains(&"inner") && names.contains(&"b.txt"),
            "{names:?}"
        );

        let link = tree.restore(file, root, Clusters::Handed);
        assert_eq!(tree.alloc[link as usize], 0, "no clusters on this name");
        assert_ne!(tree.flags[link as usize] & flag::EXTRA_LINK, 0);
        assert_eq!(
            (tree.size[root as usize], tree.alloc[root as usize]),
            (15, 7)
        );
        assert_eq!(
            tree.restore(file, NONE, Clusters::Own),
            NONE,
            "no folder, no entry"
        );
    }
}
