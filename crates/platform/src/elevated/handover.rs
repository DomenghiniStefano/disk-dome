//! The flat hand-over format of a scanned tree: what the elevated scanner writes into shared memory and the interface
//! reads back (`docs/architecture.md` › Administrator rights). Pure Rust with no OS call, so it is tested everywhere.
//!
//! Little-endian. A header (magic, version, root, cluster size, the lengths, the volume's facts), then every array of the
//! [`Tree`] one after the other, each starting on a multiple of 8 bytes: the names as one UTF-8 block, `name_off`,
//! `name_len`, `parent`, `size`, `alloc`, `mtime`, `ctime`, `flags`, `attrs`, `security`, `child_start`, `children`,
//! `files` (as long as the entries once the tree is finished, empty before, like `child_start`), then the side tables
//! (`diskdome_core::Side`): the owners' SIDs and their ends, the owner of each security descriptor (numbers, owners),
//! the links (entries, kinds, target ends, targets), the downloads (entries, source ends, sources), the alternate
//! streams (entries, counts) and the folders' sequence numbers (entries, numbers). The header also carries the volume's
//! facts. The reader trusts nothing: every length and offset is checked against the bytes before anything is
//! allocated, every index against its array, and every text and SID before the tree is handed out.

use diskdome_core::{
    Keyed, LinkKind, NONE, Names, OwnerId, Packed, Side, Tree, VolumeFacts, flag, is_sid,
};

const MAGIC: u32 = u32::from_le_bytes(*b"DDtr");
/// 2: `ctime` after `mtime`; 3: `files` after `children`; 4: the side tables and the volume's facts.
const VERSION: u32 = 4;
/// Every array starts on a multiple of this.
const ALIGN: usize = 8;
/// The header's fields, at these byte offsets: magic, version, root and cluster size (`u32`), then the lengths
/// (`u64`), then the volume's facts (`u64`: present or not, cluster, `$MFT` bytes, records in use, journal bytes, the
/// journal's first time).
const AT_MAGIC: usize = 0;
const AT_VERSION: usize = 4;
const AT_ROOT: usize = 8;
const AT_CLUSTER: usize = 12;
const AT_ENTRIES: usize = 16;
const AT_NAMES: usize = 24;
const AT_CHILD_START: usize = 32;
const AT_CHILDREN: usize = 40;
const AT_OWNERS: usize = 48;
const AT_OWNER_BYTES: usize = 56;
const AT_SECURITY_OWNERS: usize = 64;
const AT_LINKS: usize = 72;
const AT_LINK_BYTES: usize = 80;
const AT_DOWNLOADS: usize = 88;
const AT_DOWNLOAD_BYTES: usize = 96;
const AT_STREAMS: usize = 104;
const AT_FOLDERS: usize = 112;
const AT_VOLUME: usize = 120;
/// The volume's facts: six `u64`.
const VOLUME_FACTS: usize = 6;
const HEADER: usize = AT_VOLUME + VOLUME_FACTS * 8;
/// The arrays after the header.
const FIELDS: usize = 29;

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
    /// A side table out of order or pointing outside the tree, a text that is not UTF-8, a SID that is not one, a link
    /// of no kind, or volume facts that do not fit.
    BadSide,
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
    owners: usize,
    owner_bytes: usize,
    security_owners: usize,
    links: usize,
    link_bytes: usize,
    downloads: usize,
    download_bytes: usize,
    streams: usize,
    folders: usize,
}

impl Lengths {
    /// The tree's lengths, `None` if its per-entry arrays differ, its side tables' parallel arrays differ, or its indices
    /// could not be `u32`.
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
        let s = &tree.side;
        let lengths = Self {
            entries: n,
            names: tree.names.len(),
            child_start: tree.child_start.len(),
            children: tree.children.len(),
            owners: s.owner_sids.len(),
            owner_bytes: s.owner_sids.bytes.len(),
            security_owners: s.owners.len(),
            links: s.links.len(),
            link_bytes: s.link_targets.bytes.len(),
            downloads: s.downloads.len(),
            download_bytes: s.download_sources.bytes.len(),
            streams: s.streams.len(),
            folders: s.folder_sequences.len(),
        };
        let files_ok = tree.files.len() == lengths.files();
        let side_ok = s.owners.values.len() == s.owners.len()
            && s.links.values.len() == s.links.len()
            && s.link_targets.len() == s.links.len()
            && s.download_sources.len() == s.downloads.len()
            && s.streams.values.len() == s.streams.len()
            && s.folder_sequences.values.len() == s.folder_sequences.len();
        (per_entry.iter().all(|&len| len == n)
            && starts_ok
            && files_ok
            && side_ok
            && n < NONE as usize)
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

    /// Each length with the byte offset of its `u64` in the header, after the entries'.
    fn slots(&self) -> [(usize, usize); 13] {
        [
            (AT_ENTRIES, self.entries),
            (AT_NAMES, self.names),
            (AT_CHILD_START, self.child_start),
            (AT_CHILDREN, self.children),
            (AT_OWNERS, self.owners),
            (AT_OWNER_BYTES, self.owner_bytes),
            (AT_SECURITY_OWNERS, self.security_owners),
            (AT_LINKS, self.links),
            (AT_LINK_BYTES, self.link_bytes),
            (AT_DOWNLOADS, self.downloads),
            (AT_DOWNLOAD_BYTES, self.download_bytes),
            (AT_STREAMS, self.streams),
            (AT_FOLDERS, self.folders),
        ]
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
        (l.owner_bytes, u8::WIDTH),
        (l.owners, u32::WIDTH),
        (l.security_owners, u32::WIDTH),
        (l.security_owners, u16::WIDTH),
        (l.links, u32::WIDTH),
        (l.links, u8::WIDTH),
        (l.links, u32::WIDTH),
        (l.link_bytes, u8::WIDTH),
        (l.downloads, u32::WIDTH),
        (l.downloads, u32::WIDTH),
        (l.download_bytes, u8::WIDTH),
        (l.streams, u32::WIDTH),
        (l.streams, u16::WIDTH),
        (l.folders, u32::WIDTH),
        (l.folders, u16::WIDTH),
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

/// The volume's facts as the header's six `u64`: present (1) or not (0), then the numbers.
fn volume_words(volume: Option<VolumeFacts>) -> [u64; VOLUME_FACTS] {
    match volume {
        None => [0; VOLUME_FACTS],
        Some(v) => [
            1,
            u64::from(v.cluster),
            v.mft_bytes,
            v.mft_records_in_use,
            v.usn_bytes,
            u64::from(v.usn_first_time),
        ],
    }
}

/// The volume's facts from the header's six `u64`; `Err` for a presence that is neither 0 nor 1 or a number too
/// large for its field.
fn volume_of(words: [u64; VOLUME_FACTS]) -> Result<Option<VolumeFacts>, HandoverError> {
    let [
        present,
        cluster,
        mft_bytes,
        mft_records_in_use,
        usn_bytes,
        usn_first_time,
    ] = words;
    let narrow = |n: u64| u32::try_from(n).map_err(|_| HandoverError::BadSide);
    match present {
        0 => Ok(None),
        1 => Ok(Some(VolumeFacts {
            cluster: narrow(cluster)?,
            mft_bytes,
            mft_records_in_use,
            usn_bytes,
            usn_first_time: narrow(usn_first_time)?,
        })),
        _ => Err(HandoverError::BadSide),
    }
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
    for (at, len) in l.slots() {
        (len as u64).put(&mut out[at..at + 8]);
    }
    for (k, word) in volume_words(tree.volume).into_iter().enumerate() {
        let at = AT_VOLUME + k * 8;
        word.put(&mut out[at..at + 8]);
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
    let s = &tree.side;
    put_array(out, f[14], &s.owner_sids.bytes);
    put_array(out, f[15], &s.owner_sids.ends);
    put_array(out, f[16], &s.owners.keys);
    put_array(out, f[17], &s.owners.values);
    put_array(out, f[18], &s.links.keys);
    let kinds: Vec<u8> = s.links.values.iter().map(|k| k.code()).collect();
    put_array(out, f[19], &kinds);
    put_array(out, f[20], &s.link_targets.ends);
    put_array(out, f[21], &s.link_targets.bytes);
    put_array(out, f[22], &s.downloads);
    put_array(out, f[23], &s.download_sources.ends);
    put_array(out, f[24], &s.download_sources.bytes);
    put_array(out, f[25], &s.streams.keys);
    put_array(out, f[26], &s.streams.values);
    put_array(out, f[27], &s.folder_sequences.keys);
    put_array(out, f[28], &s.folder_sequences.values);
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
    let word = |at: usize| u64::get(&head[at..at + 8]);
    let count = |at: usize| usize::try_from(word(at)).map_err(|_| HandoverError::Overflow);
    let l = Lengths {
        entries: count(AT_ENTRIES)?,
        names: count(AT_NAMES)?,
        child_start: count(AT_CHILD_START)?,
        children: count(AT_CHILDREN)?,
        owners: count(AT_OWNERS)?,
        owner_bytes: count(AT_OWNER_BYTES)?,
        security_owners: count(AT_SECURITY_OWNERS)?,
        links: count(AT_LINKS)?,
        link_bytes: count(AT_LINK_BYTES)?,
        downloads: count(AT_DOWNLOADS)?,
        download_bytes: count(AT_DOWNLOAD_BYTES)?,
        streams: count(AT_STREAMS)?,
        folders: count(AT_FOLDERS)?,
    };
    // `Names` counts its bytes in a `u32`, and an index must stay below `NONE`.
    if l.names > u32::MAX as usize || l.entries >= NONE as usize {
        return Err(HandoverError::Overflow);
    }
    let (f, total) = layout(&l).ok_or(HandoverError::Overflow)?;
    if total > bytes.len() {
        return Err(HandoverError::Truncated);
    }
    let volume = volume_of(std::array::from_fn(|k| word(AT_VOLUME + k * 8)))?;
    let kinds: Vec<u8> = get_array(bytes, f[19]);
    let link_kinds = kinds
        .into_iter()
        .map(LinkKind::from_code)
        .collect::<Option<Vec<LinkKind>>>()
        .ok_or(HandoverError::BadSide)?;
    let side = Side {
        owner_sids: Packed {
            bytes: get_array(bytes, f[14]),
            ends: get_array(bytes, f[15]),
        },
        owners: Keyed {
            keys: get_array(bytes, f[16]),
            values: get_array(bytes, f[17]),
        },
        links: Keyed {
            keys: get_array(bytes, f[18]),
            values: link_kinds,
        },
        link_targets: Packed {
            bytes: get_array(bytes, f[21]),
            ends: get_array(bytes, f[20]),
        },
        downloads: get_array(bytes, f[22]),
        download_sources: Packed {
            bytes: get_array(bytes, f[24]),
            ends: get_array(bytes, f[23]),
        },
        streams: Keyed {
            keys: get_array(bytes, f[25]),
            values: get_array(bytes, f[26]),
        },
        folder_sequences: Keyed {
            keys: get_array(bytes, f[27]),
            values: get_array(bytes, f[28]),
        },
    };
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
        side,
        volume,
        ..Tree::default()
    };
    check_indices(&tree)?;
    check_side(&tree)?;
    Ok(tree)
}

/// Every side table can be searched (keys strictly increasing, one value each), points inside the tree, and holds what
/// its type says: whole SIDs, UTF-8 texts, owners that exist, sequence numbers on folders only.
fn check_side(tree: &Tree) -> Result<(), HandoverError> {
    let s = &tree.side;
    let n = tree.len();
    let entries_ok = |keys: &[u32]| keys.last().is_none_or(|&last| (last as usize) < n);
    let increasing = |keys: &[u32]| keys.windows(2).all(|w| w[0] < w[1]);
    let packed_ok = |p: &Packed, count: usize| p.is_consistent() && p.len() == count;
    let ok = packed_ok(&s.owner_sids, s.owner_sids.len())
        && s.owner_sids.len() <= usize::from(OwnerId::MAX) + 1
        && (0..s.owner_sids.len()).all(|k| s.owner_sids.get(k).is_some_and(is_sid))
        && s.owners.is_sorted()
        && s.owners
            .values
            .iter()
            .all(|&owner| usize::from(owner) < s.owner_sids.len())
        && s.links.is_sorted()
        && entries_ok(&s.links.keys)
        && packed_ok(&s.link_targets, s.links.len())
        && s.link_targets.is_text()
        && increasing(&s.downloads)
        && entries_ok(&s.downloads)
        && packed_ok(&s.download_sources, s.downloads.len())
        && s.download_sources.is_text()
        && s.streams.is_sorted()
        && entries_ok(&s.streams.keys)
        && s.folder_sequences.is_sorted()
        && entries_ok(&s.folder_sequences.keys)
        && s.folder_sequences.keys.iter().all(|&i| tree.is_dir(i));
    if ok {
        Ok(())
    } else {
        Err(HandoverError::BadSide)
    }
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
    use diskdome_core::{Entry, Keyed, LinkKind, NONE, Tree, VolumeFacts, flag};

    use super::{
        AT_ENTRIES, AT_LINK_BYTES, AT_MAGIC, AT_VERSION, AT_VOLUME, HEADER, HandoverError, Lengths,
        encoded_len, layout, read_tree, write_tree,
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
        // Users is a junction, the photo a download, the notes have a stream; SYSTEM owns descriptor 7.
        t.side.owner_sids.push(&SYSTEM);
        t.side.owners = Keyed::from_unsorted(vec![(7, 0)]);
        t.side.links = Keyed::from_unsorted(vec![(1, LinkKind::Junction)]);
        t.side.link_targets.push(b"C:\\Users");
        t.side.downloads = vec![3];
        t.side
            .download_sources
            .push("https://example.com/é.jpg".as_bytes());
        t.side.streams = Keyed::from_unsorted(vec![(2, 1)]);
        t.side.folder_sequences = Keyed::from_unsorted(vec![(0, 5), (1, 2)]);
        t.volume = Some(VolumeFacts {
            cluster: 512,
            mft_bytes: 4096,
            mft_records_in_use: 4,
            usn_bytes: 1 << 20,
            usn_first_time: 1_690_000_000,
        });
        t
    }

    /// SYSTEM, S-1-5-18.
    const SYSTEM: [u8; 12] = [1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0];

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
        assert_eq!(b.side, a.side, "the side tables travel too");
        assert_eq!(b.volume, a.volume);
        assert_eq!(b.download_source(3), Some("https://example.com/é.jpg"));
        assert_eq!(b.owner(2), Some(0));
    }

    #[test]
    fn a_side_length_past_the_bytes_or_memory_is_rejected() {
        let good = encode(&sample());
        let with_link_bytes = |len: u64| {
            let mut bytes = good.clone();
            bytes[AT_LINK_BYTES..AT_LINK_BYTES + 8].copy_from_slice(&len.to_le_bytes());
            read_tree(&bytes).err()
        };
        assert_eq!(with_link_bytes(u64::MAX - 7), Some(HandoverError::Overflow));
        assert_eq!(with_link_bytes(1 << 20), Some(HandoverError::Truncated));
    }

    /// The hand-over of `sample()` with array `field`'s element `index` (`width` bytes) set to `value`.
    fn lying(field: usize, index: usize, width: usize, value: u64) -> Option<HandoverError> {
        let tree = sample();
        let mut bytes = encode(&tree);
        let at = field_at(&tree, field) + index * width;
        bytes[at..at + width].copy_from_slice(&value.to_le_bytes()[..width]);
        read_tree(&bytes).err()
    }

    #[test]
    fn a_side_table_that_lies_is_rejected() {
        // (what lies, array, element, width, value): every check of `check_side` and of the link kinds.
        let cases: [(&str, usize, usize, usize, u64); 13] = [
            ("a SID's revision", 14, 0, 1, 2),
            ("a SID's sub-authority count", 14, 1, 1, 2),
            ("the SIDs' end before their bytes' end", 15, 0, 4, 11),
            ("an owner that does not exist", 17, 0, 2, 1),
            ("a link past the entries", 18, 0, 4, 4),
            ("a link of no kind", 19, 0, 1, 9),
            ("a link's end past its text", 20, 0, 4, 99),
            ("a link's text not UTF-8", 21, 0, 1, 0xFF),
            ("a download past the entries", 22, 0, 4, 4),
            ("a download's text not UTF-8", 24, 21, 1, 0x41),
            ("a stream count past the entries", 25, 0, 4, 9),
            ("a sequence number on a file", 27, 1, 4, 2),
            ("folders out of order", 27, 1, 4, 0),
        ];
        for (case, field, index, width, value) in cases {
            assert_eq!(
                lying(field, index, width, value),
                Some(HandoverError::BadSide),
                "{case}"
            );
        }
    }

    #[test]
    fn volume_facts_that_do_not_fit_are_rejected() {
        let good = encode(&sample());
        // Present neither 0 nor 1, a cluster past 32 bits, a first time past 32 bits.
        for (slot, value) in [(0, 2u64), (1, 1 << 32), (5, 1 << 40)] {
            let mut bytes = good.clone();
            let at = AT_VOLUME + slot * 8;
            bytes[at..at + 8].copy_from_slice(&value.to_le_bytes());
            assert_eq!(
                read_tree(&bytes).err(),
                Some(HandoverError::BadSide),
                "slot {slot} set to {value}"
            );
        }
        let mut none = good;
        none[AT_VOLUME..AT_VOLUME + 8].copy_from_slice(&0u64.to_le_bytes());
        assert_eq!(read_tree(&none).expect("no facts").volume, None);
    }

    #[test]
    fn a_scan_with_odd_records_is_handed_over_whole() {
        use diskdome_scan_ntfs::record::NS_WIN32;
        use diskdome_scan_ntfs::synthetic::{MemorySource, RecordSpec, write_record};
        use diskdome_scan_ntfs::{Options, scan};

        const RS: usize = 1024;
        const STREAM: &[(&str, &[u8])] = &[("x", b"y")];
        let mut data = vec![0u8; 24 * RS];
        let (records, _) = data.as_chunks_mut::<RS>();
        for (r, rec) in records.iter_mut().enumerate() {
            let r = r as u64;
            let spec = match r {
                5 => RecordSpec {
                    dir: true,
                    names: &[(5, ".", NS_WIN32)],
                    ..RecordSpec::default()
                },
                // A folder record in use with no name: the scan leaves it out of the tree.
                16 => RecordSpec {
                    dir: true,
                    ..RecordSpec::default()
                },
                // A stale extension record naming a base record past the `$MFT`, with a stream.
                17 => RecordSpec {
                    base: 999,
                    streams: STREAM,
                    ..RecordSpec::default()
                },
                _ => continue,
            };
            write_record(rec, r, &spec);
        }
        let source = MemorySource {
            data,
            record_size: RS,
        };
        let (tree, _) = scan(&source, &Options::default()).expect("scanned");
        let back =
            read_tree(&encode(&tree)).expect("the interface takes what the scanner hands over");
        assert_eq!(back.folder_reference(16), None);
        assert_eq!(back.streams(17), 0);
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
