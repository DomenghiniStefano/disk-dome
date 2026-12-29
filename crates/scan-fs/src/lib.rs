//! Directory-walking scanner.
//!
//! Used where the `$MFT` cannot be read: other file systems, single folders, network paths, the
//! "no administrator rights" scan mode, and macOS. Walks folders in parallel and
//! fills the same data model as the NTFS scanner. See `docs/architecture.md`.
//!
//! Folders are listed by [`diskdome_platform::listing`]: from the folder itself, without opening each
//! file. Symlinks and junctions are listed (size 0, [`attr::REPARSE_POINT`]) and never followed, so a
//! cycle or a second path to the same folder is not counted twice. A file with several names (hard
//! links, many in `Windows\WinSxS` and `System32`) is listed under each with its size, and on NTFS its
//! clusters are counted once, as the `$MFT` scan does ([`flag::EXTRA_LINK`] on the names met after the
//! first, which alone does not know it has others). Off NTFS (macOS, FAT, ReFS) each name still takes
//! its clusters. Attributes are Windows' own where the listing has them (0 elsewhere, but for links);
//! an online-only file (offline, or downloaded from the cloud when opened or read) takes no clusters
//! (`docs/screens.md` § 4.9). The security descriptor stays 0.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use diskdome_core::{Entry, ScanProgress, Tree, attr, flag};
use diskdome_platform::listing::{ItemKind, Lister};

/// Size on disk is estimated as the logical size rounded up to clusters of this many bytes: a folder
/// walk does not know the volume's real cluster size portably.
const ESTIMATED_CLUSTER: u32 = 4096;
/// Most walker threads: the cap the NTFS reader measured (`diskdome_scan_ntfs::DEFAULT_THREADS`).
const MAX_THREADS: usize = 8;
/// `Ref::part` of the root, which no worker's part is.
const ROOT_PART: u16 = u16::MAX;

/// A walked folder.
pub struct FolderScan {
    /// Finished (`Tree::finish` called): folder totals are valid, also when stopped.
    pub tree: Tree,
    /// `true` when `progress.request_stop()` ended the walk early: the tree holds what was read.
    pub stopped: bool,
    /// Folders that could not be listed (access denied, vanished): counted, skipped, never fatal.
    pub unreadable: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanError {
    /// The root does not exist or cannot be opened.
    RootNotFound,
    /// The root is a file, not a folder.
    RootNotFolder,
    /// The root exists but cannot be listed.
    RootDenied,
}

/// Walks `root` on a few threads into a finished [`Tree`]; the root's name is `root` as given, the
/// sizes on disk are estimates (logical size rounded up to 4 KiB, `cluster_size` 4096).
///
/// `progress` is counted once per folder and its stop request is checked once per folder.
pub fn scan(root: &Path, progress: &ScanProgress) -> Result<FolderScan, ScanError> {
    let meta = fs::metadata(root).map_err(|_| ScanError::RootNotFound)?;
    if !meta.is_dir() {
        return Err(ScanError::RootNotFolder);
    }
    fs::read_dir(root).map_err(|_| ScanError::RootDenied)?;
    let threads = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(MAX_THREADS);
    let walk = Walk {
        queue: Mutex::new(Queue {
            jobs: vec![Job {
                path: root.to_path_buf(),
                folder: Ref {
                    part: ROOT_PART,
                    index: 0,
                },
            }],
            busy: 0,
            stopped: false,
        }),
        ready: Condvar::new(),
        progress,
        lister: Lister::new(root),
        counted: Mutex::new(Vec::new()),
    };
    let parts: Vec<Part> = std::thread::scope(|scope| {
        let walk = &walk;
        let handles: Vec<_> = (0..threads)
            .map(|id| scope.spawn(move || walk.work(id as u16)))
            .collect();
        handles
            .into_iter()
            .map(|h| {
                h.join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    });
    let stopped = walk
        .queue
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner)
        .stopped;
    Ok(assemble(root, &meta, parts, stopped))
}

/// A folder entry: index `index` in worker `part`'s entries, or the root.
#[derive(Clone, Copy)]
struct Ref {
    part: u16,
    index: u32,
}

/// A folder waiting to be listed. The path is kept per folder, never per entry.
struct Job {
    path: PathBuf,
    folder: Ref,
}

/// What one worker read: its entries with local name offsets and local parent indices.
#[derive(Default)]
struct Part {
    names: Vec<u8>,
    entries: Vec<Entry>,
    /// The worker that holds each entry's parent (`Entry::parent` is an index in that worker's part).
    parent_part: Vec<u16>,
    /// The folders this worker could not list, marked [`flag::UNREADABLE`] once the tree is joined.
    unreadable: Vec<Ref>,
}

struct Queue {
    jobs: Vec<Job>,
    /// Workers listing a folder right now: the walk is over when none is and no job is left.
    busy: usize,
    stopped: bool,
}

struct Walk<'a> {
    queue: Mutex<Queue>,
    ready: Condvar,
    progress: &'a ScanProgress,
    /// Cloned by each worker.
    lister: Lister,
    /// One bit per NTFS record number: set once a name of that file took its clusters. The listing gives
    /// every file's record number but not its number of names, so every file is checked; the record
    /// number is a dense index (at most the `$MFT`'s records, an eighth of a byte each), which no hash
    /// set would beat.
    counted: Mutex<Vec<u64>>,
}

impl Walk<'_> {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Lists folders until the walk is over, into a part of its own.
    fn work(&self, id: u16) -> Part {
        let mut part = Part::default();
        let mut lister = self.lister.clone();
        let mut named = Vec::new();
        while let Some(job) = self.next() {
            let mut found = Vec::new();
            self.list(&job, id, &mut part, &mut lister, &mut named, &mut found);
            self.count_once(&mut part, &mut named);
            self.done(found);
        }
        part
    }

    /// Leaves a file's clusters on the first of its names the walk met: the others, `(entry, record)` in
    /// `named` (emptied), get [`flag::EXTRA_LINK`] and no clusters. Locked once per folder.
    fn count_once(&self, part: &mut Part, named: &mut Vec<(u32, u32)>) {
        if named.is_empty() {
            return;
        }
        let bits = u64::BITS as usize;
        let mut counted = self.counted.lock().unwrap_or_else(PoisonError::into_inner);
        for (index, record) in named.drain(..) {
            let (word, bit) = (record as usize / bits, 1u64 << (record as usize % bits));
            if word >= counted.len() {
                counted.resize(word + 1, 0);
            }
            if counted[word] & bit != 0 {
                let e = &mut part.entries[index as usize];
                e.alloc = 0;
                e.flags |= flag::EXTRA_LINK | flag::HARD_LINKS;
            } else {
                counted[word] |= bit;
            }
        }
    }

    /// The next folder to list, or `None` when everything is listed or a stop was requested.
    fn next(&self) -> Option<Job> {
        let mut q = self.lock();
        loop {
            if self.progress.stop_requested() {
                if !q.jobs.is_empty() {
                    q.stopped = true;
                    q.jobs.clear();
                }
                self.ready.notify_all();
                return None;
            }
            if let Some(job) = q.jobs.pop() {
                q.busy += 1;
                return Some(job);
            }
            if q.busy == 0 {
                self.ready.notify_all();
                return None;
            }
            q = self.ready.wait(q).unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Hands over the sub-folders a listing found.
    fn done(&self, mut found: Vec<Job>) {
        let mut q = self.lock();
        q.busy -= 1;
        q.jobs.append(&mut found);
        drop(q);
        self.ready.notify_all();
    }

    /// Lists one folder into `part` (worker `id`); its sub-folders go to `found`, its files with a record
    /// number to `named`, `(entry, record)`.
    fn list(
        &self,
        job: &Job,
        id: u16,
        part: &mut Part,
        lister: &mut Lister,
        named: &mut Vec<(u32, u32)>,
        found: &mut Vec<Job>,
    ) {
        let (mut files, mut folders, mut bytes) = (0, 0, 0);
        let listed = lister.list(&job.path, |item| {
            let (is_dir, link) = match item.kind {
                ItemKind::File => (false, false),
                ItemKind::Dir => (true, false),
                ItemKind::Link => (false, true),
            };
            let size = if is_dir || link { 0 } else { item.size };
            let index = part.entries.len() as u32;
            let name_off = part.names.len() as u32;
            part.names.extend_from_slice(item.name.as_bytes());
            part.entries.push(Entry {
                name_off,
                name_len: u16::try_from(item.name.len()).unwrap_or(u16::MAX),
                parent: job.folder.index,
                size,
                alloc: if attr::online_only(item.attributes) {
                    0
                } else {
                    clusters(size)
                },
                mtime: unix_seconds(item.modified),
                ctime: unix_seconds(item.created),
                flags: flag::PRESENT | if is_dir { flag::DIR } else { 0 },
                attrs: attr::from_windows(item.attributes)
                    | if link { attr::REPARSE_POINT } else { 0 },
                security: 0,
            });
            part.parent_part.push(job.folder.part);
            if is_dir {
                folders += 1;
                found.push(Job {
                    path: job.path.join(item.name),
                    folder: Ref { part: id, index },
                });
            } else {
                files += 1;
                bytes += size;
                if !link && let Some(record) = item.record {
                    named.push((index, record));
                }
            }
        });
        if listed.is_err() {
            part.unreadable.push(job.folder);
        }
        self.progress.add(files, folders, bytes);
    }
}

/// Joins the workers' parts behind the root into one tree and finishes it.
fn assemble(root: &Path, meta: &fs::Metadata, parts: Vec<Part>, stopped: bool) -> FolderScan {
    let entries: usize = parts.iter().map(|p| p.entries.len()).sum();
    let mut tree = Tree {
        cluster_size: ESTIMATED_CLUSTER,
        ..Tree::default()
    };
    tree.reserve_exact(entries + 1);
    let name = root.to_string_lossy();
    let name_off = tree.names.push(name.as_bytes());
    tree.push(Entry {
        name_off,
        name_len: u16::try_from(name.len()).unwrap_or(u16::MAX),
        parent: 0,
        mtime: unix_seconds(meta.modified().ok()),
        ctime: unix_seconds(meta.created().ok()),
        flags: flag::PRESENT | flag::DIR,
        ..Entry::default()
    });
    // Each part's entries follow the previous part's: its first tree index is its base.
    let mut bases = Vec::with_capacity(parts.len());
    let mut next = 1u32;
    for part in &parts {
        bases.push(next);
        next += part.entries.len() as u32;
    }
    let mut unreadable = Vec::new();
    for part in parts {
        unreadable.extend(part.unreadable);
        // The worker's buffer becomes a page of the tree's names: nothing is copied.
        let names = tree.names.push_page(part.names);
        for (e, owner) in part.entries.into_iter().zip(part.parent_part) {
            // `ROOT_PART` has no base: those entries hang from the root, index 0.
            let parent = bases
                .get(usize::from(owner))
                .map_or(0, |base| base + e.parent);
            tree.push(Entry {
                name_off: names + e.name_off,
                parent,
                ..e
            });
        }
    }
    for folder in &unreadable {
        // `ROOT_PART` has no base: its folder is the root, index 0.
        let at = bases
            .get(usize::from(folder.part))
            .map_or(0, |base| base + folder.index);
        tree.flags[at as usize] |= flag::UNREADABLE;
    }
    tree.finish(0);
    FolderScan {
        tree,
        stopped,
        unreadable: unreadable.len() as u64,
    }
}

fn clusters(bytes: u64) -> u32 {
    u32::try_from(bytes.div_ceil(u64::from(ESTIMATED_CLUSTER))).unwrap_or(u32::MAX)
}

/// A time in Unix seconds, the model's encoding; 0 when unknown (`created` on some Unix file systems).
fn unix_seconds(time: Option<SystemTime>) -> u32 {
    time.and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .and_then(|d| u32::try_from(d.as_secs()).ok())
        .unwrap_or(0)
}
