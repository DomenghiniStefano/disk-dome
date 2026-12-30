//! File attributes (`Tree::attrs`): our own 16 bits and their mapping from Windows' (`docs/architecture.md`, data model).

pub const READONLY: u16 = 1 << 0;
pub const HIDDEN: u16 = 1 << 1;
pub const SYSTEM: u16 = 1 << 2;
pub const ARCHIVE: u16 = 1 << 3;
pub const TEMPORARY: u16 = 1 << 4;
pub const SPARSE: u16 = 1 << 5;
pub const REPARSE_POINT: u16 = 1 << 6;
pub const COMPRESSED: u16 = 1 << 7;
pub const OFFLINE: u16 = 1 << 8;
pub const NOT_INDEXED: u16 = 1 << 9;
pub const ENCRYPTED: u16 = 1 << 10;
/// Cloud files (OneDrive): kept on this device.
pub const PINNED: u16 = 1 << 11;
/// Cloud files: may be freed from this device.
pub const UNPINNED: u16 = 1 << 12;
/// Cloud files: the content is online only and downloaded when read.
pub const RECALL_ON_DATA_ACCESS: u16 = 1 << 14;

/// Windows' `FILE_ATTRIBUTE_*` bits, as NTFS stores them and the API reports them.
const WIN_READONLY: u32 = 0x0000_0001;
const WIN_HIDDEN: u32 = 0x0000_0002;
const WIN_SYSTEM: u32 = 0x0000_0004;
const WIN_ARCHIVE: u32 = 0x0000_0020;
const WIN_TEMPORARY: u32 = 0x0000_0100;
const WIN_SPARSE: u32 = 0x0000_0200;
const WIN_REPARSE_POINT: u32 = 0x0000_0400;
const WIN_COMPRESSED: u32 = 0x0000_0800;
const WIN_OFFLINE: u32 = 0x0000_1000;
const WIN_NOT_INDEXED: u32 = 0x0000_2000;
const WIN_ENCRYPTED: u32 = 0x0000_4000;
/// The API's «recall on open»; on disk NTFS uses the same bit for «has extended attributes» (see [`from_windows`]).
const WIN_RECALL_ON_OPEN: u32 = 0x0004_0000;
const WIN_PINNED: u32 = 0x0008_0000;
const WIN_UNPINNED: u32 = 0x0010_0000;
const WIN_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;

/// Maps Windows' `FILE_ATTRIBUTE_*` bits (as stored in NTFS) to ours. Plain bit arithmetic: no OS
/// dependency.
pub fn from_windows(a: u32) -> u16 {
    // `WIN_RECALL_ON_OPEN` is not mapped: on disk NTFS uses its bit for «has extended attributes» (the signed
    // files of WinSxS), which the API reports as nothing.
    const MAP: [(u32, u16); 14] = [
        (WIN_READONLY, READONLY),
        (WIN_HIDDEN, HIDDEN),
        (WIN_SYSTEM, SYSTEM),
        (WIN_ARCHIVE, ARCHIVE),
        (WIN_TEMPORARY, TEMPORARY),
        (WIN_SPARSE, SPARSE),
        (WIN_REPARSE_POINT, REPARSE_POINT),
        (WIN_COMPRESSED, COMPRESSED),
        (WIN_OFFLINE, OFFLINE),
        (WIN_NOT_INDEXED, NOT_INDEXED),
        (WIN_ENCRYPTED, ENCRYPTED),
        (WIN_PINNED, PINNED),
        (WIN_UNPINNED, UNPINNED),
        (WIN_RECALL_ON_DATA_ACCESS, RECALL_ON_DATA_ACCESS),
    ];
    MAP.iter()
        .filter(|(w, _)| a & w != 0)
        .fold(0, |acc, (_, ours)| acc | ours)
}

/// Whether Windows' attributes, as the API reports them, say the content is not on this drive: offline, or
/// downloaded from the cloud when opened or read. Such a file takes no space here (`docs/screens.md` § 4.9).
/// For the API, not for NTFS on disk, where `WIN_RECALL_ON_OPEN`'s bit means something else (see [`from_windows`]).
pub fn online_only(a: u32) -> bool {
    a & (WIN_OFFLINE | WIN_RECALL_ON_OPEN | WIN_RECALL_ON_DATA_ACCESS) != 0
}

#[cfg(test)]
mod tests {
    use super::{HIDDEN, RECALL_ON_DATA_ACCESS, SYSTEM, from_windows, online_only};

    #[test]
    fn windows_attributes_map_to_ours() {
        // Hidden + system + recall on data access (an online-only OneDrive file) + a bit we drop.
        let a = from_windows(0x2 | 0x4 | 0x40_0000 | 0x8000_0000);
        assert_eq!(a, HIDDEN | SYSTEM | RECALL_ON_DATA_ACCESS);
    }

    #[test]
    fn offline_and_recalled_files_are_online_only() {
        // Offline, recall on open, recall on data access: each alone is enough.
        for a in [0x1000, 0x4_0000, 0x40_0000] {
            assert!(online_only(a | 0x20), "{a:#x}");
        }
        // Archive + hidden + pinned (kept on this device): local.
        assert!(!online_only(0x20 | 0x2 | 0x8_0000));
    }
}
