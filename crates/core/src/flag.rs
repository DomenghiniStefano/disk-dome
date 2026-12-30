//! Entry flags (`Tree::flags`): the bits of the per-entry state byte (`docs/architecture.md`, data model).

/// The slot holds an entry. Slots without it (free MFT records, extension records) are skipped.
pub const PRESENT: u8 = 1 << 0;
/// The entry is a folder.
pub const DIR: u8 = 1 << 1;
/// A second (third…) hard link to a file listed elsewhere: it shows the file's size, but its
/// size on disk is 0, so the clusters are counted once (as WizTree does).
pub const EXTRA_LINK: u8 = 1 << 2;
/// Set by [`super::Tree::finish`]: the entry is reachable from the root.
pub const LINKED: u8 = 1 << 3;
/// The file has more than one hard link (set on every link).
pub const HARD_LINKS: u8 = 1 << 4;
/// The file's data is split into more than one run of clusters.
pub const FRAGMENTED: u8 = 1 << 5;
/// A folder the walk could not list (access denied, gone meanwhile): its content is missing from the scan. Set by the
/// directory walk only; the drive's «folders not read» count is the number of these, and a folder scanned again (F5)
/// takes its count out with them.
pub const UNREADABLE: u8 = 1 << 6;

/// Whether `flags` say the entry is linked to the root (set by [`super::Tree::finish`]).
#[inline]
pub const fn is_linked(flags: u8) -> bool {
    flags & LINKED != 0
}

/// Whether `flags` say a file linked to the root: what the filters, the statistics and the extensions count.
#[inline]
pub const fn is_linked_file(flags: u8) -> bool {
    flags & (LINKED | DIR) == LINKED
}

/// Whether `flags` say a folder linked to the root.
#[inline]
pub const fn is_linked_folder(flags: u8) -> bool {
    flags & (LINKED | DIR) == LINKED | DIR
}
