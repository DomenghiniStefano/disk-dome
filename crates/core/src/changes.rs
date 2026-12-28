//! Changes made outside the app, applied to a finished tree (`docs/architecture.md` › Keeping the model current): the
//! USN journal's records, folded per file by `diskdome_platform::usn`, go through the tree's edits (`edit.rs`).

use std::collections::HashMap;

use crate::{Entry, NONE, Tree, flag};

/// What one MFT record is now. A change carries the record's end state, not a difference, so a change applied twice (one
/// the scan already saw) leaves the tree as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileChange {
    /// The record's file or folder is gone.
    Gone { record: u64 },
    /// The record's folder, name and attributes now ([`crate::attr`]); `stat` its sizes and dates when Windows could
    /// tell (a standard user cannot open every file), otherwise the tree keeps the ones it has. An empty `name` is one
    /// Windows did not give: the entry keeps its own.
    Now {
        record: u64,
        parent: u64,
        name: String,
        dir: bool,
        attrs: u16,
        stat: Option<Stat>,
    },
}

/// A file's sizes and dates as Windows reports them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stat {
    pub size: u64,
    /// Size on disk, bytes.
    pub alloc: u64,
    /// Last modification, Unix seconds.
    pub mtime: u32,
    /// Creation, Unix seconds.
    pub ctime: u32,
}

/// What a batch did to the tree: the slots added, removed and changed.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Applied {
    pub added: Vec<u32>,
    pub removed: Vec<u32>,
    pub changed: Vec<u32>,
    /// Changes left out because their folder is not in the tree (or Windows gave no name for a new entry): the view
    /// misses them until the next scan.
    pub missed: usize,
}

/// Which slot holds each MFT record. A record of the scan is its own slot (the scanner's index is the record number); a
/// record created since takes a new slot at the end ([`Tree::insert`]), remembered here.
#[derive(Debug, Default)]
pub struct Records {
    /// Records the scan read: the slots from here on are extra hard links and entries added since.
    scanned: u64,
    added: HashMap<u64, u32>,
}

impl Records {
    /// For a tree whose scan read `scanned` MFT records (`ScanReport::records`).
    pub fn new(scanned: u64) -> Self {
        Self {
            scanned,
            added: HashMap::new(),
        }
    }

    /// The linked slot of `record`, if the tree has one.
    fn slot(&self, tree: &Tree, record: u64) -> Option<u32> {
        let slot = match self.added.get(&record) {
            Some(&slot) => slot,
            None if record < self.scanned => u32::try_from(record).ok()?,
            None => return None,
        };
        tree.flags
            .get(slot as usize)
            .is_some_and(|f| f & flag::LINKED != 0)
            .then_some(slot)
    }
}

/// Applies `changes` in order. A change whose folder comes later in the batch (a file moved into a folder created after
/// it changed) waits for the next pass.
pub fn apply(tree: &mut Tree, records: &mut Records, changes: &[FileChange]) -> Applied {
    let mut applied = Applied::default();
    let mut waiting: Vec<&FileChange> = changes.iter().collect();
    loop {
        let before = waiting.len();
        waiting.retain(|change| !apply_one(tree, records, change, &mut applied));
        if waiting.is_empty() || waiting.len() == before {
            break;
        }
    }
    applied.missed = waiting.len();
    applied
}

/// Applies one change; `false` when it must wait for its folder.
fn apply_one(
    tree: &mut Tree,
    records: &mut Records,
    change: &FileChange,
    applied: &mut Applied,
) -> bool {
    match change {
        FileChange::Gone { record } => {
            if let Some(slot) = records.slot(tree, *record) {
                tree.remove(slot);
                applied.removed.push(slot);
            }
            records.added.remove(record);
            true
        }
        FileChange::Now {
            record,
            parent,
            name,
            dir,
            attrs,
            stat,
        } => {
            let Some(folder) = records.slot(tree, *parent).filter(|&p| tree.is_dir(p)) else {
                return false;
            };
            let found = records.slot(tree, *record);
            if let Some(slot) = found.filter(|&slot| tree.is_dir(slot) == *dir) {
                update(tree, slot, folder, name, *attrs, *stat);
                applied.changed.push(slot);
                return true;
            }
            if name.is_empty() {
                return false;
            }
            // The record now holds the other kind (a file where a folder was): the old entry leaves.
            if let Some(slot) = found {
                tree.remove(slot);
                applied.removed.push(slot);
            }
            let slot = add(tree, folder, name, *dir, *attrs, *stat);
            if slot != NONE {
                records.added.insert(*record, slot);
                applied.added.push(slot);
            }
            true
        }
    }
}

/// Brings entry `slot` to its record's state: its folder, its name, then what it holds.
fn update(tree: &mut Tree, slot: u32, folder: u32, name: &str, attrs: u16, stat: Option<Stat>) {
    if slot != tree.root {
        if tree.parent[slot as usize] != folder {
            tree.move_to(slot, folder);
        }
        if !name.is_empty() && tree.name(slot) != name {
            tree.rename(slot, name);
        }
    }
    let k = slot as usize;
    let now = (tree.size[k], tree.alloc[k], tree.mtime[k], tree.attrs[k]);
    let wanted = match stat {
        Some(s) => (s.size, clusters(tree, s.alloc), s.mtime, attrs),
        None => (now.0, now.1, now.2, attrs),
    };
    if wanted != now {
        let (size, alloc, mtime, attrs) = wanted;
        tree.set_own(slot, size, alloc, mtime, attrs);
    }
}

/// Adds a new entry under `folder`; `NONE` when the tree refuses it.
fn add(tree: &mut Tree, folder: u32, name: &str, dir: bool, attrs: u16, stat: Option<Stat>) -> u32 {
    let stat = stat.unwrap_or_default();
    let name_off = tree.names.push(name.as_bytes());
    let alloc = clusters(tree, stat.alloc);
    tree.insert(
        folder,
        Entry {
            name_off,
            name_len: u16::try_from(name.len()).unwrap_or(u16::MAX),
            parent: folder,
            size: stat.size,
            alloc,
            mtime: stat.mtime,
            ctime: stat.ctime,
            flags: if dir { flag::DIR } else { 0 },
            attrs,
            security: 0,
        },
    )
}

/// `bytes` on disk in the tree's clusters.
fn clusters(tree: &Tree, bytes: u64) -> u32 {
    u32::try_from(bytes.div_ceil(u64::from(tree.cluster_size.max(1)))).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::{Applied, FileChange, Records, Stat, apply};
    use crate::testing::add;
    use crate::{Tree, attr};

    /// Slots (= records): 0 the root, 1 folder `a`, 2 file `a\x.txt` of 10 bytes, 3 folder `b`.
    fn drive() -> (Tree, Records) {
        let mut t = Tree {
            cluster_size: 1,
            ..Tree::default()
        };
        let root = add(&mut t, ".", 0, 0, true);
        let a = add(&mut t, "a", root, 0, true);
        add(&mut t, "x.txt", a, 10, false);
        add(&mut t, "b", root, 0, true);
        t.finish(root);
        let records = Records::new(t.len() as u64);
        (t, records)
    }

    fn now(record: u64, parent: u64, name: &str, size: u64) -> FileChange {
        FileChange::Now {
            record,
            parent,
            name: name.to_string(),
            dir: false,
            attrs: 0,
            stat: Some(Stat {
                size,
                alloc: size,
                ..Stat::default()
            }),
        }
    }

    fn folder(record: u64, parent: u64, name: &str) -> FileChange {
        FileChange::Now {
            record,
            parent,
            name: name.to_string(),
            dir: true,
            attrs: 0,
            stat: None,
        }
    }

    /// Size, clusters and files of slot `i`.
    fn totals(t: &Tree, i: u32) -> (u64, u32, Option<u32>) {
        (t.size[i as usize], t.alloc[i as usize], t.files_inside(i))
    }

    #[test]
    fn a_new_file_raises_its_folders_once_even_when_applied_twice() {
        let (mut t, mut records) = drive();
        let batch = [now(9, 3, "y.bin", 5)];
        let first = apply(&mut t, &mut records, &batch);
        assert_eq!(first.added.len(), 1);
        let y = first.added[0];
        assert_eq!(t.name(y), "y.bin");
        assert_eq!(t.parent[y as usize], 3);
        assert_eq!(totals(&t, 3), (5, 5, Some(1)));
        assert_eq!(totals(&t, 0), (15, 15, Some(2)));

        let again = apply(&mut t, &mut records, &batch);
        assert_eq!(again.added, Vec::<u32>::new());
        assert_eq!(again.changed, vec![y], "the record's slot is remembered");
        assert_eq!(totals(&t, 0), (15, 15, Some(2)));
    }

    #[test]
    fn a_gone_file_lowers_its_folders_and_an_unknown_one_is_ignored() {
        let (mut t, mut records) = drive();
        let done = apply(
            &mut t,
            &mut records,
            &[
                FileChange::Gone { record: 2 },
                FileChange::Gone { record: 40 },
            ],
        );
        assert_eq!(done.removed, vec![2]);
        assert_eq!(totals(&t, 1), (0, 0, Some(0)));
        assert_eq!(totals(&t, 0), (0, 0, Some(0)));
        assert_eq!(t.children(1), &[] as &[u32]);
    }

    #[test]
    fn a_rename_and_a_move_follow_the_record() {
        let (mut t, mut records) = drive();
        let done = apply(&mut t, &mut records, &[now(2, 3, "z.txt", 10)]);
        assert_eq!(done.changed, vec![2]);
        assert_eq!(t.parent[2], 3);
        assert_eq!(t.name(2), "z.txt");
        assert_eq!(totals(&t, 1), (0, 0, Some(0)));
        assert_eq!(totals(&t, 3), (10, 10, Some(1)));
        assert_eq!(totals(&t, 0), (10, 10, Some(1)));
    }

    #[test]
    fn a_new_size_changes_every_folder_above() {
        let (mut t, mut records) = drive();
        apply(&mut t, &mut records, &[now(2, 1, "x.txt", 25)]);
        assert_eq!(totals(&t, 2), (25, 25, None));
        assert_eq!(totals(&t, 1), (25, 25, Some(1)));
        assert_eq!(totals(&t, 0), (25, 25, Some(1)));
    }

    #[test]
    fn without_sizes_the_entry_keeps_its_own_and_takes_the_attributes() {
        let (mut t, mut records) = drive();
        let change = FileChange::Now {
            record: 2,
            parent: 1,
            name: String::new(),
            dir: false,
            attrs: attr::HIDDEN,
            stat: None,
        };
        apply(&mut t, &mut records, &[change]);
        assert_eq!(t.name(2), "x.txt", "no name given: the entry keeps its own");
        assert_eq!(t.attrs[2], attr::HIDDEN);
        assert_eq!(totals(&t, 0), (10, 10, Some(1)));
    }

    #[test]
    fn a_change_waits_for_a_folder_created_later_in_the_batch() {
        let (mut t, mut records) = drive();
        // The file changed first, then its new folder was created and it moved in.
        let done = apply(
            &mut t,
            &mut records,
            &[now(2, 20, "x.txt", 10), folder(20, 3, "new")],
        );
        assert_eq!(done.missed, 0);
        let new = done.added[0];
        assert_eq!(t.parent[2], new);
        assert_eq!(t.parent[new as usize], 3);
        assert_eq!(totals(&t, 3), (10, 10, Some(1)));
    }

    #[test]
    fn a_record_used_again_gets_a_new_slot() {
        let (mut t, mut records) = drive();
        let done = apply(
            &mut t,
            &mut records,
            &[FileChange::Gone { record: 2 }, now(2, 3, "other.dat", 7)],
        );
        assert_eq!(done.removed, vec![2]);
        let other = done.added[0];
        assert_ne!(other, 2);
        let later = apply(&mut t, &mut records, &[now(2, 3, "other.dat", 9)]);
        assert_eq!(later.changed, vec![other]);
        assert_eq!(totals(&t, 0), (9, 9, Some(1)));
    }

    #[test]
    fn a_file_where_a_folder_was_replaces_it() {
        let (mut t, mut records) = drive();
        let done = apply(&mut t, &mut records, &[now(3, 0, "b", 4)]);
        assert_eq!(done.removed, vec![3]);
        assert_eq!(done.added.len(), 1);
        assert!(!t.is_dir(done.added[0]));
        assert_eq!(totals(&t, 0), (14, 14, Some(2)));
    }

    #[test]
    fn a_change_outside_the_tree_is_counted_as_missed() {
        let (mut t, mut records) = drive();
        let done = apply(&mut t, &mut records, &[now(30, 99, "lost.txt", 3)]);
        assert_eq!(
            done,
            Applied {
                missed: 1,
                ..Applied::default()
            }
        );
        assert_eq!(totals(&t, 0), (10, 10, Some(1)));
    }
}
