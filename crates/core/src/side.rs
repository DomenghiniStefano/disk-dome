//! Rare data from the MFT, kept beside the tree in tables sorted by entry and found by binary search, never one field per
//! entry and never a hash map (`docs/screens.md` § 4.8 › Memory, `docs/architecture.md` › Side tables): the owners, the
//! links' targets, the downloads' sources, the alternate streams, the folders' MFT references and the volume's facts.
//! A walk fills none of them: its accessors answer `None` or 0.

use crate::{SECURITY_OTHER, Tree};

/// An owner's number: its row in [`Side::owner_sids`].
pub type OwnerId = u16;

/// What kind of link an entry is (`docs/screens.md` § 4.6 Links, § 4.9 special entries).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkKind {
    /// A junction or a mount point (`IO_REPARSE_TAG_MOUNT_POINT`).
    Junction,
    /// A symbolic link, to a file or a folder.
    SymbolicLink,
    /// An app execution alias (`WindowsApps`), pointing at the app's program.
    AppAlias,
}

impl LinkKind {
    pub const ALL: [LinkKind; 3] = [
        LinkKind::Junction,
        LinkKind::SymbolicLink,
        LinkKind::AppAlias,
    ];

    /// Its number in the elevated scanner's hand-over.
    pub fn code(self) -> u8 {
        match self {
            LinkKind::Junction => 0,
            LinkKind::SymbolicLink => 1,
            LinkKind::AppAlias => 2,
        }
    }

    /// The kind numbered `code`, `None` for a number no kind has.
    pub fn from_code(code: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.code() == code)
    }
}

/// Where a link points: «→ C:\Users» (§ 4.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkTarget<'a> {
    pub kind: LinkKind,
    pub target: &'a str,
}

/// The volume's own numbers, read by the elevated scanner (§ 4.6 NTFS).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VolumeFacts {
    /// Bytes per cluster.
    pub cluster: u32,
    /// Bytes of the `$MFT` holding records.
    pub mft_bytes: u64,
    pub mft_records_in_use: u64,
    /// Bytes of records the USN journal holds now; 0 without a journal.
    pub usn_bytes: u64,
    /// Unix seconds of the journal's oldest record; 0 when unknown.
    pub usn_first_time: u32,
}

/// Values keyed by a `u32`, the keys strictly increasing, found by binary search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keyed<T> {
    pub keys: Vec<u32>,
    pub values: Vec<T>,
}

impl<T> Default for Keyed<T> {
    fn default() -> Self {
        Self {
            keys: Vec::new(),
            values: Vec::new(),
        }
    }
}

impl<T> Keyed<T> {
    /// Sorts `pairs` by key; of a key found twice the first pair is kept.
    pub fn from_unsorted(mut pairs: Vec<(u32, T)>) -> Self {
        pairs.sort_by_key(|pair| pair.0);
        pairs.dedup_by_key(|pair| pair.0);
        let (keys, values) = pairs.into_iter().unzip();
        Self { keys, values }
    }

    /// Keeps only the keys `keep` accepts, with their values.
    pub fn retain(&mut self, keep: impl Fn(u32) -> bool) {
        let mut k = 0;
        self.values.retain(|_| {
            let kept = self.keys.get(k).is_some_and(|&key| keep(key));
            k += 1;
            kept
        });
        self.keys.retain(|&key| keep(key));
    }

    /// The row of `key`.
    pub fn position(&self, key: u32) -> Option<usize> {
        self.keys.binary_search(&key).ok()
    }

    pub fn get(&self, key: u32) -> Option<&T> {
        self.values.get(self.position(key)?)
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// As many values as keys, and the keys strictly increasing: what a binary search needs.
    pub fn is_sorted(&self) -> bool {
        self.keys.len() == self.values.len() && self.keys.windows(2).all(|w| w[0] < w[1])
    }

    fn heap_bytes(&self) -> usize {
        self.keys.capacity() * size_of::<u32>() + self.values.capacity() * size_of::<T>()
    }
}

/// Byte strings laid one after another, each found by where it ends.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Packed {
    pub bytes: Vec<u8>,
    /// The end of the k-th string in `bytes`; it starts where the one before ends.
    pub ends: Vec<u32>,
}

impl Packed {
    /// Appends `item`; `false`, and nothing appended, when the bytes would pass a `u32`.
    pub fn push(&mut self, item: &[u8]) -> bool {
        let Ok(end) = u32::try_from(self.bytes.len() + item.len()) else {
            return false;
        };
        self.bytes.extend_from_slice(item);
        self.ends.push(end);
        true
    }

    /// The k-th string.
    pub fn get(&self, k: usize) -> Option<&[u8]> {
        let start = match k.checked_sub(1) {
            Some(before) => *self.ends.get(before)?,
            None => 0,
        };
        self.bytes.get(start as usize..*self.ends.get(k)? as usize)
    }

    /// The k-th string as text; `None` also when it is not UTF-8.
    pub fn text(&self, k: usize) -> Option<&str> {
        std::str::from_utf8(self.get(k)?).ok()
    }

    pub fn len(&self) -> usize {
        self.ends.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }

    /// The ends never go back and the last one is the bytes' end: every string can be read.
    pub fn is_consistent(&self) -> bool {
        self.ends.windows(2).all(|w| w[0] <= w[1])
            && self.ends.last().map_or(0, |&end| end as usize) == self.bytes.len()
    }

    /// Every string is UTF-8.
    pub fn is_text(&self) -> bool {
        (0..self.len()).all(|k| self.text(k).is_some())
    }

    fn heap_bytes(&self) -> usize {
        self.bytes.capacity() + self.ends.capacity() * size_of::<u32>()
    }
}

/// The side tables of a [`Tree`] (`Tree::side`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Side {
    /// Each owner's SID as Windows stores it; an [`OwnerId`] is its row.
    pub owner_sids: Packed,
    /// The owner of each security descriptor, keyed by its number (`Tree::security`).
    pub owners: Keyed<OwnerId>,
    /// The entries that are links, with their kind.
    pub links: Keyed<LinkKind>,
    /// The target of the k-th link, UTF-8.
    pub link_targets: Packed,
    /// The files marked as downloaded from the internet, sorted.
    pub downloads: Vec<u32>,
    /// The source of the k-th download, UTF-8; empty when the mark names none.
    pub download_sources: Packed,
    /// How many alternate data streams an entry has, only the entries with one.
    pub streams: Keyed<u16>,
    /// Each folder's MFT sequence number.
    pub folder_sequences: Keyed<u16>,
}

impl Side {
    /// Bytes held by the tables (capacity).
    pub fn heap_bytes(&self) -> usize {
        self.owner_sids.heap_bytes()
            + self.owners.heap_bytes()
            + self.links.heap_bytes()
            + self.link_targets.heap_bytes()
            + self.downloads.capacity() * size_of::<u32>()
            + self.download_sources.heap_bytes()
            + self.streams.heap_bytes()
            + self.folder_sequences.heap_bytes()
    }
}

/// A SID's bytes length: 8, then 4 per sub-authority.
const SID_HEAD: usize = 8;
const SID_SUB_AUTHORITY: usize = 4;
/// Windows' `SID_MAX_SUB_AUTHORITIES`.
const SID_MAX_SUB_AUTHORITIES: u8 = 15;

/// The length of the SID that `bytes` starts with, `None` when they do not start with one.
pub fn sid_len(bytes: &[u8]) -> Option<usize> {
    let (&revision, &count) = (bytes.first()?, bytes.get(1)?);
    let len = SID_HEAD + SID_SUB_AUTHORITY * usize::from(count);
    (revision == 1 && count <= SID_MAX_SUB_AUTHORITIES && len <= bytes.len()).then_some(len)
}

/// `bytes` are one SID, whole.
pub fn is_sid(bytes: &[u8]) -> bool {
    sid_len(bytes) == Some(bytes.len())
}

impl Tree {
    /// Who owns entry `i`, from its security descriptor's number; `None` for a walk, or a descriptor the scan did not
    /// read.
    pub fn owner(&self, i: u32) -> Option<OwnerId> {
        let security = *self.security.get(i as usize)?;
        if security == SECURITY_OTHER {
            return None;
        }
        self.side.owners.get(u32::from(security)).copied()
    }

    /// The SID of `owner`, for `diskdome_platform::accounts::name_of`.
    pub fn owner_sid(&self, owner: OwnerId) -> Option<&[u8]> {
        self.side.owner_sids.get(usize::from(owner))
    }

    /// Where entry `i` points when it is a link.
    pub fn link_target(&self, i: u32) -> Option<LinkTarget<'_>> {
        let k = self.side.links.position(i)?;
        Some(LinkTarget {
            kind: *self.side.links.values.get(k)?,
            target: self.side.link_targets.text(k)?,
        })
    }

    /// Where file `i` was downloaded from, when Windows marked it as from the internet; empty when the mark names no
    /// source. Shown on screen only, never written to the log.
    pub fn download_source(&self, i: u32) -> Option<&str> {
        let k = self.side.downloads.binary_search(&i).ok()?;
        self.side.download_sources.text(k)
    }

    /// How many alternate data streams entry `i` has.
    pub fn streams(&self, i: u32) -> u16 {
        self.side.streams.get(i).copied().unwrap_or(0)
    }

    /// Folder `i`'s MFT file reference, its record number with the sequence number in the high 16 bits: the same
    /// folder after a move or a rename.
    pub fn folder_reference(&self, i: u32) -> Option<u64> {
        let sequence = *self.side.folder_sequences.get(i)?;
        Some(u64::from(i) | (u64::from(sequence) << 48))
    }
}

#[cfg(test)]
mod tests {
    use super::{Keyed, LinkKind, LinkTarget, Packed, Side, VolumeFacts, is_sid};
    use crate::testing::add;
    use crate::{SECURITY_OTHER, Tree};

    /// SYSTEM, S-1-5-18.
    const SYSTEM: [u8; 12] = [1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0];
    /// Administrators, S-1-5-32-544.
    const ADMINISTRATORS: [u8; 16] = [1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 32, 2, 0, 0];

    /// A root (0), a folder `a` (1) and two files in it (2, 3), with side tables on some of them.
    fn drive() -> Tree {
        let mut t = Tree::default();
        let root = add(&mut t, ".", 0, 0, true);
        let a = add(&mut t, "a", root, 0, true);
        let x = add(&mut t, "x", a, 1, false);
        let y = add(&mut t, "y", a, 1, false);
        t.finish(root);
        (t.security[x as usize], t.security[y as usize]) = (260, 300);
        t.security[a as usize] = SECURITY_OTHER;
        let mut side = Side::default();
        side.owner_sids.push(&SYSTEM);
        side.owner_sids.push(&ADMINISTRATORS);
        side.owners = Keyed::from_unsorted(vec![(300, 0), (260, 1)]);
        side.links =
            Keyed::from_unsorted(vec![(a, LinkKind::Junction), (y, LinkKind::SymbolicLink)]);
        side.link_targets.push(b"C:\\Users");
        side.link_targets.push(b"..\\x");
        side.downloads = vec![x, y];
        side.download_sources.push(b"https://example.com/x.zip");
        side.download_sources.push(b"");
        side.streams = Keyed::from_unsorted(vec![(x, 2)]);
        side.folder_sequences = Keyed::from_unsorted(vec![(root, 5), (a, 7)]);
        t.side = side;
        t
    }

    #[test]
    fn a_walk_has_no_side_data() {
        let mut t = Tree::default();
        let root = add(&mut t, ".", 0, 0, true);
        let file = add(&mut t, "f", root, 1, false);
        t.finish(root);
        for i in [root, file] {
            assert_eq!(t.owner(i), None);
            assert_eq!(t.link_target(i), None);
            assert_eq!(t.download_source(i), None);
            assert_eq!(t.streams(i), 0);
            assert_eq!(t.folder_reference(i), None);
        }
        assert_eq!(t.volume, None);
    }

    #[test]
    fn the_owner_comes_from_the_security_descriptor() {
        let t = drive();
        assert_eq!(t.owner(2), Some(1));
        assert_eq!(t.owner(3), Some(0));
        assert_eq!(t.owner_sid(1), Some(&ADMINISTRATORS[..]));
        assert_eq!(t.owner(0), None, "descriptor 0 was not read");
        assert_eq!(t.owner(1), None, "a number past 16 bits");
        assert_eq!(t.owner(99), None, "no such entry");
        assert_eq!(t.owner_sid(2), None);
    }

    #[test]
    fn links_downloads_and_streams_are_found_by_entry() {
        let t = drive();
        assert_eq!(
            t.link_target(1),
            Some(LinkTarget {
                kind: LinkKind::Junction,
                target: "C:\\Users"
            })
        );
        assert_eq!(t.link_target(3).map(|l| l.target), Some("..\\x"));
        assert_eq!(t.link_target(2), None);
        assert_eq!(t.download_source(2), Some("https://example.com/x.zip"));
        assert_eq!(t.download_source(3), Some(""), "marked, no source named");
        assert_eq!(t.download_source(1), None);
        assert_eq!((t.streams(2), t.streams(3)), (2, 0));
    }

    #[test]
    fn a_folder_reference_holds_the_record_and_the_sequence() {
        let t = drive();
        assert_eq!(t.folder_reference(1), Some(1 | (7 << 48)));
        assert_eq!(t.folder_reference(2), None, "a file has none");
    }

    #[test]
    fn keyed_values_are_sorted_and_the_first_of_a_key_kept() {
        let k = Keyed::from_unsorted(vec![(9, 'a'), (3, 'b'), (9, 'c')]);
        assert_eq!(k.keys, vec![3, 9]);
        assert_eq!(k.get(9), Some(&'a'));
        assert!(k.is_sorted());
        let lying = Keyed {
            keys: vec![3, 3],
            values: vec!['a', 'b'],
        };
        assert!(!lying.is_sorted(), "a key twice");
        let short = Keyed {
            keys: vec![3],
            values: Vec::<char>::new(),
        };
        assert!(!short.is_sorted(), "a key without its value");
    }

    #[test]
    fn retain_keeps_each_value_with_its_key() {
        let mut k = Keyed::from_unsorted(vec![(1, 'a'), (2, 'b'), (3, 'c')]);
        k.retain(|key| key != 2);
        assert_eq!((k.keys, k.values), (vec![1, 3], vec!['a', 'c']));
    }

    #[test]
    fn packed_strings_are_read_back_and_checked() {
        let mut p = Packed::default();
        p.push(b"ab");
        p.push(b"");
        p.push("é".as_bytes());
        assert_eq!(
            (p.get(0), p.get(1), p.text(2)),
            (Some(&b"ab"[..]), Some(&b""[..]), Some("é"))
        );
        assert_eq!(p.get(3), None);
        assert!(p.is_consistent() && p.is_text());
        let mut past = p.clone();
        past.ends[2] = 99;
        assert!(!past.is_consistent(), "an end past the bytes");
        let mut back = p.clone();
        back.ends[1] = 1;
        assert!(!back.is_consistent(), "an end before the previous one");
        let mut bad = p;
        bad.bytes[3] = 0xFF;
        assert!(!bad.is_text(), "not UTF-8");
    }

    #[test]
    fn a_sid_is_checked_whole() {
        assert!(is_sid(&SYSTEM) && is_sid(&ADMINISTRATORS));
        assert!(!is_sid(&SYSTEM[..11]), "cut short");
        let mut long = SYSTEM.to_vec();
        long.push(0);
        assert!(!is_sid(&long), "a byte too many");
        assert!(
            !is_sid(&[2, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0]),
            "revision 2"
        );
        let mut many = vec![1, 16, 0, 0, 0, 0, 0, 5];
        many.resize(8 + 16 * 4, 0);
        assert!(!is_sid(&many), "more sub-authorities than Windows allows");
    }

    #[test]
    fn the_side_tables_count_in_the_models_memory() {
        let mut t = drive();
        let with = t.heap_bytes();
        let side = t.side.heap_bytes();
        assert!(side > 0);
        t.side = Side::default();
        assert_eq!(with - t.heap_bytes(), side);
        t.volume = Some(VolumeFacts::default());
        assert_eq!(
            with - t.heap_bytes(),
            side,
            "the facts live in the tree itself"
        );
    }

    #[test]
    fn a_link_kind_survives_its_code() {
        for kind in LinkKind::ALL {
            assert_eq!(LinkKind::from_code(kind.code()), Some(kind));
        }
        assert_eq!(LinkKind::from_code(3), None);
    }
}
