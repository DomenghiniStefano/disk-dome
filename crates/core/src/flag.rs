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
/// Not an entry's flag: reserved for a scanner's own mark while it fills its slots, cleared before it hands the tree
/// over (the `$MFT` reader marks a slot whose name is a DOS alias). No other flag may take this bit
/// (`tests::every_flag_has_its_own_bit`).
pub const SCAN_SCRATCH: u8 = 1 << 7;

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

#[cfg(test)]
mod tests {
    /// Every flag of this file, `SCAN_SCRATCH` included, has a bit of its own. Read from the source, so a flag added
    /// later is checked without being listed anywhere.
    #[test]
    fn every_flag_has_its_own_bit() {
        let bits: Vec<u32> = include_str!("flag.rs")
            .lines()
            .filter_map(|line| {
                let (_, shift) = line
                    .strip_prefix("pub const ")?
                    .split_once(": u8 = 1 << ")?;
                shift.strip_suffix(';')?.parse().ok()
            })
            .collect();
        // A byte holds eight: a flag written in another form than `1 << n` would be missing here.
        assert_eq!(bits.len(), 8, "the flags found: {bits:?}");
        let mut unique = bits.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), bits.len(), "two flags share a bit: {bits:?}");
        assert!(bits.iter().all(|&b| b < u8::BITS), "{bits:?}");
    }
}
