//! The tree model and its access: one array per field, indexed by entry (`docs/architecture.md`, data model).

use crate::{Derived, Names, Side, VolumeFacts, flag};

/// `Tree::security` value for a security descriptor number that does not fit in 16 bits.
pub const SECURITY_OTHER: u16 = u16::MAX;

/// The cluster size of a new tree until its scanner sets the volume's, and of a source that does not know its own
/// (NTFS's default).
pub const DEFAULT_CLUSTER_SIZE: u32 = 4096;

/// Writes, from the one list of [`Tree`]'s per-entry arrays below (name, element type, empty value), the code in this
/// crate that touches each of them: [`Entry`], [`EntrySlots`], `with_slots`, `reserve_exact`, `push`, the arrays'
/// share of `heap_bytes`, the edits' growth and the scan's chunked borrow. A field added to the list reaches them all;
/// one added to `Tree` alone fails to compile in `with_slots`. Not covered: the elevated hand-over
/// (`crates/platform/src/elevated/handover.rs`) lists the arrays by hand, and its `read_tree` ends with
/// `..Tree::default()`, so a new field compiles there and arrives empty from the elevated scan.
macro_rules! per_entry_arrays {
    ($($(#[$attr:meta])* $field:ident: $ty:ty = $empty:expr,)*) => {
        /// One entry, for [`Tree::push`].
        #[derive(Debug, Clone, Copy, Default)]
        pub struct Entry {
            $($(#[$attr])* pub $field: $ty,)*
        }

        /// One range of entries of every per-entry array of a [`Tree`], borrowed at once: a scan thread writes its
        /// chunk's records into it ([`Tree::entry_chunks_mut`]).
        pub struct EntrySlots<'a> {
            $($(#[$attr])* pub $field: &'a mut [$ty],)*
        }

        impl Tree {
            /// A tree with `len` empty slots.
            pub fn with_slots(len: usize) -> Self {
                Self {
                    $($field: vec![$empty; len],)*
                    names: Names::default(),
                    cluster_size: DEFAULT_CLUSTER_SIZE,
                    child_start: Vec::new(),
                    child_end: Vec::new(),
                    children: Vec::new(),
                    files: Vec::new(),
                    root: 0,
                    derived: Derived::default(),
                    generation: 0,
                    side: Side::default(),
                    volume: None,
                }
            }

            /// Makes room for `extra` more entries without growing the arrays by doubling.
            pub fn reserve_exact(&mut self, extra: usize) {
                $(self.$field.reserve_exact(extra);)*
            }

            /// Appends an entry and returns its index.
            pub fn push(&mut self, e: Entry) -> u32 {
                let index = u32::try_from(self.flags.len()).unwrap_or(NONE);
                $(self.$field.push(e.$field);)*
                index
            }

            /// The per-entry arrays' share of [`Tree::heap_bytes`] (capacity, not length).
            fn entry_heap_bytes(&self) -> usize {
                let mut bytes = 0;
                $(bytes += self.$field.capacity() * std::mem::size_of::<$ty>();)*
                bytes
            }

            /// Makes room for `extra` more entries the way the edits grow ([`crate::edit::grow`]).
            pub(crate) fn grow_entries(&mut self, extra: usize) {
                $(crate::edit::grow(&mut self.$field, extra);)*
            }

            /// Every per-entry array cut into ranges of `per_chunk` entries (the last one shorter), each range of every
            /// array borrowed together. Panics if `per_chunk` is 0, as `chunks_mut` does.
            pub fn entry_chunks_mut(&mut self, per_chunk: usize) -> impl Iterator<Item = EntrySlots<'_>> {
                $(let mut $field = self.$field.chunks_mut(per_chunk);)*
                std::iter::from_fn(move || Some(EntrySlots { $($field: $field.next()?,)* }))
            }
        }
    };
}

per_entry_arrays! {
    name_off: u32 = 0,
    name_len: u16 = 0,
    parent: u32 = NONE,
    size: u64 = 0,
    /// Clusters.
    alloc: u32 = 0,
    mtime: u32 = 0,
    ctime: u32 = 0,
    flags: u8 = 0,
    attrs: u16 = 0,
    security: u16 = 0,
}

/// Sentinel for "no entry" in `u32` index arrays.
pub const NONE: u32 = u32::MAX;

/// `bytes` on disk in clusters of `cluster_size` bytes, the last one partly used; the inverse of
/// [`Tree::alloc_bytes`]. A cluster size of 0 counts bytes; a count beyond `u32` saturates.
#[inline]
pub fn clusters(bytes: u64, cluster_size: u32) -> u32 {
    u32::try_from(bytes.div_ceil(u64::from(cluster_size.max(1)))).unwrap_or(u32::MAX)
}

/// The scanned tree.
///
/// Every `Vec` indexed by entry has the same length (`len()`); `child_start` has one more element, `child_end` none
/// until the first edit.
#[derive(Debug, Default)]
pub struct Tree {
    /// Every name, UTF-8.
    pub names: Names,
    pub name_off: Vec<u32>,
    pub name_len: Vec<u16>,
    /// Parent entry; the root is its own parent.
    pub parent: Vec<u32>,
    /// Logical size (folders: the sum of everything below, after `finish`).
    pub size: Vec<u64>,
    /// Size on disk in clusters of `cluster_size` bytes (folders: the sum of everything below, after
    /// `finish`). An NTFS volume has at most 2^32 clusters, so a `u32` holds a whole drive.
    pub alloc: Vec<u32>,
    pub cluster_size: u32,
    /// Last modification, Unix seconds (seconds, not minutes: equal to what Explorer shows).
    pub mtime: Vec<u32>,
    /// Creation, Unix seconds, encoded as `mtime` (NTFS: `$STANDARD_INFORMATION`'s, the one Explorer shows).
    pub ctime: Vec<u32>,
    pub flags: Vec<u8>,
    /// File attributes, see [`crate::attr`].
    pub attrs: Vec<u16>,
    /// Number of the file's security descriptor (NTFS `security_id`), [`SECURITY_OTHER`] above 16 bits.
    /// The owner is resolved from it later, through a table of descriptors.
    pub security: Vec<u16>,
    /// CSR: the children of entry `i` are `children[child_start[i]..child_end[i]]`, and `child_start[i + 1]` stands for
    /// `child_end[i]` while `child_end` is empty. Read through [`Tree::children`].
    pub child_start: Vec<u32>,
    /// Empty while every list ends where the next begins (after [`Tree::finish`]); the first edit of a list fills it
    /// (`crates/core/src/edit.rs`), so a scan that is never edited pays nothing for it.
    pub child_end: Vec<u32>,
    pub children: Vec<u32>,
    /// The files inside each folder, at every level (`docs/screens.md` § 4.9, Files), counted by [`Tree::finish`]; 0
    /// for a file. Empty before `finish`, like `child_start`; read through [`Tree::files_inside`].
    pub files: Vec<u32>,
    pub root: u32,
    /// The folders in breadth-first order, the files' extension numbers and the extra hard links, built on first use,
    /// kept right by the edits; [`Tree::finish`] drops them.
    pub derived: Derived,
    /// Bumped by every edit and every [`Tree::finish`]: a reader that kept numbers of the tree compares it to know they
    /// are stale. Read through [`Tree::generation`].
    pub generation: u64,
    /// Rare data from the MFT (owners, links, downloads, streams, folder references), empty for a walk
    /// (`crates/core/src/side.rs`).
    pub side: Side,
    /// The volume's facts, read by the elevated scanner; `None` for a walk.
    pub volume: Option<VolumeFacts>,
}

/// A tree the interface edits while workers read it: the workers read under the read lock, each edit takes the write
/// lock for its own few microseconds (`docs/decisions.md`).
pub type SharedTree = std::sync::Arc<std::sync::RwLock<Tree>>;

impl Tree {
    /// Number of slots (present or not).
    pub fn len(&self) -> usize {
        self.flags.len()
    }

    pub fn is_empty(&self) -> bool {
        self.flags.is_empty()
    }

    /// Size on disk of entry `i` in bytes.
    pub fn alloc_bytes(&self, i: u32) -> u64 {
        u64::from(self.alloc[i as usize]) * u64::from(self.cluster_size)
    }

    /// The name of entry `i` (empty if the bytes are not valid UTF-8, which a scanner never writes).
    pub fn name(&self, i: u32) -> &str {
        std::str::from_utf8(self.name_bytes(i)).unwrap_or("")
    }

    /// The name of entry `i` as stored, UTF-8 bytes.
    #[inline]
    pub fn name_bytes(&self, i: u32) -> &[u8] {
        self.names
            .get(self.name_off[i as usize], self.name_len[i as usize])
    }

    pub fn is_dir(&self, i: u32) -> bool {
        self.flags[i as usize] & flag::DIR != 0
    }

    /// Whether `i` is a slot of this tree (present or not): the check before reading an index kept from elsewhere.
    pub fn contains(&self, i: u32) -> bool {
        (i as usize) < self.len()
    }

    /// The folder holding entry `i`; the root for an index past the end.
    pub fn parent_or_root(&self, i: u32) -> u32 {
        self.parent.get(i as usize).copied().unwrap_or(self.root)
    }

    /// The folder a view of entry `i` opens: `i` itself for a folder, the folder holding it for a file.
    pub fn folder_of(&self, i: u32) -> u32 {
        if self.is_dir(i) {
            i
        } else {
            self.parent_or_root(i)
        }
    }

    /// The children of entry `i` (empty before `finish`).
    pub fn children(&self, i: u32) -> &[u32] {
        let i = i as usize;
        let end = if self.child_end.is_empty() {
            self.child_start.get(i + 1)
        } else {
            self.child_end.get(i)
        };
        match (self.child_start.get(i), end) {
            (Some(&start), Some(&end)) => &self.children[start as usize..end as usize],
            (Some(_), None) | (None, Some(_)) | (None, None) => &[],
        }
    }

    /// Bumped by every edit and every [`Tree::finish`].
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The files inside folder `i`, at every level; `None` for a file (`docs/screens.md` § 4.3: a file has no file
    /// count) and before `finish`.
    pub fn files_inside(&self, i: u32) -> Option<u32> {
        if !self.is_dir(i) {
            return None;
        }
        self.files.get(i as usize).copied()
    }

    /// Entry `i`, its parent, and so on up to the root, which comes last. Stops early at [`NONE`] (an entry not linked
    /// to the root) and after `len()` entries, so a damaged parent chain that loops cannot hang a caller.
    #[inline]
    pub fn ancestors(&self, i: u32) -> impl Iterator<Item = u32> + '_ {
        let up = move |&node: &u32| {
            if node == self.root {
                return None;
            }
            self.parent
                .get(node as usize)
                .copied()
                .filter(|&parent| parent != NONE)
        };
        std::iter::successors((i != NONE).then_some(i), up).take(self.len())
    }

    /// The path of entry `i` below the root, with `separator` between names (the root's own name is
    /// not included). Walks up the parents: nothing stores full paths.
    pub fn path(&self, i: u32, separator: char) -> String {
        let chain: Vec<u32> = self.ancestors(i).take_while(|&n| n != self.root).collect();
        let mut out = String::new();
        for (k, node) in chain.iter().rev().enumerate() {
            if k > 0 {
                out.push(separator);
            }
            out.push_str(self.name(*node));
        }
        out
    }

    /// Bytes held by the model's arrays (capacity, not length): the number the memory budget is
    /// about.
    pub fn heap_bytes(&self) -> usize {
        self.names.heap_bytes()
            + self.entry_heap_bytes()
            + self.child_start.capacity() * 4
            + self.child_end.capacity() * 4
            + self.children.capacity() * 4
            + self.files.capacity() * 4
            + self.derived.heap_bytes()
            + self.side.heap_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::{Entry, NONE, Tree, clusters};
    use crate::flag;

    /// Slots: 0 the root (its own parent), 1 below it, 2 below 1, 3 an orphan.
    fn chain() -> Tree {
        let mut t = Tree::default();
        for parent in [0, 0, 1, NONE] {
            t.push(Entry {
                parent,
                ..Entry::default()
            });
        }
        t
    }

    #[test]
    fn the_ancestors_go_from_the_entry_up_to_the_root() {
        let t = chain();
        assert_eq!(t.ancestors(2).collect::<Vec<_>>(), [2, 1, 0]);
        assert_eq!(t.ancestors(0).collect::<Vec<_>>(), [0]);
        assert_eq!(
            t.ancestors(3).collect::<Vec<_>>(),
            [3],
            "an orphan stops at NONE"
        );
        assert_eq!(t.ancestors(NONE).count(), 0);
    }

    #[test]
    fn the_ancestors_of_a_parent_loop_stop_after_len_entries() {
        let mut t = chain();
        // 1 and 2 are each other's parent: the walk never reaches the root.
        t.parent[1] = 2;
        assert_eq!(t.ancestors(2).count(), t.len());
    }

    #[test]
    fn a_slot_past_the_end_is_not_in_the_tree() {
        let t = chain();
        assert!(t.contains(3));
        assert!(!t.contains(4));
        assert!(!t.contains(NONE));
    }

    #[test]
    fn the_parent_past_the_end_is_the_root() {
        let t = chain();
        assert_eq!(t.parent_or_root(2), 1);
        assert_eq!(t.parent_or_root(3), NONE, "an orphan keeps its broken link");
        assert_eq!(t.parent_or_root(9), t.root);
    }

    #[test]
    fn a_folder_opens_itself_and_a_file_its_folder() {
        let mut t = chain();
        t.flags[1] |= flag::DIR;
        assert_eq!(t.folder_of(1), 1);
        assert_eq!(t.folder_of(2), 1);
    }

    #[test]
    fn bytes_become_clusters_rounded_up() {
        assert_eq!(clusters(0, 4096), 0);
        assert_eq!(clusters(1, 4096), 1);
        assert_eq!(clusters(4096, 4096), 1);
        assert_eq!(clusters(4097, 4096), 2);
        assert_eq!(clusters(10, 0), 10, "a cluster size of 0 counts bytes");
        assert_eq!(clusters(u64::MAX, 1), u32::MAX, "saturates");
    }

    #[test]
    fn an_entry_keeps_its_creation_time_beside_its_modification_time() {
        let mut t = Tree::default();
        let i = t.push(Entry {
            mtime: 1_700_000_000,
            ctime: 1_600_000_000,
            ..Entry::default()
        });
        assert_eq!(t.mtime[i as usize], 1_700_000_000);
        assert_eq!(t.ctime[i as usize], 1_600_000_000);
    }

    #[test]
    fn the_creation_time_costs_four_bytes_per_entry() {
        let mut t = Tree::with_slots(10);
        let with = t.heap_bytes();
        t.ctime = Vec::new();
        assert_eq!(with - t.heap_bytes(), 10 * 4);
    }

    #[test]
    fn the_entry_arrays_cost_35_bytes_per_entry() {
        // name_off 4, name_len 2, parent 4, size 8, alloc 4, mtime 4, ctime 4, flags 1, attrs 2, security 2.
        const PER_ENTRY: usize = 35;
        assert_eq!(
            Tree::with_slots(10).heap_bytes() - Tree::with_slots(0).heap_bytes(),
            10 * PER_ENTRY
        );
    }

    #[test]
    fn the_entry_chunks_cut_every_array_at_the_same_entries() {
        let mut t = Tree::with_slots(5);
        let lens: Vec<usize> = t.entry_chunks_mut(2).map(|c| c.flags.len()).collect();
        assert_eq!(lens, [2, 2, 1]);
        if let Some(last) = t.entry_chunks_mut(2).nth(2) {
            last.size[0] = 7;
            last.parent[0] = 3;
        }
        assert_eq!(t.size[4], 7);
        assert_eq!(t.parent[4], 3);
        assert_eq!(t.parent[3], NONE, "an empty slot has no parent");
    }
}
