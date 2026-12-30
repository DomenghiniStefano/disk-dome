//! The scan pipeline: the `$MFT` is cut into chunks, a pool of threads reads and parses them, each
//! writing straight into the slots of its own records (the record number is the slot index), then
//! each chunk's names become a page of the tree's names (nothing is copied), the records spread over
//! several MFT records (attribute lists, extra hard links) are merged, and the tree is linked and summed.
//!
//! Each thread reads and then parses its chunk: while some wait on the drive the others parse, so
//! reading and parsing overlap without a queue.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use diskdome_core::{
    Entry, FinishStats, NONE, SECURITY_OTHER, ScanProgress, Tree, VolumeFacts, attr, clusters, flag,
};

use crate::buf::AlignedBuf;
use crate::record::{NS_DOS, Record, apply_fixup, parse, push_name_utf8};
use crate::side::{self, ChunkSide};

/// Record number of the root folder (`.`) on every NTFS volume.
const ROOT_RECORD: u32 = 5;
/// Record number of `$BadClus`, whose `$Bad` stream is a sparse map as large as the volume: its
/// streams take no real space and are not counted.
const BADCLUS_RECORD: u64 = 8;
/// The shortest file record a source may have (NTFS writes 1024 or 4096 bytes).
const MIN_RECORD_SIZE: usize = 512;
/// Bytes of names reserved per record of a chunk: a name takes ~25 bytes, a little more spares a regrowth.
const NAME_BYTES_PER_RECORD: usize = 28;
/// A chunk that ran but left no output: a bug, said rather than lost.
const CHUNK_WITHOUT_OUTPUT: ScanError = ScanError::BadMft("chunk without output");

/// While the scan runs, [`flag::PRESENT`] marks a base record in use; `settle_flags` keeps it only on one with a
/// name. `DOS_NAME`, the scan's own mark in core's reserved bit, says the slot's name is a DOS 8.3 alias a long name
/// found later replaces; cleared before `Tree::finish`.
const DOS_NAME: u8 = flag::SCAN_SCRATCH;

/// Why a scan could not run. Codes and values only: the interface turns them into sentences.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanError {
    /// Opening the volume was refused: administrator rights are needed.
    NotAdmin,
    /// The volume is not NTFS.
    NotNtfs,
    /// An OS call failed: which one and its error code.
    Io { op: &'static str, code: i32 },
    /// The `$MFT` layout is not what was expected.
    BadMft(&'static str),
    /// Memory for the buffers could not be allocated.
    OutOfMemory,
    /// Reading a volume's `$MFT` is not available on this platform.
    Unsupported,
    /// The interface asked the scan to stop.
    Stopped,
}

impl std::fmt::Display for ScanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ScanError::NotAdmin => write!(f, "administrator rights are needed to read the $MFT"),
            ScanError::NotNtfs => write!(f, "the volume is not NTFS"),
            ScanError::Io { op, code } => write!(f, "{op} failed (OS error {code})"),
            ScanError::BadMft(what) => write!(f, "unexpected $MFT layout: {what}"),
            ScanError::OutOfMemory => write!(f, "out of memory"),
            ScanError::Unsupported => write!(f, "reading the $MFT needs Windows"),
            ScanError::Stopped => write!(f, "the scan was stopped"),
        }
    }
}

impl std::error::Error for ScanError {}

/// Where the `$MFT` bytes come from: a volume, a dump file, memory or a generator.
pub trait Source: Sync {
    type Reader<'a>: ChunkReader + Send
    where
        Self: 'a;
    /// A reader for one thread (a volume reader opens its own handle: synchronous reads on a shared
    /// handle are serialised by Windows).
    fn open_reader(&self) -> Result<Self::Reader<'_>, ScanError>;
    /// Bytes of `$MFT` holding records (its valid data length).
    fn len(&self) -> u64;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Bytes per file record (1024 or 4096).
    fn record_size(&self) -> usize;
    /// Offsets and lengths of reads must be multiples of this (the cluster size for a volume).
    fn alignment(&self) -> usize;
    /// The volume's cluster size: the unit of the size on disk.
    fn cluster_size(&self) -> u32 {
        DEFAULT_CLUSTER
    }
    /// Hands `$Secure`'s `$SDS` stream, every security descriptor of the volume, to `read`: where the owners come
    /// from. Nothing where there is none to read (a dump, a generator); the error when a volume's cannot be read.
    fn security_descriptors(&self, _read: &mut dyn FnMut(&[u8])) -> Result<(), ScanError> {
        Ok(())
    }
    /// The USN journal: the bytes of records it holds, and the output of `FSCTL_READ_USN_JOURNAL` from its first
    /// record. `None` where there is none to read.
    fn journal(&self) -> Option<(u64, Vec<u8>)> {
        None
    }
}

pub trait ChunkReader {
    /// Fills `buf` with the `$MFT` bytes starting at `offset` (bytes past the end read as zero).
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<(), ScanError>;
}

#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub threads: usize,
    pub chunk_bytes: usize,
}

/// Threads of the pool. Fixed, not derived from the cores: on an NVMe drive more concurrent reads
/// slow the `$MFT` down instead of speeding it up (14 GB `$MFT` on a KIOXIA XG8, 2026-11-26, read
/// alone: 4–8 threads 4.6–5.6 s, 16 in 10 s, 32 in 15–30 s, 64 in 45 s; full scan 5.8–7.1 s with
/// 4–10 threads, 29 s with 32), and on a slower drive the
/// read rate does not depend on the threads at all (Crucial P3, ~640 MB/s with any count).
pub const DEFAULT_THREADS: usize = 8;
/// Bytes per read: 4 MB beat 1 MB and 16 MB on the same drive.
pub const DEFAULT_CHUNK_BYTES: usize = 4 << 20;
/// The cluster size of a source that does not know its own (NTFS's default).
pub const DEFAULT_CLUSTER: u32 = 4096;

impl Default for Options {
    fn default() -> Self {
        Self {
            threads: DEFAULT_THREADS,
            chunk_bytes: DEFAULT_CHUNK_BYTES,
        }
    }
}

/// What a read-only pass measured.
#[derive(Debug, Clone, Copy)]
pub struct ReadReport {
    pub bytes: u64,
    pub wall: Duration,
    pub threads: usize,
    pub chunk_bytes: usize,
}

/// What a scan measured.
#[derive(Debug, Clone, Copy, Default)]
pub struct ScanReport {
    pub mft_bytes: u64,
    pub records: u64,
    pub threads: usize,
    pub chunk_bytes: usize,
    /// Reading and parsing, overlapped.
    pub read_parse: Duration,
    /// Handing the names over as pages and merging extension records and extra hard links.
    pub merge: Duration,
    /// Linking children and summing folder totals.
    pub finish: Duration,
    /// Sorting the side tables and reading the owners and the journal's numbers (part of `merge`).
    pub side: Duration,
    /// Records in use, base and extension.
    pub records_in_use: u64,
    pub extension_records: u64,
    pub extra_links: u64,
    pub tree: FinishStats,
    /// Why the owners could not be read from `$Secure`: the scan goes on without them (`owner:` matches nothing).
    pub owners_unread: Option<ScanError>,
}

fn chunk_len(source: &impl Source, opts: &Options) -> usize {
    let unit = source.record_size().max(source.alignment()).max(1);
    (opts.chunk_bytes / unit).max(1) * unit
}

/// Runs `work(chunk_index, offset, valid_bytes, reader, buffer)` for every chunk on `opts.threads`
/// threads, stopping at the first error.
fn for_each_chunk<S, F>(source: &S, opts: &Options, chunk: usize, work: F) -> Result<(), ScanError>
where
    S: Source,
    F: Fn(usize, u64, usize, &mut [u8]) -> Result<(), ScanError> + Sync,
{
    let total = source.len();
    let chunks = total.div_ceil(chunk as u64) as usize;
    let next = std::sync::atomic::AtomicUsize::new(0);
    let failed = AtomicBool::new(false);
    let error: Mutex<Option<ScanError>> = Mutex::new(None);
    let align = source.alignment().max(1) as u64;

    std::thread::scope(|scope| {
        for _ in 0..opts.threads.max(1) {
            scope.spawn(|| {
                let run = || -> Result<(), ScanError> {
                    let mut reader = source.open_reader()?;
                    let mut buf = AlignedBuf::new(chunk).ok_or(ScanError::OutOfMemory)?;
                    let buf = buf.as_mut_slice();
                    loop {
                        if failed.load(Ordering::Relaxed) {
                            return Ok(());
                        }
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        if index >= chunks {
                            return Ok(());
                        }
                        let offset = index as u64 * chunk as u64;
                        let valid = (total - offset).min(chunk as u64);
                        let read_len = valid.div_ceil(align) * align;
                        let read_len = (read_len as usize).min(buf.len());
                        reader.read_at(offset, &mut buf[..read_len])?;
                        work(index, offset, valid as usize, &mut buf[..read_len])?;
                    }
                };
                if let Err(e) = run() {
                    failed.store(true, Ordering::Relaxed);
                    if let Ok(mut slot) = error.lock() {
                        slot.get_or_insert(e);
                    }
                }
            });
        }
    });
    // `thread::scope` re-raises a worker's panic, so no panicked worker reaches this line and the lock is never
    // poisoned here.
    error
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner)
        .map_or(Ok(()), Err)
}

/// Reads the whole `$MFT` without parsing it: the drive's side of the budget.
pub fn read_only(source: &impl Source, opts: &Options) -> Result<ReadReport, ScanError> {
    let chunk = chunk_len(source, opts);
    let start = Instant::now();
    for_each_chunk(source, opts, chunk, |_, _, _, buf| {
        // Touch the data so nothing can be optimised away.
        std::hint::black_box(buf.first());
        Ok(())
    })?;
    Ok(ReadReport {
        bytes: source.len(),
        wall: start.elapsed(),
        threads: opts.threads,
        chunk_bytes: chunk,
    })
}

/// A name or hard link found outside its record's own slot.
#[derive(Clone, Copy)]
enum Extra {
    /// A name of record `rec` (from an extension record, or a second parent folder).
    Link {
        rec: u32,
        parent: u32,
        name_off: u32,
        name_len: u16,
        namespace: u8,
    },
    /// Sizes of record `rec` found in one of its extension records: the unnamed stream's size if
    /// it is there, and the size on disk of the streams there (added to the record's).
    Data {
        rec: u32,
        size: Option<u64>,
        /// Clusters.
        alloc: u32,
        fragmented: bool,
    },
}

/// One chunk's output besides its slots.
#[derive(Default)]
struct ChunkOut {
    names: Vec<u8>,
    extras: Vec<Extra>,
    side: ChunkSide,
    records_in_use: u64,
    extension_records: u64,
    /// Base records in use, for the live counters: files, folders and the files' bytes.
    files: u64,
    folders: u64,
    bytes: u64,
}

/// The slots of one chunk's records.
struct Slots<'a> {
    name_off: &'a mut [u32],
    name_len: &'a mut [u16],
    parent: &'a mut [u32],
    size: &'a mut [u64],
    alloc: &'a mut [u32],
    mtime: &'a mut [u32],
    ctime: &'a mut [u32],
    flags: &'a mut [u8],
    attrs: &'a mut [u16],
    security: &'a mut [u16],
}

fn to_u32(n: u64) -> u32 {
    u32::try_from(n).unwrap_or(NONE)
}

fn parse_chunk(
    buf: &mut [u8],
    first_record: u64,
    rs: usize,
    cluster: u32,
    slots: &mut Slots<'_>,
) -> ChunkOut {
    let mut out = ChunkOut {
        names: Vec::with_capacity(buf.len() / rs * NAME_BYTES_PER_RECORD),
        ..ChunkOut::default()
    };
    for (k, rec) in buf.chunks_exact_mut(rs).enumerate() {
        if k >= slots.flags.len() {
            break;
        }
        if !apply_fixup(rec) {
            continue;
        }
        let Some(p) = parse(rec) else {
            continue;
        };
        let rec: &[u8] = rec;
        out.records_in_use += 1;
        let number = first_record + k as u64;
        if p.base == 0 {
            side::collect(&p, rec, to_u32(number), &mut out.side);
            store_base_record(&p, rec, number, k, cluster, slots, &mut out);
        } else {
            let base = to_u32(p.base);
            side::collect(&p, rec, base, &mut out.side);
            store_extension_record(&p, rec, base, cluster, &mut out);
        }
    }
    out
}

/// An extension record of base record `base`: its sizes and names go to `out.extras`, merged once every chunk is
/// read (the base record may lie in another chunk).
fn store_extension_record(p: &Record, rec: &[u8], base: u32, cluster: u32, out: &mut ChunkOut) {
    out.extension_records += 1;
    if p.data.is_some() || p.stream_alloc > 0 || p.fragmented {
        out.extras.push(Extra::Data {
            rec: base,
            size: p.data.map(|d| d.0),
            alloc: clusters(p.data.map_or(0, |d| d.1) + p.stream_alloc, cluster),
            fragmented: p.fragmented,
        });
    }
    for name in p.names() {
        let name_off = out.names.len() as u32;
        let len = push_name_utf8(rec, name, &mut out.names);
        out.extras.push(Extra::Link {
            rec: base,
            parent: to_u32(name.parent),
            name_off,
            name_len: len as u16,
            namespace: name.namespace,
        });
    }
}

/// Base record `number`, slot `k` of the chunk: written into its slot, its names past the first to `out.extras`.
fn store_base_record(
    p: &Record,
    rec: &[u8],
    number: u64,
    k: usize,
    cluster: u32,
    slots: &mut Slots<'_>,
    out: &mut ChunkOut,
) {
    slots.mtime[k] = p.mtime;
    slots.ctime[k] = p.ctime;
    slots.attrs[k] = attr::from_windows(p.attributes);
    slots.security[k] = u16::try_from(p.security_id).unwrap_or(SECURITY_OTHER);
    let mut f = flag::PRESENT;
    if p.is_dir {
        f |= flag::DIR;
    }
    if p.fragmented {
        f |= flag::FRAGMENTED;
    }
    if p.names().len() > 1 {
        f |= flag::HARD_LINKS;
    }
    if let Some((size, _)) = p.data {
        slots.size[k] = size;
    }
    if p.is_dir {
        out.folders += 1;
    } else {
        out.files += 1;
        // A corrupt record may give a size near `u64::MAX`: the live count saturates instead of overflowing.
        out.bytes = out.bytes.saturating_add(slots.size[k]);
    }
    let streams = if number == BADCLUS_RECORD {
        0
    } else {
        p.stream_alloc
    };
    slots.alloc[k] = clusters(p.data.map_or(0, |d| d.1) + streams, cluster);
    for (i, name) in p.names().iter().enumerate() {
        let name_off = out.names.len() as u32;
        let len = push_name_utf8(rec, name, &mut out.names) as u16;
        if i == 0 {
            slots.name_off[k] = name_off;
            slots.name_len[k] = len;
            slots.parent[k] = to_u32(name.parent);
            if name.namespace == NS_DOS {
                f |= DOS_NAME;
            }
        } else {
            out.extras.push(Extra::Link {
                rec: to_u32(number),
                parent: to_u32(name.parent),
                name_off,
                name_len: len,
                namespace: name.namespace,
            });
        }
    }
    slots.flags[k] = f;
}

/// Scans the `$MFT` into a [`Tree`] whose entry `i` is MFT record `i` (extra hard links appended
/// after the last record), with folder totals summed.
pub fn scan(source: &impl Source, opts: &Options) -> Result<(Tree, ScanReport), ScanError> {
    scan_with_progress(source, opts, &ScanProgress::default())
}

/// [`scan`], counting what each chunk read into `progress` (records in use before the merge: a live count, not the
/// tree's) and ending with [`ScanError::Stopped`] at the next chunk once `progress.request_stop()` is called.
pub fn scan_with_progress(
    source: &impl Source,
    opts: &Options,
    progress: &ScanProgress,
) -> Result<(Tree, ScanReport), ScanError> {
    let rs = source.record_size();
    if rs < MIN_RECORD_SIZE || source.alignment() == 0 {
        return Err(ScanError::BadMft("record size"));
    }
    let chunk = chunk_len(source, opts);
    let per_chunk = chunk / rs;
    let records = source.len() / rs as u64;
    let n = usize::try_from(records).map_err(|_| ScanError::BadMft("too many records"))?;
    if n >= NONE as usize {
        return Err(ScanError::BadMft("too many records"));
    }
    let mut report = ScanReport {
        mft_bytes: source.len(),
        records,
        threads: opts.threads,
        chunk_bytes: chunk,
        ..ScanReport::default()
    };

    let mut tree = Tree::with_slots(n);
    let cluster = source.cluster_size();
    tree.cluster_size = cluster;
    let start = Instant::now();
    let mut outs = {
        let slots = chunk_slots(&mut tree, per_chunk);
        progress.expect_records(records);
        read_and_parse(source, opts, chunk, cluster, &slots, progress)?
    };
    report.read_parse = start.elapsed();

    let start = Instant::now();
    let bases = rebase_names(&mut tree, &mut outs, per_chunk, n);
    report.extension_records = outs.iter().map(|o| o.extension_records).sum();
    apply_data_extras(&mut tree, &outs);
    report.extra_links = append_links(&mut tree, &outs, &bases);
    let side_start = Instant::now();
    attach_side(&mut tree, source, outs, &mut report);
    report.side = side_start.elapsed();
    settle_flags(&mut tree);
    report.merge = start.elapsed();

    let start = Instant::now();
    report.tree = tree.finish(ROOT_RECORD);
    report.finish = start.elapsed();
    Ok((tree, report))
}

/// One `Slots` per chunk of `per_chunk` records, each borrowing its own range of every array of `tree`.
fn chunk_slots(tree: &mut Tree, per_chunk: usize) -> Vec<Mutex<Option<Slots<'_>>>> {
    tree.name_off
        .chunks_mut(per_chunk)
        .zip(tree.name_len.chunks_mut(per_chunk))
        .zip(tree.parent.chunks_mut(per_chunk))
        .zip(tree.size.chunks_mut(per_chunk))
        .zip(tree.alloc.chunks_mut(per_chunk))
        .zip(tree.mtime.chunks_mut(per_chunk))
        .zip(tree.ctime.chunks_mut(per_chunk))
        .zip(tree.flags.chunks_mut(per_chunk))
        .zip(tree.attrs.chunks_mut(per_chunk))
        .zip(tree.security.chunks_mut(per_chunk))
        .map(
            |(
                ((((((((name_off, name_len), parent), size), alloc), mtime), ctime), flags), attrs),
                security,
            )| {
                Mutex::new(Some(Slots {
                    name_off,
                    name_len,
                    parent,
                    size,
                    alloc,
                    mtime,
                    ctime,
                    flags,
                    attrs,
                    security,
                }))
            },
        )
        .collect()
}

/// Reads and parses every chunk into its `slots`, counting into `progress`; each chunk's output besides its slots,
/// in chunk order.
fn read_and_parse(
    source: &impl Source,
    opts: &Options,
    chunk: usize,
    cluster: u32,
    slots: &[Mutex<Option<Slots<'_>>>],
    progress: &ScanProgress,
) -> Result<Vec<ChunkOut>, ScanError> {
    let rs = source.record_size();
    let outs: Vec<Mutex<Option<ChunkOut>>> = slots.iter().map(|_| Mutex::new(None)).collect();
    for_each_chunk(source, opts, chunk, |index, offset, valid, buf| {
        if progress.stop_requested() {
            return Err(ScanError::Stopped);
        }
        let mut slot = slots
            .get(index)
            .and_then(|m| m.lock().ok())
            .and_then(|mut g| g.take())
            .ok_or(ScanError::BadMft("chunk without slots"))?;
        let first = offset / rs as u64;
        let out = parse_chunk(&mut buf[..valid], first, rs, cluster, &mut slot);
        progress.add(out.files, out.folders, out.bytes);
        progress.read_records((valid / rs) as u64);
        let place = outs.get(index).ok_or(CHUNK_WITHOUT_OUTPUT)?;
        // As in `for_each_chunk`: `thread::scope` re-raises a worker's panic, so this lock is never poisoned.
        *place.lock().unwrap_or_else(PoisonError::into_inner) = Some(out);
        Ok(())
    })?;
    // Every chunk ran once `for_each_chunk` returns `Ok`: an output missing is a bug, said rather than lost (its
    // names gone, every later chunk's name offsets would be wrong).
    outs.into_iter()
        .map(|m| {
            m.into_inner()
                .unwrap_or_else(PoisonError::into_inner)
                .ok_or(CHUNK_WITHOUT_OUTPUT)
        })
        .collect()
}

/// Hands each chunk's names to the tree as a page (nothing is copied) and rebases the offsets in the chunk's slots;
/// returns each chunk's base, which its extras need too.
fn rebase_names(tree: &mut Tree, outs: &mut [ChunkOut], per_chunk: usize, n: usize) -> Vec<u32> {
    let mut bases = Vec::with_capacity(outs.len());
    for (index, out) in outs.iter_mut().enumerate() {
        let base = tree.names.push_page(std::mem::take(&mut out.names));
        bases.push(base);
        let first = index * per_chunk;
        let last = (first + per_chunk).min(n);
        for off in &mut tree.name_off[first..last] {
            *off += base;
        }
    }
    bases
}

/// Adds the sizes found in extension records to their base records: first, so every extra link copies its file's
/// final size.
fn apply_data_extras(tree: &mut Tree, outs: &[ChunkOut]) {
    for out in outs {
        for extra in &out.extras {
            if let Extra::Data {
                rec,
                size,
                alloc,
                fragmented,
            } = *extra
                && let Some(a) = tree.alloc.get_mut(rec as usize)
            {
                *a = a.saturating_add(alloc);
                if let Some(size) = size {
                    tree.size[rec as usize] = size;
                }
                if fragmented {
                    tree.flags[rec as usize] |= flag::FRAGMENTED;
                }
            }
        }
    }
}

/// Gives each record the best of its names found elsewhere and appends its other hard links as entries; returns the
/// number of links appended.
fn append_links(tree: &mut Tree, outs: &[ChunkOut], bases: &[u32]) -> u64 {
    // Room for every link at once, so the arrays never double.
    let links = outs
        .iter()
        .flat_map(|o| o.extras.iter())
        .filter(|e| matches!(e, Extra::Link { .. }))
        .count();
    tree.reserve_exact(links);
    let mut appended = 0;
    for (out, &base) in outs.iter().zip(bases) {
        for extra in &out.extras {
            match *extra {
                Extra::Data { .. } => {}
                Extra::Link {
                    rec,
                    parent,
                    name_off,
                    name_len,
                    namespace,
                } => {
                    let r = rec as usize;
                    let Some(&f) = tree.flags.get(r) else {
                        continue;
                    };
                    if f & flag::PRESENT == 0 {
                        continue;
                    }
                    let name_off = name_off + base;
                    let better = f & DOS_NAME != 0 && namespace != NS_DOS;
                    if tree.name_len[r] == 0 || (tree.parent[r] == parent && better) {
                        tree.name_off[r] = name_off;
                        tree.name_len[r] = name_len;
                        tree.parent[r] = parent;
                        tree.flags[r] = if namespace == NS_DOS {
                            f | DOS_NAME
                        } else {
                            f & !DOS_NAME
                        };
                    } else if namespace != NS_DOS {
                        // Another hard link (in another folder, or in the same one under another
                        // name); a DOS alias found here belongs to a name already listed.
                        // Folders cannot be hard-linked: an extra link is always a file. As in
                        // WizTree, every link shows the file's size, but its clusters are counted
                        // once (on the first link).
                        tree.flags[r] |= flag::HARD_LINKS;
                        let keep = tree.flags[r] & flag::FRAGMENTED;
                        tree.push(Entry {
                            name_off,
                            name_len,
                            parent,
                            size: tree.size[r],
                            alloc: 0,
                            mtime: tree.mtime[r],
                            ctime: tree.ctime[r],
                            flags: flag::PRESENT | flag::EXTRA_LINK | flag::HARD_LINKS | keep,
                            attrs: tree.attrs[r],
                            security: tree.security[r],
                        });
                        appended += 1;
                    }
                }
            }
        }
    }
    appended
}

/// Merges the chunks' side tables into the tree, reads the owners from `$Secure` and the journal's numbers, and
/// records the volume's facts; counts the records in use and says why the owners are missing into `report`. The
/// chunks' outputs are freed before the merge.
fn attach_side(
    tree: &mut Tree,
    source: &impl Source,
    mut outs: Vec<ChunkOut>,
    report: &mut ScanReport,
) {
    let sides: Vec<ChunkSide> = outs
        .iter_mut()
        .map(|o| std::mem::take(&mut o.side))
        .collect();
    let records_in_use = outs.iter().map(|o| o.records_in_use).sum();
    drop(outs);
    tree.side = side::merge(&sides, to_u32(tree.len() as u64));
    drop(sides);
    report.owners_unread = source
        .security_descriptors(&mut |sds| {
            (tree.side.owner_sids, tree.side.owners) = side::owners_from_sds(sds);
        })
        .err();
    let (usn_bytes, usn_first_time) = source.journal().map_or((0, 0), |(bytes, read)| {
        (bytes, side::first_usn_time(&read).unwrap_or(0))
    });
    tree.volume = Some(VolumeFacts {
        cluster: tree.cluster_size,
        mft_bytes: source.len(),
        mft_records_in_use: records_in_use,
        usn_bytes,
        usn_first_time,
    });
    report.records_in_use = records_in_use;
}

/// Turns the scan's flags into the tree's: a base record in use with a name (or the root) stays present, anything
/// else is no entry. A folder record in use but with no name is no entry: its sequence number goes too, as the hand-over
/// refuses one on anything but a folder.
fn settle_flags(tree: &mut Tree) {
    for (i, f) in tree.flags.iter_mut().enumerate() {
        let named = tree.name_len[i] > 0 || i == ROOT_RECORD as usize;
        *f = if *f & flag::PRESENT != 0 && named {
            *f & !DOS_NAME
        } else {
            0
        };
    }
    let flags = &tree.flags;
    tree.side
        .folder_sequences
        .retain(|i| flags.get(i as usize).is_some_and(|f| f & flag::DIR != 0));
}
