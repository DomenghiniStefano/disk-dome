//! The flat hand-over format of a scanned tree: what the elevated scanner writes into shared memory and the interface
//! reads back (`docs/architecture.md` › Administrator rights). Pure Rust with no OS call, so it is tested everywhere.
//!
//! Little-endian. A header (magic, version, root, cluster size, then the four lengths), then every array of the
//! [`Tree`] one after the other, each starting on a multiple of 8 bytes: the names as one UTF-8 block, `name_off`,
//! `name_len`, `parent`, `size`, `alloc`, `mtime`, `ctime`, `flags`, `attrs`, `security`, `child_start`, `children`,
//! `files` (as long as the entries once the tree is finished, empty before, like `child_start`). The reader trusts nothing: every length and offset is checked against the bytes before anything is allocated, and
//! every index against its array before the tree is handed out.

use diskdome_core::{Derived, NONE, Names, Tree, flag};

const MAGIC: u32 = u32::from_le_bytes(*b"DDtr");
/// 2: `ctime` after `mtime`; 3: `files` after `children`.
const VERSION: u32 = 3;
/// Every array starts on a multiple of this.
const ALIGN: usize = 8;
/// Magic, version, root and cluster size (`u32`), then entries, names, child starts and children (`u64`).
const HEADER: usize = 4 * 4 + 4 * 8;
/// The header's fields, at these byte offsets.
const AT_MAGIC: usize = 0;
const AT_VERSION: usize = 4;
const AT_ROOT: usize = 8;
const AT_CLUSTER: usize = 12;
const AT_ENTRIES: usize = 16;
const AT_NAMES: usize = 24;
const AT_CHILD_START: usize = 32;
const AT_CHILDREN: usize = 40;
/// The arrays after the header.
const FIELDS: usize = 14;

/// Why a hand-over could not be written or read. Codes only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandoverError {
    /// Fewer bytes than the header and its lengths announce.
    Truncated,
    /// Not a DiskDome tree.
    BadMagic,
    /// A tree written by another version of the format.
    BadVersion,
    /// A length too large to be held in memory.
    Overflow,
    /// An index that points outside its array.
    BadIndex,
    /// Writing: the output is smaller than [`encoded_len`], or the tree's arrays differ in length.
    BadTree,
}

/// A fixed-width little-endian number of the format.
trait Le: Copy {
    const WIDTH: usize;
    /// Writes `self` into `out`, exactly `WIDTH` bytes.
    fn put(self, out: &mut [u8]);
    /// Reads one from `bytes`, exactly `WIDTH` bytes.
    fn get(bytes: &[u8]) -> Self;
}

macro_rules! le {
    ($($t:ty),*) => {$(
        impl Le for $t {
            const WIDTH: usize = size_of::<$t>();
            fn put(self, out: &mut [u8]) {
                out.copy_from_slice(&self.to_le_bytes());
            }
            fn get(bytes: &[u8]) -> Self {
                let mut b = [0u8; size_of::<$t>()];
                b.copy_from_slice(bytes);
                <$t>::from_le_bytes(b)
            }
        }
    )*};
}

le!(u8, u16, u32, u64);

/// How many elements each array holds.
struct Lengths {
    entries: usize,
    names: usize,
    child_start: usize,
    children: usize,
}

impl Lengths {
    /// The tree's lengths, `None` if its per-entry arrays differ or its indices could not be `u32`.
    fn of(tree: &Tree) -> Option<Self> {
        let n = tree.len();
        let per_entry = [
            tree.name_off.len(),
            tree.name_len.len(),
            tree.parent.len(),
            tree.size.len(),
            tree.alloc.len(),
            tree.mtime.len(),
            tree.ctime.len(),
            tree.attrs.len(),
            tree.security.len(),
        ];
        let starts_ok = tree.child_start.is_empty() || tree.child_start.len() == n + 1;
        let lengths = Self {
            entries: n,
            names: tree.names.len(),
            child_start: tree.child_start.len(),
            children: tree.children.len(),
        };
        let files_ok = tree.files.len() == lengths.files();
        (per_entry.iter().all(|&len| len == n) && starts_ok && files_ok && n < NONE as usize)
            .then_some(lengths)
    }

    /// The file counts: one per entry once the tree is finished (it has child starts), none before.
    fn files(&self) -> usize {
        if self.child_start == 0 {
            0
        } else {
            self.entries
        }
    }
}

/// Where each array lies, `(byte offset, byte length)` in the order of the module's doc, and the total length;
/// `None` when a length overflows.
fn layout(l: &Lengths) -> Option<([(usize, usize); FIELDS], usize)> {
    let counts = [
        (l.names, u8::WIDTH),
        (l.entries, u32::WIDTH),
        (l.entries, u16::WIDTH),
        (l.entries, u32::WIDTH),
        (l.entries, u64::WIDTH),
        (l.entries, u32::WIDTH),
        (l.entries, u32::WIDTH),
        (l.entries, u32::WIDTH),
        (l.entries, u8::WIDTH),
        (l.entries, u16::WIDTH),
        (l.entries, u16::WIDTH),
        (l.child_start, u32::WIDTH),
        (l.children, u32::WIDTH),
        (l.files(), u32::WIDTH),
    ];
    let mut fields = [(0, 0); FIELDS];
    let mut at = HEADER;
    for (field, (count, width)) in fields.iter_mut().zip(counts) {
        let bytes = count.checked_mul(width)?;
        *field = (at, bytes);
        at = at.checked_add(bytes)?.checked_next_multiple_of(ALIGN)?;
    }
    Some((fields, at))
}

/// Bytes [`write_tree`] needs for `tree`; `None` if its arrays differ in length or it does not fit in memory.
pub fn encoded_len(tree: &Tree) -> Option<usize> {
    layout(&Lengths::of(tree)?).map(|(_, total)| total)
}

fn put_array<T: Le>(out: &mut [u8], (at, bytes): (usize, usize), values: &[T]) {
    for (dst, v) in out[at..at + bytes].chunks_exact_mut(T::WIDTH).zip(values) {
        v.put(dst);
    }
}

fn get_array<T: Le>(bytes: &[u8], (at, len): (usize, usize)) -> Vec<T> {
    bytes[at..at + len]
        .chunks_exact(T::WIDTH)
        .map(T::get)
        .collect()
}

/// Writes `tree` into the first [`encoded_len`] bytes of `out`.
pub fn write_tree(tree: &Tree, out: &mut [u8]) -> Result<(), HandoverError> {
    let l = Lengths::of(tree).ok_or(HandoverError::BadTree)?;
    let (f, total) = layout(&l).ok_or(HandoverError::Overflow)?;
    let out = out.get_mut(..total).ok_or(HandoverError::BadTree)?;
    MAGIC.put(&mut out[AT_MAGIC..AT_MAGIC + 4]);
    VERSION.put(&mut out[AT_VERSION..AT_VERSION + 4]);
    tree.root.put(&mut out[AT_ROOT..AT_ROOT + 4]);
    tree.cluster_size.put(&mut out[AT_CLUSTER..AT_CLUSTER + 4]);
    for (at, len) in [
        (AT_ENTRIES, l.entries),
        (AT_NAMES, l.names),
        (AT_CHILD_START, l.child_start),
        (AT_CHILDREN, l.children),
    ] {
        (len as u64).put(&mut out[at..at + 8]);
    }
    // The pages laid end to end keep every global offset: a page starts where the previous one ends.
    let (at, len) = f[0];
    for (dst, b) in out[at..at + len].iter_mut().zip(tree.names.bytes()) {
        *dst = b;
    }
    put_array(out, f[1], &tree.name_off);
    put_array(out, f[2], &tree.name_len);
    put_array(out, f[3], &tree.parent);
    put_array(out, f[4], &tree.size);
    put_array(out, f[5], &tree.alloc);
    put_array(out, f[6], &tree.mtime);
    put_array(out, f[7], &tree.ctime);
    put_array(out, f[8], &tree.flags);
    put_array(out, f[9], &tree.attrs);
    put_array(out, f[10], &tree.security);
    put_array(out, f[11], &tree.child_start);
    put_array(out, f[12], &tree.children);
    put_array(out, f[13], &tree.files);
    Ok(())
}

/// Reads a tree written by [`write_tree`], checking every length, offset and index first.
pub fn read_tree(bytes: &[u8]) -> Result<Tree, HandoverError> {
    let head = bytes.get(..HEADER).ok_or(HandoverError::Truncated)?;
    if u32::get(&head[AT_MAGIC..AT_MAGIC + 4]) != MAGIC {
        return Err(HandoverError::BadMagic);
    }
    if u32::get(&head[AT_VERSION..AT_VERSION + 4]) != VERSION {
        return Err(HandoverError::BadVersion);
    }
    let count = |at: usize| {
        usize::try_from(u64::get(&head[at..at + 8])).map_err(|_| HandoverError::Overflow)
    };
    let l = Lengths {
        entries: count(AT_ENTRIES)?,
        names: count(AT_NAMES)?,
        child_start: count(AT_CHILD_START)?,
        children: count(AT_CHILDREN)?,
    };
    // `Names` counts its bytes in a `u32`, and an index must stay below `NONE`.
    if l.names > u32::MAX as usize || l.entries >= NONE as usize {
        return Err(HandoverError::Overflow);
    }
    let (f, total) = layout(&l).ok_or(HandoverError::Overflow)?;
    if total > bytes.len() {
        return Err(HandoverError::Truncated);
    }
    let mut names = Names::default();
    let (at, len) = f[0];
    names.push_page(bytes[at..at + len].to_vec());
    let tree = Tree {
        names,
        name_off: get_array(bytes, f[1]),
        name_len: get_array(bytes, f[2]),
        parent: get_array(bytes, f[3]),
        size: get_array(bytes, f[4]),
        alloc: get_array(bytes, f[5]),
        cluster_size: u32::get(&head[AT_CLUSTER..AT_CLUSTER + 4]),
        mtime: get_array(bytes, f[6]),
        ctime: get_array(bytes, f[7]),
        flags: get_array(bytes, f[8]),
        attrs: get_array(bytes, f[9]),
        security: get_array(bytes, f[10]),
        child_start: get_array(bytes, f[11]),
        children: get_array(bytes, f[12]),
        files: get_array(bytes, f[13]),
        root: u32::get(&head[AT_ROOT..AT_ROOT + 4]),
        derived: Derived::default(),
    };
    check_indices(&tree)?;
    Ok(tree)
}

/// Every index the tree's methods follow points inside its array, so no access panics later. Names need no check:
/// `Names::get` answers an empty name out of range.
fn check_indices(tree: &Tree) -> Result<(), HandoverError> {
    let n = tree.len();
    let inside = |i: u32| (i as usize) < n;
    let starts_ok = match tree.child_start.last() {
        None => true,
        Some(&last) => {
            tree.child_start.len() == n + 1
                && tree.child_start.windows(2).all(|w| w[0] <= w[1])
                && last as usize <= tree.children.len()
        }
    };
    let ok = inside(tree.root)
        && starts_ok
        && tree.children.iter().all(|&c| inside(c))
        && tree.parent.iter().all(|&p| p == NONE || inside(p))
        && is_a_tree(tree);
    if ok {
        Ok(())
    } else {
        Err(HandoverError::BadIndex)
    }
}

/// Every child is listed once, in its own parent's list, and the root in none: no walk from the root can loop or
/// visit a subtree twice. Every entry flagged linked is the root or listed: the model reads a linked entry's parent as
/// an index (a filter's folder bits), and an unlisted one may have none. Call it once the indices are known to be
/// inside their arrays.
fn is_a_tree(tree: &Tree) -> bool {
    let mut listed = vec![false; tree.len()];
    let listed_once = (0..tree.len() as u32).all(|p| {
        tree.children(p).iter().all(|&c| {
            let first = !std::mem::replace(&mut listed[c as usize], true);
            first && c != tree.root && tree.parent[c as usize] == p
        })
    });
    listed_once
        && tree
            .flags
            .iter()
            .zip(&listed)
            .enumerate()
            .all(|(i, (&flags, &in_a_list))| {
                flags & flag::LINKED == 0 || in_a_list || i == tree.root as usize
            })
}

#[cfg(test)]
mod tests {
    use diskdome_core::{Entry, NONE, Tree, flag};

    use super::{
        AT_ENTRIES, AT_MAGIC, AT_VERSION, HEADER, HandoverError, Lengths, encoded_len, layout,
        read_tree, write_tree,
    };

    /// A finished tree over two name pages: `\`, `Users\notes.txt` and a non-ASCII `photo é.jpg` in the root.
    fn sample() -> Tree {
        let mut t = Tree::default();
        let users = t.names.push_page(b"Usersnotes.txt".to_vec());
        let photo = "photo é.jpg";
        let photo_off = t.names.push_page(photo.as_bytes().to_vec());
        let dir = flag::PRESENT | flag::DIR;
        let entry = |name_off, name_len, parent, size, flags| Entry {
            name_off,
            name_len,
            parent,
            size,
            alloc: 3,
            mtime: 1_700_000_000,
            ctime: 1_600_000_000,
            flags,
            attrs: 0x21,
            security: 7,
        };
        t.push(entry(0, 0, 0, 0, dir));
        t.push(entry(users, 5, 0, 0, dir));
        t.push(entry(users + 5, 9, 1, 10, flag::PRESENT));
        t.push(entry(photo_off, photo.len() as u16, 0, 7, flag::PRESENT));
        t.cluster_size = 512;
        t.finish(0);
        t
    }

    fn encode(tree: &Tree) -> Vec<u8> {
        let mut out = vec![0; encoded_len(tree).expect("a consistent tree")];
        write_tree(tree, &mut out).expect("written");
        out
    }

    /// The byte offset of array `field` in `sample()`'s encoding.
    fn field_at(tree: &Tree, field: usize) -> usize {
        let l = Lengths::of(tree).expect("a consistent tree");
        layout(&l).expect("fits").0[field].0
    }

    #[test]
    fn a_tree_comes_back_with_every_field() {
        let a = sample();
        let b = read_tree(&encode(&a)).expect("read back");
        assert_eq!(b.names, a.names);
        assert_eq!(b.name_off, a.name_off);
        assert_eq!(b.name_len, a.name_len);
        assert_eq!(b.parent, a.parent);
        assert_eq!(b.size, a.size);
        assert_eq!(b.alloc, a.alloc);
        assert_eq!(b.cluster_size, 512);
        assert_eq!(b.mtime, a.mtime);
        assert_eq!(b.ctime, a.ctime);
        assert_eq!(b.flags, a.flags);
        assert_eq!(b.attrs, a.attrs);
        assert_eq!(b.security, a.security);
        assert_eq!(b.child_start, a.child_start);
        assert_eq!(b.children, a.children);
        assert_eq!(b.files, a.files);
        assert_eq!(b.files_inside(0), Some(2), "the file counts travel too");
        assert_eq!(b.root, a.root);
        assert_eq!(b.path(2, '\\'), "Users\\notes.txt");
        assert_eq!(
            b.name(3),
            "photo é.jpg",
            "names of the second page keep their offset"
        );
        assert_eq!(b.size[0], 17, "the folder totals travel as they are");
    }

    #[test]
    fn a_truncated_hand_over_is_rejected() {
        let bytes = encode(&sample());
        for cut in [0, HEADER - 1, HEADER, bytes.len() - 1] {
            assert_eq!(
                read_tree(&bytes[..cut]).err(),
                Some(HandoverError::Truncated),
                "cut at {cut} of {}",
                bytes.len()
            );
        }
    }

    #[test]
    fn a_wrong_magic_or_version_is_rejected() {
        let good = encode(&sample());
        let mut bytes = good.clone();
        bytes[AT_MAGIC] ^= 1;
        assert_eq!(read_tree(&bytes).err(), Some(HandoverError::BadMagic));
        let mut bytes = good;
        bytes[AT_VERSION] ^= 1;
        assert_eq!(read_tree(&bytes).err(), Some(HandoverError::BadVersion));
    }

    #[test]
    fn lengths_past_the_bytes_or_memory_are_rejected() {
        let good = encode(&sample());
        let with_entries = |entries: u64| {
            let mut bytes = good.clone();
            bytes[AT_ENTRIES..AT_ENTRIES + 8].copy_from_slice(&entries.to_le_bytes());
            read_tree(&bytes).err()
        };
        assert_eq!(with_entries(u64::MAX / 2), Some(HandoverError::Overflow));
        assert_eq!(with_entries(1 << 20), Some(HandoverError::Truncated));
    }

    #[test]
    fn an_index_outside_its_array_is_rejected() {
        let tree = sample();
        let good = encode(&tree);
        let n = tree.len() as u32;
        // A child, a parent and a child start past the end.
        for (field, value) in [(12, n), (3, n), (11, 99)] {
            let mut bytes = good.clone();
            let at = field_at(&tree, field);
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
            assert_eq!(
                read_tree(&bytes).err(),
                Some(HandoverError::BadIndex),
                "array {field} set to {value}"
            );
        }
    }

    #[test]
    fn a_hand_over_that_is_not_a_tree_is_rejected() {
        let tree = sample();
        let good = encode(&tree);
        let children = field_at(&tree, 12);
        // The root listed as its own child (a cycle), then the root's first child listed twice.
        let first = tree.children[0];
        for (slot, value) in [(0, tree.root), (1, first)] {
            let mut bytes = good.clone();
            let at = children + slot * 4;
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
            assert_eq!(
                read_tree(&bytes).err(),
                Some(HandoverError::BadIndex),
                "child {slot} set to {value}"
            );
        }
    }

    #[test]
    fn a_linked_entry_listed_nowhere_is_rejected() {
        // The review's forged tree: a file with no parent, in no folder's list, still flagged linked. A filter would
        // read its folder's bits at index `NONE`.
        let mut tree = sample();
        let forged = tree.push(Entry {
            name_off: 0,
            name_len: 0,
            parent: NONE,
            size: 1,
            alloc: 1,
            mtime: 0,
            ctime: 0,
            flags: flag::PRESENT,
            attrs: 0,
            security: 0,
        });
        tree.finish(tree.root);
        assert!(
            read_tree(&encode(&tree)).is_ok(),
            "unlinked, as `finish` leaves it: an honest orphan"
        );
        tree.flags[forged as usize] |= flag::LINKED;
        assert_eq!(
            read_tree(&encode(&tree)).err(),
            Some(HandoverError::BadIndex)
        );
    }

    #[test]
    fn a_short_output_is_refused() {
        let tree = sample();
        let mut out = vec![0; encoded_len(&tree).expect("consistent") - 1];
        assert_eq!(write_tree(&tree, &mut out), Err(HandoverError::BadTree));
    }
}
