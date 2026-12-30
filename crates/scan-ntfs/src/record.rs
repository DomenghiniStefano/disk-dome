//! Parsing of one MFT file record: no I/O, no allocation.
//!
//! Layout references: the NTFS documentation of the Linux-NTFS project and `ntfs-3g`'s `layout.h`.
//! Only what DiskDome needs is read: in-use and folder flags, the base record of an extension
//! record, the creation and last-modified times, the names with their parent folders, the
//! sizes of the unnamed `$DATA` stream, and where the side tables' data lies (the sequence number,
//! the alternate streams, the reparse point and the mark of the web, `crate::side`).

/// Attribute types.
const AT_STANDARD_INFORMATION: u32 = 0x10;
const AT_ATTRIBUTE_LIST: u32 = 0x20;
const AT_FILE_NAME: u32 = 0x30;
const AT_OBJECT_ID: u32 = 0x40;
const AT_SECURITY_DESCRIPTOR: u32 = 0x50;
const AT_VOLUME_NAME: u32 = 0x60;
const AT_VOLUME_INFORMATION: u32 = 0x70;
const AT_DATA: u32 = 0x80;
const AT_INDEX_ROOT: u32 = 0x90;
const AT_INDEX_ALLOCATION: u32 = 0xA0;
const AT_BITMAP: u32 = 0xB0;
const AT_REPARSE_POINT: u32 = 0xC0;
const AT_EA_INFORMATION: u32 = 0xD0;
const AT_EA: u32 = 0xE0;
const AT_LOGGED_UTILITY_STREAM: u32 = 0x100;
const AT_END: u32 = 0xFFFF_FFFF;

/// The file record header: where each field lies.
const RECORD_USA_OFFSET: usize = 0x04;
const RECORD_USA_COUNT: usize = 0x06;
const RECORD_SEQUENCE: usize = 0x10;
const RECORD_FIRST_ATTR: usize = 0x14;
const RECORD_FLAGS: usize = 0x16;
const RECORD_USED: usize = 0x18;
const RECORD_BASE: usize = 0x20;
/// The shortest record header, up to its update sequence array.
const RECORD_HEADER_LEN: usize = 0x30;

/// Every attribute's header: type, length, resident or not, name.
const ATTR_LENGTH: usize = 0x04;
const ATTR_NON_RESIDENT: usize = 0x08;
const ATTR_NAME_UNITS: usize = 0x09;
const ATTR_NAME_OFFSET: usize = 0x0A;
const ATTR_FLAGS: usize = 0x0C;
/// The shortest attribute header.
const ATTR_HEADER_LEN: usize = 16;
/// A resident attribute's header: its value's length and offset.
const RESIDENT_VALUE_LEN: usize = 0x10;
const RESIDENT_VALUE_OFFSET: usize = 0x14;
/// A non-resident attribute's header: the segment's first cluster, its runs, and the stream's sizes (allocated,
/// data, and in use for a compressed or sparse stream), the sizes valid in the first segment only.
const NONRESIDENT_FIRST_VCN: usize = 0x10;
const NONRESIDENT_RUNS: usize = 0x20;
const NONRESIDENT_ALLOC: usize = 0x28;
const NONRESIDENT_SIZE: usize = 0x30;
const NONRESIDENT_COMPRESSED: usize = 0x40;

/// `$STANDARD_INFORMATION`'s value: creation and modification times, Windows attributes, the security descriptor's
/// number (in the NTFS 3.0 form of `SI_V3_LEN` bytes only).
const SI_CREATED: usize = 0x00;
const SI_MODIFIED: usize = 0x08;
const SI_ATTRIBUTES: usize = 0x20;
const SI_SECURITY_ID: usize = 0x34;
const SI_V3_LEN: u32 = 0x48;

/// `$FILE_NAME`'s value: the parent's reference, the name's length in units, its namespace, then the name.
const FN_PARENT: usize = 0x00;
const FN_NAME_UNITS: usize = 0x40;
const FN_NAMESPACE: usize = 0x41;
const FN_NAME: usize = 0x42;

/// The stream Windows writes the «mark of the web» in (`docs/screens.md` § 4.6 From the internet).
const ZONE_IDENTIFIER: &str = "Zone.Identifier";
/// The stream Windows keeps a compressed file's data in (`compact /exe`): storage, not an alternate stream.
const WOF_STREAM: &str = "WofCompressedData";
/// `$Secure`'s stream holding every security descriptor of the volume.
const SDS_STREAM: &str = "$SDS";

/// Record header flags.
const FLAG_IN_USE: u16 = 0x0001;
const FLAG_DIRECTORY: u16 = 0x0002;

/// Attribute flags (non-resident `$DATA`).
const ATTR_COMPRESSED: u16 = 0x0001;
const ATTR_SPARSE: u16 = 0x8000;

/// `$FILE_NAME` namespaces.
pub const NS_POSIX: u8 = 0;
pub const NS_WIN32: u8 = 1;
pub const NS_DOS: u8 = 2;
pub const NS_WIN32_AND_DOS: u8 = 3;

/// Names kept per record; a record holding more hard links than this loses the extra ones.
pub(crate) const MAX_NAMES: usize = 16;

/// The stride of the update sequence array: always 512 bytes in NTFS, whatever the sector size.
const USA_STRIDE: usize = 512;

/// Low 48 bits of a file reference: the record number (the high 16 bits are the sequence number).
pub fn record_number(file_reference: u64) -> u64 {
    file_reference & 0x0000_FFFF_FFFF_FFFF
}

/// One `$FILE_NAME` attribute: the name stays in the record buffer as UTF-16LE.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NameRef {
    /// Record number of the parent folder.
    pub parent: u64,
    /// Byte offset of the UTF-16LE name inside the record.
    pub offset: u16,
    /// Length in UTF-16 code units.
    pub units: u8,
    pub namespace: u8,
}

/// What one record says.
#[derive(Debug, Clone, Copy, Default)]
pub struct Record {
    pub in_use: bool,
    pub is_dir: bool,
    /// Record number of the base record, or 0 if this is a base record.
    pub base: u64,
    /// Last modification from `$STANDARD_INFORMATION`, Unix seconds (0 when absent).
    pub mtime: u32,
    /// Creation from `$STANDARD_INFORMATION` (the one Explorer shows), Unix seconds (0 when absent).
    pub ctime: u32,
    /// Unnamed `$DATA` stream: (logical size, size on disk). `None` when the record holds no first
    /// segment of it (folders, or an extension record carrying a later segment).
    pub data: Option<(u64, u64)>,
    /// Size on disk of the named `$DATA` streams (alternate streams, `WofCompressedData` of files
    /// compressed by Windows, the USN journal's `$J`). Counted in the size on disk, not in the size,
    /// as WizTree does.
    pub stream_alloc: u64,
    /// Windows file attributes from `$STANDARD_INFORMATION` (`FILE_ATTRIBUTE_*`).
    pub attributes: u32,
    /// Number of the security descriptor in `$Secure` (0 on old volumes).
    pub security_id: u32,
    /// The unnamed stream is split into more than one run of clusters (or continues in an extension
    /// record).
    pub fragmented: bool,
    /// Names, at most one per parent folder: the best namespace wins (Win32 over DOS).
    pub names: [NameRef; MAX_NAMES],
    pub name_count: u8,
    /// The record's sequence number: with the record number, the file reference.
    pub sequence: u16,
    /// Alternate data streams in this record: named `$DATA` streams (first segments), Windows'
    /// compression stream left out.
    pub streams: u16,
    /// The resident `$REPARSE_POINT` value: `(offset in the record, length)`.
    pub reparse: Option<(u16, u16)>,
    /// The resident `Zone.Identifier` stream's content: `(offset in the record, length)`.
    pub zone: Option<(u16, u16)>,
}

impl Record {
    pub fn names(&self) -> &[NameRef] {
        &self.names[..self.name_count as usize]
    }
}

/// The little-endian `u16`, `u32` and `u64` at `off` in `buf`; `None` past its end.
pub(crate) fn u16_at(buf: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_le_bytes(buf.get(off..off + 2)?.try_into().ok()?))
}

pub(crate) fn u32_at(buf: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes(buf.get(off..off + 4)?.try_into().ok()?))
}

pub(crate) fn u64_at(buf: &[u8], off: usize) -> Option<u64> {
    Some(u64::from_le_bytes(buf.get(off..off + 8)?.try_into().ok()?))
}

/// Applies the update sequence array in place. Returns `false` if the record is not a valid `FILE`
/// record (free record never written, torn write, `BAAD` record).
pub fn apply_fixup(rec: &mut [u8]) -> bool {
    if rec.len() < RECORD_HEADER_LEN || &rec[0..4] != b"FILE" {
        return false;
    }
    let (Some(usa_off), Some(usa_count)) = (
        u16_at(rec, RECORD_USA_OFFSET),
        u16_at(rec, RECORD_USA_COUNT),
    ) else {
        return false;
    };
    let (usa_off, usa_count) = (usa_off as usize, usa_count as usize);
    let sectors = rec.len() / USA_STRIDE;
    if usa_count == 0 || usa_count - 1 > sectors || usa_off + usa_count * 2 > rec.len() {
        return false;
    }
    let usn = [rec[usa_off], rec[usa_off + 1]];
    for i in 1..usa_count {
        let end = i * USA_STRIDE - 2;
        if rec[end..end + 2] != usn {
            return false;
        }
        let fix = usa_off + i * 2;
        rec[end] = rec[fix];
        rec[end + 1] = rec[fix + 1];
    }
    true
}

/// Seconds from FILETIME's epoch (1601-01-01) to Unix's (1970-01-01).
const FILETIME_UNIX_EPOCH_SECONDS: u64 = 11_644_473_600;
/// FILETIME counts ticks of 100 ns.
const FILETIME_TICKS_PER_SECOND: u64 = 10_000_000;

/// FILETIME (100 ns since 1601) to Unix seconds, clamped to `u32`.
pub(crate) fn filetime_to_unix(ft: u64) -> u32 {
    let secs = (ft / FILETIME_TICKS_PER_SECOND).saturating_sub(FILETIME_UNIX_EPOCH_SECONDS);
    u32::try_from(secs).unwrap_or(u32::MAX)
}

/// Unix seconds to FILETIME: the inverse of [`filetime_to_unix`].
pub(crate) fn unix_to_filetime(unix: u32) -> u64 {
    (u64::from(unix) + FILETIME_UNIX_EPOCH_SECONDS) * FILETIME_TICKS_PER_SECOND
}

/// The attributes of a record (fixup applied) as `(offset in the record, type, bytes)`, up to the end
/// marker or the first header that does not fit. Allocates nothing: the scan walks it for every record.
fn attributes(rec: &[u8]) -> impl Iterator<Item = (usize, u32, &[u8])> {
    let used = u32_at(rec, RECORD_USED).map_or(0, |used| (used as usize).min(rec.len()));
    let mut pos = u16_at(rec, RECORD_FIRST_ATTR).map_or(used, usize::from);
    std::iter::from_fn(move || {
        if pos + ATTR_HEADER_LEN > used {
            return None;
        }
        let kind = u32_at(rec, pos)?;
        let len = u32_at(rec, pos + ATTR_LENGTH)? as usize;
        if kind == AT_END || len < ATTR_HEADER_LEN || pos + len > used {
            return None;
        }
        let at = pos;
        pos += len;
        Some((at, kind, &rec[at..pos]))
    })
}

/// The attribute's name is `name` (ASCII), compared as NTFS compares names: ignoring case.
fn name_is(attr: &[u8], name: &str) -> bool {
    let units = usize::from(attr[ATTR_NAME_UNITS]);
    let at = u16_at(attr, ATTR_NAME_OFFSET).map_or(0, usize::from);
    let Some(bytes) = attr.get(at..at + units * 2) else {
        return false;
    };
    let (pairs, _) = bytes.as_chunks::<2>();
    units == name.len()
        && pairs
            .iter()
            .zip(name.bytes())
            .all(|(pair, b)| pair[1] == 0 && pair[0].eq_ignore_ascii_case(&b))
}

/// 1 for a named `$DATA` attribute that is an alternate stream, 0 for Windows' compression stream.
fn alternate(attr: &[u8]) -> u16 {
    u16::from(!name_is(attr, WOF_STREAM))
}

/// Where a resident attribute's value lies in the record: `(offset, length)`, `None` when it does not fit.
fn resident_value(pos: usize, attr: &[u8]) -> Option<(u16, u16)> {
    let len = u32_at(attr, RESIDENT_VALUE_LEN)? as usize;
    let at = u16_at(attr, RESIDENT_VALUE_OFFSET)? as usize;
    if at.checked_add(len)? > attr.len() {
        return None;
    }
    Some((u16::try_from(pos + at).ok()?, u16::try_from(len).ok()?))
}

/// The bytes of a value [`parse`] located: `(offset, length)` in `rec`.
pub fn value(rec: &[u8], (at, len): (u16, u16)) -> Option<&[u8]> {
    rec.get(usize::from(at)..usize::from(at) + usize::from(len))
}

/// Parses a record whose fixup was already applied. Returns `None` for a record that is not in use
/// or is malformed.
pub fn parse(rec: &[u8]) -> Option<Record> {
    let flags = u16_at(rec, RECORD_FLAGS)?;
    if flags & FLAG_IN_USE == 0 {
        return None;
    }
    let mut out = Record {
        in_use: true,
        is_dir: flags & FLAG_DIRECTORY != 0,
        base: record_number(u64_at(rec, RECORD_BASE)?),
        sequence: u16_at(rec, RECORD_SEQUENCE)?,
        ..Record::default()
    };
    for (pos, kind, attr) in attributes(rec) {
        let non_resident = attr[ATTR_NON_RESIDENT] != 0;
        let name_len = attr[ATTR_NAME_UNITS];
        match kind {
            AT_STANDARD_INFORMATION if !non_resident => {
                let voff = u16_at(attr, RESIDENT_VALUE_OFFSET)? as usize;
                if let Some(ft) = u64_at(attr, voff + SI_CREATED) {
                    out.ctime = filetime_to_unix(ft);
                }
                if let Some(ft) = u64_at(attr, voff + SI_MODIFIED) {
                    out.mtime = filetime_to_unix(ft);
                }
                out.attributes = u32_at(attr, voff + SI_ATTRIBUTES).unwrap_or(0);
                // NTFS 3.0+: the 72-byte form carries the security descriptor number.
                if u32_at(attr, RESIDENT_VALUE_LEN).unwrap_or(0) >= SI_V3_LEN {
                    out.security_id = u32_at(attr, voff + SI_SECURITY_ID).unwrap_or(0);
                }
            }
            AT_FILE_NAME if !non_resident => {
                let voff = u16_at(attr, RESIDENT_VALUE_OFFSET)? as usize;
                let parent = record_number(u64_at(attr, voff + FN_PARENT)?);
                let units = *attr.get(voff + FN_NAME_UNITS)?;
                let namespace = *attr.get(voff + FN_NAMESPACE)?;
                let name_start = voff + FN_NAME;
                if name_start + units as usize * 2 > attr.len() {
                    break;
                }
                add_name(
                    &mut out,
                    NameRef {
                        parent,
                        offset: u16::try_from(pos + name_start).ok()?,
                        units,
                        namespace,
                    },
                );
            }
            AT_DATA if non_resident => {
                // Sizes are valid only in the segment that starts at VCN 0.
                let first_vcn = u64_at(attr, NONRESIDENT_FIRST_VCN)?;
                if name_len == 0 {
                    // A later segment of the unnamed stream, or more than one real run in this one.
                    let runs_off = u16_at(attr, NONRESIDENT_RUNS)? as usize;
                    if first_vcn != 0 || real_runs(attr.get(runs_off..).unwrap_or(&[])) > 1 {
                        out.fragmented = true;
                    }
                }
                if first_vcn == 0 {
                    let attr_flags = u16_at(attr, ATTR_FLAGS)?;
                    let alloc = u64_at(attr, NONRESIDENT_ALLOC)?;
                    let size = u64_at(attr, NONRESIDENT_SIZE)?;
                    // Compressed and sparse streams: the clusters really in use.
                    let on_disk = if attr_flags & (ATTR_COMPRESSED | ATTR_SPARSE) != 0 {
                        u64_at(attr, NONRESIDENT_COMPRESSED).unwrap_or(alloc)
                    } else {
                        alloc
                    };
                    if name_len == 0 {
                        out.data = Some((size, on_disk));
                    } else {
                        out.stream_alloc += on_disk;
                        out.streams = out.streams.saturating_add(alternate(attr));
                    }
                }
            }
            AT_DATA if name_len == 0 => {
                // Resident: the content lives inside the record and takes no cluster.
                out.data = Some((u64::from(u32_at(attr, RESIDENT_VALUE_LEN)?), 0));
            }
            AT_DATA => {
                // A resident named stream: an alternate stream, maybe the mark of the web.
                out.streams = out.streams.saturating_add(alternate(attr));
                if name_is(attr, ZONE_IDENTIFIER) {
                    out.zone = resident_value(pos, attr);
                }
            }
            AT_REPARSE_POINT if !non_resident => out.reparse = resident_value(pos, attr),
            _ => {}
        }
    }
    Some(out)
}

/// Number of runs with clusters on disk (sparse runs are not counted), up to 2: enough to tell a
/// fragmented stream.
fn real_runs(runs: &[u8]) -> u32 {
    let mut pos = 0;
    let mut count = 0;
    while let Some(&header) = runs.get(pos) {
        if header == 0 || count >= 2 {
            break;
        }
        let len_bytes = (header & 0x0F) as usize;
        let off_bytes = (header >> 4) as usize;
        if off_bytes != 0 {
            count += 1;
        }
        pos += 1 + len_bytes + off_bytes;
    }
    count
}

/// Keeps every hard link (several may share a folder, under different names) but drops DOS 8.3
/// aliases: a DOS name is kept only when its folder has no other name, and a long name arriving later
/// replaces it.
fn add_name(out: &mut Record, name: NameRef) {
    let count = out.name_count as usize;
    let same_folder = out.names[..count]
        .iter_mut()
        .find(|n| n.parent == name.parent && (n.namespace == NS_DOS || name.namespace == NS_DOS));
    if let Some(existing) = same_folder {
        if existing.namespace == NS_DOS && name.namespace != NS_DOS {
            *existing = name;
        }
        return;
    }
    if count < MAX_NAMES {
        out.names[count] = name;
        out.name_count += 1;
    }
}

/// Decodes the UTF-16LE name of `name` from `rec` and appends it as UTF-8 to `out`. Unpaired
/// surrogates (possible on NTFS) become U+FFFD. Returns the number of bytes appended.
pub fn push_name_utf8(rec: &[u8], name: &NameRef, out: &mut Vec<u8>) -> usize {
    let start = name.offset as usize;
    let end = start + name.units as usize * 2;
    let Some(bytes) = rec.get(start..end) else {
        return 0;
    };
    push_utf16(bytes, out)
}

/// Appends UTF-16LE `bytes` as UTF-8 to `out`, unpaired surrogates as U+FFFD (an odd last byte is
/// dropped). Returns the number of bytes appended.
pub fn push_utf16(bytes: &[u8], out: &mut Vec<u8>) -> usize {
    let before = out.len();
    // Fast path: plain ASCII, the common case.
    let (pairs, _) = bytes.as_chunks::<2>();
    if pairs.iter().all(|c| c[1] == 0 && c[0] < 0x80) {
        out.extend(pairs.iter().map(|c| c[0]));
        return out.len() - before;
    }
    let units = pairs.iter().map(|c| u16::from_le_bytes(*c));
    let mut tmp = [0u8; 4];
    for ch in char::decode_utf16(units) {
        let ch = ch.unwrap_or(char::REPLACEMENT_CHARACTER);
        out.extend_from_slice(ch.encode_utf8(&mut tmp).as_bytes());
    }
    out.len() - before
}

/// One data run: `(vcn, lcn, clusters)`, `lcn = None` for a sparse run.
pub type Run = (u64, Option<u64>, u64);

/// Data runs of a non-resident attribute.
fn decode_runs(runs: &[u8], first_vcn: u64) -> Option<Vec<Run>> {
    let mut out = Vec::new();
    let mut pos = 0;
    let mut vcn = first_vcn;
    let mut lcn: i64 = 0;
    while let Some(&header) = runs.get(pos) {
        if header == 0 {
            break;
        }
        let len_bytes = (header & 0x0F) as usize;
        let off_bytes = (header >> 4) as usize;
        pos += 1;
        if len_bytes == 0 || len_bytes > 8 || off_bytes > 8 {
            return None;
        }
        let mut length: u64 = 0;
        for (k, b) in runs.get(pos..pos + len_bytes)?.iter().enumerate() {
            length |= u64::from(*b) << (8 * k);
        }
        pos += len_bytes;
        let run_lcn = if off_bytes == 0 {
            None
        } else {
            let raw = runs.get(pos..pos + off_bytes)?;
            let mut delta: i64 = 0;
            for (k, b) in raw.iter().enumerate() {
                delta |= i64::from(*b) << (8 * k);
            }
            // Sign-extend.
            let shift = 64 - 8 * off_bytes as u32;
            delta = (delta << shift) >> shift;
            pos += off_bytes;
            lcn += delta;
            Some(u64::try_from(lcn).ok()?)
        };
        out.push((vcn, run_lcn, length));
        vcn += length;
    }
    Some(out)
}

/// One attribute as stored, for diagnostics (`diskdome-cli inspect`).
#[derive(Debug, Clone, Default)]
pub struct AttrInfo {
    pub kind: u32,
    pub non_resident: bool,
    pub name: String,
    pub flags: u16,
    pub first_vcn: u64,
    /// Resident: the value length. Non-resident: data size, allocated size, compressed size.
    pub size: u64,
    pub alloc: u64,
    pub compressed: u64,
}

/// Every attribute of a record (fixup applied). Allocates: diagnostics only, never in the scan.
pub fn describe(rec: &[u8]) -> Vec<AttrInfo> {
    let mut out = Vec::new();
    for (_, kind, attr) in attributes(rec) {
        let name_len = attr[ATTR_NAME_UNITS] as usize;
        let name_off = u16_at(attr, ATTR_NAME_OFFSET).unwrap_or(0) as usize;
        let name = utf16_text(attr.get(name_off..name_off + name_len * 2));
        let non_resident = attr[ATTR_NON_RESIDENT] != 0;
        let mut info = AttrInfo {
            kind,
            non_resident,
            name,
            flags: u16_at(attr, ATTR_FLAGS).unwrap_or(0),
            ..AttrInfo::default()
        };
        if kind == AT_FILE_NAME && !non_resident {
            // Name, namespace and parent folder, for telling hard links apart.
            let voff = u16_at(attr, RESIDENT_VALUE_OFFSET).unwrap_or(0) as usize;
            let units = attr.get(voff + FN_NAME_UNITS).copied().unwrap_or(0) as usize;
            let ns = attr.get(voff + FN_NAMESPACE).copied().unwrap_or(0);
            let parent = record_number(u64_at(attr, voff + FN_PARENT).unwrap_or(0));
            let name = voff + FN_NAME;
            let text = utf16_text(attr.get(name..name + units * 2));
            info.name = format!("{text} [ns {ns}, parent {parent}]");
        }
        if non_resident {
            info.first_vcn = u64_at(attr, NONRESIDENT_FIRST_VCN).unwrap_or(0);
            info.alloc = u64_at(attr, NONRESIDENT_ALLOC).unwrap_or(0);
            info.size = u64_at(attr, NONRESIDENT_SIZE).unwrap_or(0);
            info.compressed = u64_at(attr, NONRESIDENT_COMPRESSED).unwrap_or(0);
        } else {
            info.size = u64::from(u32_at(attr, RESIDENT_VALUE_LEN).unwrap_or(0));
        }
        out.push(info);
    }
    out
}

/// The name of attribute type `kind` without its `$`, for diagnostics; `?` for a type NTFS does not define.
pub fn attribute_name(kind: u32) -> &'static str {
    match kind {
        AT_STANDARD_INFORMATION => "STANDARD_INFORMATION",
        AT_ATTRIBUTE_LIST => "ATTRIBUTE_LIST",
        AT_FILE_NAME => "FILE_NAME",
        AT_OBJECT_ID => "OBJECT_ID",
        AT_SECURITY_DESCRIPTOR => "SECURITY_DESCRIPTOR",
        AT_VOLUME_NAME => "VOLUME_NAME",
        AT_VOLUME_INFORMATION => "VOLUME_INFORMATION",
        AT_DATA => "DATA",
        AT_INDEX_ROOT => "INDEX_ROOT",
        AT_INDEX_ALLOCATION => "INDEX_ALLOCATION",
        AT_BITMAP => "BITMAP",
        AT_REPARSE_POINT => "REPARSE_POINT",
        AT_EA_INFORMATION => "EA_INFORMATION",
        AT_EA => "EA",
        AT_LOGGED_UTILITY_STREAM => "LOGGED_UTILITY_STREAM",
        _ => "?",
    }
}

/// UTF-16LE bytes as text, unpaired surrogates as U+FFFD; empty when the bytes are missing. Allocates:
/// diagnostics only.
fn utf16_text(bytes: Option<&[u8]>) -> String {
    let Some(bytes) = bytes else {
        return String::new();
    };
    let (pairs, _) = bytes.as_chunks::<2>();
    char::decode_utf16(pairs.iter().map(|c| u16::from_le_bytes(*c)))
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

/// The data runs of the unnamed `$DATA` attribute of a record (fixup applied), with a flag telling
/// whether the record also has an `$ATTRIBUTE_LIST` (then the runs may continue in other records).
pub fn data_runs(rec: &[u8]) -> Option<(Vec<Run>, bool)> {
    stream_runs(rec, |attr| attr[ATTR_NAME_UNITS] == 0).map(|(runs, _, has_list)| (runs, has_list))
}

/// The data runs and the data size of `$Secure`'s `$SDS` stream, from its record (fixup applied), with
/// the attribute-list flag of [`data_runs`].
pub fn sds_runs(rec: &[u8]) -> Option<(Vec<Run>, u64, bool)> {
    stream_runs(rec, |attr| name_is(attr, SDS_STREAM))
}

/// The runs and data size of the first non-resident `$DATA` attribute `wanted` picks, and whether the
/// record has an `$ATTRIBUTE_LIST`.
fn stream_runs(rec: &[u8], wanted: impl Fn(&[u8]) -> bool) -> Option<(Vec<Run>, u64, bool)> {
    let mut has_list = false;
    let mut found = None;
    for (_, kind, attr) in attributes(rec) {
        if kind == AT_ATTRIBUTE_LIST {
            has_list = true;
        }
        if kind == AT_DATA && attr[ATTR_NON_RESIDENT] != 0 && wanted(attr) && found.is_none() {
            let first_vcn = u64_at(attr, NONRESIDENT_FIRST_VCN)?;
            let runs_off = u16_at(attr, NONRESIDENT_RUNS)? as usize;
            let size = u64_at(attr, NONRESIDENT_SIZE)?;
            found = decode_runs(attr.get(runs_off..)?, first_vcn).map(|runs| (runs, size));
        }
    }
    let (runs, size) = found?;
    Some((runs, size, has_list))
}

#[cfg(test)]
mod tests {
    use super::{
        NS_DOS, NS_WIN32, apply_fixup, attribute_name, data_runs, decode_runs, describe, parse,
        push_name_utf8,
    };
    use crate::synthetic::{RecordSpec, write_record};

    /// A file record named `a` in the root, with a non-resident unnamed `$DATA` (fixup applied).
    fn non_resident_file() -> Vec<u8> {
        let mut rec = vec![0u8; 1024];
        write_record(
            &mut rec,
            7,
            &RecordSpec {
                names: &[(5, "a", NS_WIN32)],
                size: Some((5000, 8192)),
                ..RecordSpec::default()
            },
        );
        assert!(apply_fixup(&mut rec));
        rec
    }

    #[test]
    fn describe_lists_every_attribute() {
        let attrs = describe(&non_resident_file());
        let kinds: Vec<u32> = attrs.iter().map(|a| a.kind).collect();
        assert_eq!(kinds, vec![0x10, 0x30, 0x80]);
        assert_eq!(attrs[1].name, "a [ns 1, parent 5]");
        assert_eq!((attrs[2].size, attrs[2].alloc), (5000, 8192));
    }

    #[test]
    fn attribute_types_are_named() {
        assert_eq!(attribute_name(0x30), "FILE_NAME");
        assert_eq!(attribute_name(0x100), "LOGGED_UTILITY_STREAM");
        assert_eq!(attribute_name(0x110), "?", "a type NTFS does not define");
    }

    #[test]
    fn data_runs_reads_the_unnamed_stream() {
        // The synthetic record's run list is empty: found, with no runs and no attribute list.
        assert_eq!(data_runs(&non_resident_file()), Some((vec![], false)));
    }

    #[test]
    fn parses_a_file_record() {
        let mut rec = vec![0u8; 1024];
        write_record(
            &mut rec,
            7,
            &RecordSpec {
                names: &[
                    (5, "Hello wörld.txt", NS_WIN32),
                    (5, "HELLOW~1.TXT", NS_DOS),
                ],
                size: Some((5000, 8192)),
                mtime_unix: 1_700_000_000,
                ctime_unix: 1_600_000_000,
                ..RecordSpec::default()
            },
        );
        assert!(apply_fixup(&mut rec));
        let r = parse(&rec).expect("in use");
        assert!(!r.is_dir);
        assert_eq!(r.base, 0);
        assert_eq!(r.mtime, 1_700_000_000);
        assert_eq!(r.ctime, 1_600_000_000, "the creation time is the first one");
        assert_eq!(r.data, Some((5000, 8192)));
        assert_eq!(
            r.names().len(),
            1,
            "the DOS alias of the same parent is dropped"
        );
        let mut out = Vec::new();
        push_name_utf8(&rec, &r.names()[0], &mut out);
        assert_eq!(std::str::from_utf8(&out), Ok("Hello wörld.txt"));
    }

    #[test]
    fn a_torn_record_is_rejected() {
        let mut rec = vec![0u8; 1024];
        write_record(&mut rec, 7, &RecordSpec::default());
        rec[510] ^= 0xFF;
        assert!(!apply_fixup(&mut rec));
    }

    #[test]
    fn hard_links_in_two_folders_are_two_names() {
        let mut rec = vec![0u8; 1024];
        write_record(
            &mut rec,
            9,
            &RecordSpec {
                names: &[(5, "a", NS_WIN32), (30, "b", NS_WIN32)],
                size: Some((1, 0)),
                ..RecordSpec::default()
            },
        );
        assert!(apply_fixup(&mut rec));
        let r = parse(&rec).expect("in use");
        assert_eq!(r.names().len(), 2);
        assert_eq!(r.names()[1].parent, 30);
    }

    #[test]
    fn hard_links_in_the_same_folder_are_kept() {
        let mut rec = vec![0u8; 1024];
        write_record(
            &mut rec,
            9,
            &RecordSpec {
                names: &[
                    (40, "cargo.exe", NS_WIN32),
                    (40, "CARGO~1.EXE", NS_DOS),
                    (40, "rustc.exe", NS_WIN32),
                ],
                size: Some((1, 0)),
                ..RecordSpec::default()
            },
        );
        assert!(apply_fixup(&mut rec));
        let r = parse(&rec).expect("in use");
        assert_eq!(r.names().len(), 2, "two links, the DOS alias dropped");
        assert!(r.names().iter().all(|n| n.namespace == NS_WIN32));
    }

    #[test]
    fn runs_decode_with_negative_offsets() {
        // 0x21: 1 length byte, 2 offset bytes. Run 1: 0x10 clusters at LCN 0x1000.
        // Run 2: 0x08 clusters at LCN 0x1000 - 0x100. Then a sparse run of 4.
        let runs = [
            0x21, 0x10, 0x00, 0x10, 0x21, 0x08, 0x00, 0xFF, 0x01, 0x04, 0x00,
        ];
        let decoded = decode_runs(&runs, 0).expect("valid");
        assert_eq!(
            decoded,
            vec![
                (0, Some(0x1000), 0x10),
                (0x10, Some(0x0F00), 0x08),
                (0x18, None, 0x04)
            ]
        );
    }
}
