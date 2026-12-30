//! The side tables' data in the MFT (`diskdome_core::Side`, `docs/architecture.md` › Side tables): where links point
//! (the reparse point), where a file was downloaded from (the `Zone.Identifier` stream), the alternate streams, the
//! folders' sequence numbers, and the owners from `$Secure`'s `$SDS`. Each chunk of the pipeline collects its own
//! records' data into a [`ChunkSide`]; [`merge`] sorts them by entry into the tree's tables. Plain Rust, no I/O: the
//! volume's reads are in `volume.rs`. Every length and offset read from the disk is checked before use.

use std::collections::BTreeMap;

use diskdome_core::{Keyed, LinkKind, OwnerId, Packed, SECURITY_OTHER, Side, sid_len};

use crate::record::{Record, filetime_to_unix, push_utf16, u16_at, u32_at, u64_at, value};

/// Reparse tags (`IO_REPARSE_TAG_*`).
const TAG_MOUNT_POINT: u32 = 0xA000_0003;
const TAG_SYMLINK: u32 = 0xA000_000C;
const TAG_APP_EXEC_LINK: u32 = 0x8000_001B;
/// A reparse value: tag, data length, reserved, then the tag's data.
const REPARSE_TAG_AT: usize = 0;
const REPARSE_LEN_AT: usize = 4;
const REPARSE_HEADER: usize = 8;
/// A junction's or symbolic link's data: the substitute name's offset and length, the print name's, then (after a
/// symbolic link's flags) the names, offsets counted from there.
const SUBSTITUTE_OFFSET_AT: usize = 0;
const SUBSTITUTE_LEN_AT: usize = 2;
const PRINT_OFFSET_AT: usize = 4;
const PRINT_LEN_AT: usize = 6;
const JUNCTION_NAMES_AT: usize = 8;
const SYMLINK_NAMES_AT: usize = 12;
/// An app alias's data: its version, then its strings.
const APP_ALIAS_STRINGS_AT: usize = 4;
/// The app alias's strings after its version: the package, the app's id, then the program it starts.
const APP_ALIAS_TARGET: usize = 2;
/// The NT prefix of a junction's substitute name (`\??\C:\Users`), which File Explorer does not show.
const NT_PREFIX: &[u8] = b"\\??\\";

/// The «mark of the web»'s zones: 3 the Internet, 4 the Restricted sites.
const ZONE_INTERNET: u8 = 3;
const ZONE_RESTRICTED: u8 = 4;

/// One chunk's side data, keyed by base record; the texts in one buffer.
#[derive(Default)]
pub(crate) struct ChunkSide {
    text: Vec<u8>,
    /// `(entry, kind, start, end)` of the target in `text`.
    links: Vec<(u32, LinkKind, u32, u32)>,
    /// `(entry, start, end)` of the source in `text`.
    downloads: Vec<(u32, u32, u32)>,
    streams: Vec<(u32, u16)>,
    folders: Vec<(u32, u16)>,
}

/// Adds what record `p` (`rec`, fixup applied) holds for entry `entry`, its base record.
pub(crate) fn collect(p: &Record, rec: &[u8], entry: u32, out: &mut ChunkSide) {
    // The text offsets below fit a `u32`: a chunk's text is bounded by the chunk's bytes (4 MB by default).
    if p.base == 0 && p.is_dir {
        out.folders.push((entry, p.sequence));
    }
    if p.streams > 0 {
        out.streams.push((entry, p.streams));
    }
    if let Some(reparse) = p.reparse.and_then(|at| value(rec, at)) {
        let start = out.text.len();
        match link(reparse, &mut out.text) {
            Some(kind) => out
                .links
                .push((entry, kind, start as u32, out.text.len() as u32)),
            None => out.text.truncate(start),
        }
    }
    if let Some(source) = p
        .zone
        .and_then(|at| value(rec, at))
        .and_then(download_source)
    {
        let start = out.text.len() as u32;
        out.text.extend_from_slice(source.as_bytes());
        out.downloads.push((entry, start, out.text.len() as u32));
    }
}

/// The kind of link a reparse value is, its target appended to `text` as UTF-8; `None` for any other
/// reparse point (OneDrive placeholders, deduplication, compression) or a value that does not hold together.
fn link(reparse: &[u8], text: &mut Vec<u8>) -> Option<LinkKind> {
    let tag = u32_at(reparse, REPARSE_TAG_AT)?;
    let data_len = usize::from(u16_at(reparse, REPARSE_LEN_AT)?);
    let data = reparse.get(REPARSE_HEADER..REPARSE_HEADER + data_len)?;
    let (kind, names_at) = match tag {
        TAG_MOUNT_POINT => (LinkKind::Junction, JUNCTION_NAMES_AT),
        // A symbolic link carries its flags (relative or not) before the names.
        TAG_SYMLINK => (LinkKind::SymbolicLink, SYMLINK_NAMES_AT),
        TAG_APP_EXEC_LINK => {
            // The version, then NUL-terminated UTF-16 strings.
            let strings = data.get(APP_ALIAS_STRINGS_AT..)?.as_chunks::<2>().0;
            let target = strings
                .split(|unit| *unit == [0, 0])
                .nth(APP_ALIAS_TARGET)
                .filter(|units| !units.is_empty())?;
            push_utf16(target.as_flattened(), text);
            return Some(LinkKind::AppAlias);
        }
        _ => return None,
    };
    let field = |at: usize| u16_at(data, at).map(usize::from);
    let path = data.get(names_at..)?;
    let name = |offset: usize, len: usize| path.get(offset..offset.checked_add(len)?);
    // The print name is what File Explorer shows; the substitute name, without its NT prefix, when it is empty.
    let print = name(field(PRINT_OFFSET_AT)?, field(PRINT_LEN_AT)?)?;
    if !print.is_empty() {
        push_utf16(print, text);
        return Some(kind);
    }
    let start = text.len();
    push_utf16(
        name(field(SUBSTITUTE_OFFSET_AT)?, field(SUBSTITUTE_LEN_AT)?)?,
        text,
    );
    if text[start..].starts_with(NT_PREFIX) {
        text.drain(start..start + NT_PREFIX.len());
    }
    (text.len() > start).then_some(kind)
}

/// Where a file marked as downloaded came from, from its `Zone.Identifier` stream (`[ZoneTransfer]`, `ZoneId=3`,
/// `HostUrl=…`, `ReferrerUrl=…`): the download's address, else the page's, else empty. `None` when the stream marks
/// no zone of the internet. An address that is not UTF-8 counts as none.
pub(crate) fn download_source(zone: &[u8]) -> Option<&str> {
    let (mut zone_id, mut host, mut referrer) = (None, None, None);
    for line in zone.split(|&b| b == b'\n') {
        let Some(eq) = line.iter().position(|&b| b == b'=') else {
            continue;
        };
        let (key, value) = (line[..eq].trim_ascii(), line[eq + 1..].trim_ascii());
        if key.eq_ignore_ascii_case(b"ZoneId") {
            zone_id = std::str::from_utf8(value)
                .ok()
                .and_then(|v| v.parse::<u8>().ok());
        } else if key.eq_ignore_ascii_case(b"HostUrl") {
            host = Some(value);
        } else if key.eq_ignore_ascii_case(b"ReferrerUrl") {
            referrer = Some(value);
        }
    }
    if !matches!(zone_id, Some(ZONE_INTERNET | ZONE_RESTRICTED)) {
        return None;
    }
    let source = host
        .filter(|h| !h.is_empty())
        .or(referrer)
        .unwrap_or_default();
    Some(std::str::from_utf8(source).unwrap_or_default())
}

/// The chunks' data, sorted by entry into the tree's tables: of an entry found twice the first link or
/// download is kept, its stream counts are added. An entry at or past `entries` (an extension record
/// naming a base record the `$MFT` does not hold) is dropped: the hand-over refuses keys outside the tree.
pub(crate) fn merge(chunks: &[ChunkSide], entries: u32) -> Side {
    let mut side = Side::default();
    let mut links: Vec<(u32, LinkKind, &[u8])> = chunks
        .iter()
        .flat_map(|c| {
            c.links
                .iter()
                .map(move |&(e, k, s, t)| (e, k, text(c, s, t)))
        })
        .collect();
    links.retain(|l| l.0 < entries);
    links.sort_by_key(|l| l.0);
    links.dedup_by_key(|l| l.0);
    for (entry, kind, target) in links {
        if side.link_targets.push(target) {
            side.links.keys.push(entry);
            side.links.values.push(kind);
        }
    }
    let mut downloads: Vec<(u32, &[u8])> = chunks
        .iter()
        .flat_map(|c| c.downloads.iter().map(move |&(e, s, t)| (e, text(c, s, t))))
        .collect();
    downloads.retain(|d| d.0 < entries);
    downloads.sort_by_key(|d| d.0);
    downloads.dedup_by_key(|d| d.0);
    for (entry, source) in downloads {
        if side.download_sources.push(source) {
            side.downloads.push(entry);
        }
    }
    let mut streams: Vec<(u32, u16)> = chunks
        .iter()
        .flat_map(|c| c.streams.iter().copied())
        .collect();
    streams.retain(|s| s.0 < entries);
    streams.sort_by_key(|s| s.0);
    for (entry, count) in streams {
        if side.streams.keys.last() == Some(&entry) {
            if let Some(total) = side.streams.values.last_mut() {
                *total = total.saturating_add(count);
            }
        } else {
            side.streams.keys.push(entry);
            side.streams.values.push(count);
        }
    }
    side.folder_sequences = Keyed::from_unsorted(
        chunks
            .iter()
            .flat_map(|c| c.folders.iter().copied())
            .filter(|f| f.0 < entries)
            .collect(),
    );
    side
}

/// A chunk's text from `start` to `end`.
fn text(c: &ChunkSide, start: u32, end: u32) -> &[u8] {
    c.text.get(start as usize..end as usize).unwrap_or_default()
}

/// `$SDS` is written in blocks of 256 KiB, each followed by its mirror copy.
const SDS_BLOCK: usize = 0x4_0000;
/// A descriptor's header in `$SDS`: hash, security id, offset, length.
const SDS_HEADER: usize = 20;
const SDS_ID_AT: usize = 4;
const SDS_LEN_AT: usize = 16;
/// Entries start on a multiple of this.
const SDS_ALIGN: usize = 16;
/// A self-relative security descriptor: revision, padding, control, then the owner's offset.
const SD_OWNER_AT: usize = 4;
const SD_REVISION: u8 = 1;

/// The owners of every security descriptor in `$SDS`: each distinct owner's SID once, and the owner of each
/// descriptor by its number. A descriptor that does not hold together is skipped.
pub(crate) fn owners_from_sds(sds: &[u8]) -> (Packed, Keyed<OwnerId>) {
    let mut sids = Packed::default();
    // Each owner's number by its SID, for this function only: a lookup per descriptor in log time, whatever a
    // crafted `$SDS` holds.
    let mut known: BTreeMap<&[u8], OwnerId> = BTreeMap::new();
    let mut pairs = Vec::new();
    let mut pos = 0;
    while pos + SDS_HEADER <= sds.len() {
        let block_end = (pos / SDS_BLOCK + 1) * SDS_BLOCK;
        if !(pos / SDS_BLOCK).is_multiple_of(2) {
            pos = block_end;
            continue;
        }
        let id = u32_at(sds, pos + SDS_ID_AT);
        let len = u32_at(sds, pos + SDS_LEN_AT).map_or(0, |len| len as usize);
        // A padding entry, or one that would leave its block: the rest of the block holds nothing.
        let Some(entry) = sds
            .get(pos..pos.saturating_add(len))
            .filter(|_| len >= SDS_HEADER && pos + len <= block_end)
        else {
            pos = block_end;
            continue;
        };
        // `Tree::security` holds 16 bits, `SECURITY_OTHER` above: a larger number is never looked up.
        let id = id.filter(|&id| id < u32::from(SECURITY_OTHER));
        if let (Some(id), Some(sid)) = (id, owner_sid(&entry[SDS_HEADER..])) {
            let found = known.get(sid).copied();
            let owner = match found {
                Some(owner) => Some(owner),
                None => {
                    // A new owner, while its number fits an `OwnerId`.
                    let next = OwnerId::try_from(sids.len()).ok();
                    let next = next.filter(|_| sids.push(sid));
                    if let Some(next) = next {
                        known.insert(sid, next);
                    }
                    next
                }
            };
            if let Some(owner) = owner {
                pairs.push((id, owner));
            }
        }
        pos += len.next_multiple_of(SDS_ALIGN);
    }
    (sids, Keyed::from_unsorted(pairs))
}

/// The owner's SID in a self-relative security descriptor.
fn owner_sid(sd: &[u8]) -> Option<&[u8]> {
    if *sd.first()? != SD_REVISION {
        return None;
    }
    let at = u32_at(sd, SD_OWNER_AT)? as usize;
    if at == 0 {
        return None;
    }
    let rest = sd.get(at..)?;
    rest.get(..sid_len(rest)?)
}

/// A USN record's length and major version, then a version 2 or 3 record's time stamp, at these offsets.
const USN_LEN_AT: usize = 0;
const USN_VERSION_AT: usize = 4;
const USN_V2_TIME_AT: usize = 32;
const USN_V3_TIME_AT: usize = 48;

/// The time of the first record in the output of `FSCTL_READ_USN_JOURNAL` (the next USN, then the records), Unix
/// seconds; `None` when it holds no record it can read.
pub(crate) fn first_usn_time(buf: &[u8]) -> Option<u32> {
    let record = buf.get(size_of::<u64>()..)?;
    let len = u32_at(record, USN_LEN_AT)? as usize;
    let record = record.get(..len)?;
    let at = match u16_at(record, USN_VERSION_AT)? {
        2 => USN_V2_TIME_AT,
        3 => USN_V3_TIME_AT,
        _ => return None,
    };
    Some(filetime_to_unix(u64_at(record, at)?))
}

#[cfg(test)]
pub(crate) mod tests {
    use diskdome_core::LinkKind;

    use crate::record::unix_to_filetime;

    use super::{
        ChunkSide, SDS_BLOCK, download_source, first_usn_time, link, merge, owners_from_sds,
    };

    /// SYSTEM, S-1-5-18, and Administrators, S-1-5-32-544.
    const SYSTEM: [u8; 12] = [1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0];
    const ADMINISTRATORS: [u8; 16] = [1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 32, 2, 0, 0];

    fn utf16(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    /// A junction's or symbolic link's reparse value: substitute and print names.
    pub(crate) fn name_link(tag: u32, substitute: &str, print: &str) -> Vec<u8> {
        let (sub, pr) = (utf16(substitute), utf16(print));
        let flags = if tag == super::TAG_SYMLINK { 4 } else { 0 };
        let mut data = Vec::new();
        for v in [0, sub.len(), sub.len(), pr.len()] {
            data.extend_from_slice(&(v as u16).to_le_bytes());
        }
        data.extend(std::iter::repeat_n(0, flags));
        data.extend_from_slice(&sub);
        data.extend_from_slice(&pr);
        let mut out = tag.to_le_bytes().to_vec();
        out.extend_from_slice(&(data.len() as u16).to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(&data);
        out
    }

    fn link_text(reparse: &[u8]) -> Option<(LinkKind, String)> {
        let mut text = Vec::new();
        let kind = link(reparse, &mut text)?;
        Some((kind, String::from_utf8(text).expect("UTF-8")))
    }

    #[test]
    fn a_link_shows_its_print_name_or_its_target_without_the_nt_prefix() {
        let junction = name_link(super::TAG_MOUNT_POINT, "\\??\\C:\\Users", "C:\\Users");
        assert_eq!(
            link_text(&junction),
            Some((LinkKind::Junction, "C:\\Users".into()))
        );
        let unnamed = name_link(super::TAG_MOUNT_POINT, "\\??\\D:\\Data", "");
        assert_eq!(
            link_text(&unnamed),
            Some((LinkKind::Junction, "D:\\Data".into()))
        );
        let symlink = name_link(super::TAG_SYMLINK, "..\\é", "..\\é");
        assert_eq!(
            link_text(&symlink),
            Some((LinkKind::SymbolicLink, "..\\é".into()))
        );
    }

    #[test]
    fn an_app_alias_points_at_its_program() {
        let mut value = super::TAG_APP_EXEC_LINK.to_le_bytes().to_vec();
        let mut data = 3u32.to_le_bytes().to_vec();
        for s in [
            "Microsoft.App_8wekyb3d8bbwe",
            "Microsoft.App!App",
            "C:\\Program Files\\App\\app.exe",
            "0",
        ] {
            data.extend(utf16(s));
            data.extend([0, 0]);
        }
        value.extend((data.len() as u16).to_le_bytes());
        value.extend([0, 0]);
        value.extend(data);
        assert_eq!(
            link_text(&value),
            Some((LinkKind::AppAlias, "C:\\Program Files\\App\\app.exe".into()))
        );
    }

    #[test]
    fn a_reparse_value_that_lies_is_no_link() {
        let good = name_link(super::TAG_MOUNT_POINT, "\\??\\C:\\Users", "C:\\Users");
        // The data length past the value, a name past the data, a cloud placeholder's tag, a cut header.
        let mut long = good.clone();
        long[4] = 0xFF;
        let mut name_past = good.clone();
        name_past[8 + 6] = 0xFF;
        let mut cloud = good.clone();
        cloud[..4].copy_from_slice(&0x9000_601Au32.to_le_bytes());
        for (case, value) in [
            ("data length", long),
            ("print name", name_past),
            ("tag", cloud),
            ("cut", good[..6].to_vec()),
        ] {
            assert_eq!(link_text(&value), None, "{case}");
        }
    }

    #[test]
    fn the_mark_of_the_web_gives_the_download_address_first() {
        let both = b"[ZoneTransfer]\r\nZoneId=3\r\nReferrerUrl=https://example.com/\r\nHostUrl=https://cdn.example.com/a.zip\r\n";
        assert_eq!(download_source(both), Some("https://cdn.example.com/a.zip"));
        let page = b"[ZoneTransfer]\r\nZoneId=4\r\nReferrerUrl=https://example.com/\r\n";
        assert_eq!(download_source(page), Some("https://example.com/"));
        assert_eq!(
            download_source(b"[ZoneTransfer]\r\nZoneId=3\r\n"),
            Some(""),
            "marked, no address"
        );
        assert_eq!(
            download_source(b"[ZoneTransfer]\r\nZoneId=3\r\nHostUrl=\xFF\r\n"),
            Some(""),
            "not UTF-8"
        );
        assert_eq!(
            download_source(b"[ZoneTransfer]\r\nZoneId=1\r\nHostUrl=x\r\n"),
            None,
            "the intranet"
        );
        assert_eq!(download_source(b"ZoneId"), None, "no zone");
    }

    /// A `$SDS` entry for descriptor `id` owned by `sid`, padded to 16 bytes.
    fn sds_entry(id: u32, sid: &[u8]) -> Vec<u8> {
        let mut sd = vec![1, 0, 0x04, 0x80];
        sd.extend(20u32.to_le_bytes()); // owner right after the 20-byte descriptor header
        sd.extend([0; 12]);
        sd.extend_from_slice(sid);
        let len = 20 + sd.len();
        let mut e = 0u32.to_le_bytes().to_vec();
        e.extend(id.to_le_bytes());
        e.extend(0u64.to_le_bytes());
        e.extend((len as u32).to_le_bytes());
        e.extend(sd);
        e.resize(len.next_multiple_of(16), 0);
        e
    }

    #[test]
    fn owners_are_read_from_sds_once_each_and_its_mirror_skipped() {
        let mut sds = [
            sds_entry(256, &SYSTEM),
            sds_entry(257, &ADMINISTRATORS),
            sds_entry(258, &SYSTEM),
        ]
        .concat();
        sds.resize(SDS_BLOCK, 0);
        // The mirror copy of the first block, which would add nothing, then a second block.
        sds.extend(sds.clone());
        sds.extend(sds_entry(300, &ADMINISTRATORS));
        // A number the model's 16 bits never hold (`SECURITY_OTHER` and above): not kept.
        sds.extend(sds_entry(65_535, &ADMINISTRATORS));
        let (sids, owners) = owners_from_sds(&sds);
        assert_eq!(sids.len(), 2, "each owner once");
        assert_eq!(sids.get(0), Some(&SYSTEM[..]));
        assert_eq!(owners.keys, vec![256, 257, 258, 300]);
        assert_eq!(owners.values, vec![0, 1, 0, 1]);
    }

    #[test]
    fn a_descriptor_that_lies_is_skipped() {
        let good = sds_entry(256, &SYSTEM);
        // A length past the block, a length under the header, an owner's offset past the descriptor, a SID cut short.
        let mut past = good.clone();
        past[16..20].copy_from_slice(&(SDS_BLOCK as u32).to_le_bytes());
        let mut short = good.clone();
        short[16..20].copy_from_slice(&4u32.to_le_bytes());
        let mut offset = good.clone();
        offset[24..28].copy_from_slice(&999u32.to_le_bytes());
        let mut cut = good.clone();
        cut[20 + 20 + 1] = 15;
        for (case, entry) in [
            ("past", past),
            ("short", short),
            ("offset", offset),
            ("cut", cut),
        ] {
            let sds = [entry, sds_entry(257, &ADMINISTRATORS)].concat();
            let (_, owners) = owners_from_sds(&sds);
            assert!(owners.get(256).is_none(), "{case}");
        }
    }

    #[test]
    fn chunks_merge_sorted_by_entry() {
        let mut a = ChunkSide::default();
        let mut b = ChunkSide::default();
        b.text.extend_from_slice(b"C:\\Usershttps://x");
        b.links.push((9, LinkKind::Junction, 0, 8));
        b.downloads.push((4, 8, 17));
        a.text.extend_from_slice(b"D:\\");
        a.links.push((20, LinkKind::SymbolicLink, 0, 3));
        // A record's streams found in its base record and in an extension record of another chunk.
        a.streams.push((4, 1));
        b.streams.push((4, 2));
        a.folders.push((30, 2));
        b.folders.push((5, 1));
        let side = merge(&[a, b], 31);
        assert_eq!(side.links.keys, vec![9, 20]);
        assert_eq!(side.link_targets.text(0), Some("C:\\Users"));
        assert_eq!(side.downloads, vec![4]);
        assert_eq!(side.download_sources.text(0), Some("https://x"));
        assert_eq!(side.streams.get(4), Some(&3));
        assert_eq!(side.folder_sequences.keys, vec![5, 30]);
    }

    #[test]
    fn an_entry_the_tree_does_not_hold_is_dropped() {
        let mut c = ChunkSide::default();
        c.text.extend_from_slice(b"C:\\https://x");
        // An extension record naming base record 99 of a 10-record `$MFT`, and the last record kept.
        c.links.push((99, LinkKind::Junction, 0, 3));
        c.downloads.push((99, 3, 12));
        c.streams.push((99, 1));
        c.streams.push((9, 1));
        c.folders.push((99, 1));
        let side = merge(&[c], 10);
        assert!(side.links.is_empty() && side.link_targets.is_empty());
        assert!(side.downloads.is_empty() && side.download_sources.is_empty());
        assert_eq!(side.streams.keys, vec![9]);
        assert!(side.folder_sequences.is_empty());
    }

    #[test]
    fn the_journals_first_time_is_read_from_its_first_record() {
        let mut buf = 77u64.to_le_bytes().to_vec();
        let mut record = vec![0u8; 64];
        record[..4].copy_from_slice(&64u32.to_le_bytes());
        record[4..6].copy_from_slice(&2u16.to_le_bytes());
        record[32..40].copy_from_slice(&unix_to_filetime(1_700_000_000).to_le_bytes());
        buf.extend(&record);
        assert_eq!(first_usn_time(&buf), Some(1_700_000_000));
        assert_eq!(first_usn_time(&buf[..8]), None, "no record");
        let mut long = buf.clone();
        long[8..12].copy_from_slice(&999u32.to_le_bytes());
        assert_eq!(first_usn_time(&long), None, "a length past the bytes");
        let mut v4 = buf;
        v4[12..14].copy_from_slice(&4u16.to_le_bytes());
        assert_eq!(first_usn_time(&v4), None, "a version without a time");
    }
}
