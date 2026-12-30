# Architecture

The parts that decide performance are DiskDome's own and independent of the UI toolkit: the scanners, the
data model, the treemap and the virtual tree table. Slint only draws the frame around them (panels, menus,
fields, text).

## Crates

| Folder | Package | Role |
| --- | --- | --- |
| `crates/core` | `diskdome-core` | data model, folder totals, sorting, per-extension statistics, the scan summaries (§ Saved scan summaries); no OS or UI dependency |
| `crates/scan-ntfs` | `diskdome-scan-ntfs` | Windows: reads the `$MFT` directly with `windows-rs`, parses it in parallel on its own pool of threads; empty on other platforms |
| `crates/scan-fs` | `diskdome-scan-fs` | other drives, single folders, network paths, the no-admin mode and macOS: parallel directory walk on up to 8 threads, listing each folder without opening its files (`diskdome-platform`'s `listing`: on NTFS Windows' own listing with each file's record number, elsewhere `std::fs`); symlinks and junctions listed, never followed; a file with several names (hard links) takes its clusters once on NTFS; an online-only file (offline, recalled from the cloud) takes none; size on disk estimated in 4 KiB clusters (`diskdome-cli walk FOLDER` measures it) |
| `crates/treemap` | `diskdome-treemap` | squarified layout and its rendering into a pixel buffer |
| `crates/ui` | `diskdome-ui` (binary `diskdome`) | the Slint app: screens, the Kit, a lazy `Model` that serves only the visible rows |
| `crates/dome-ui` | `dome-ui` | the design system, Dome UI: tokens, primitives and components as a Slint library (`ui/`, imported as `@dome-ui`) and their Rust half; no DiskDome screen, drive or scan, for every Dome app (its file family, data colours, Treemap, the Table's entry kinds, is about files on purpose: `crates/dome-ui/README.md`) |
| `crates/dome-ui-harness` | `dome-ui-harness` | the components' test windows and their off-screen tests, compiled without the app or the Kit so a component's test builds fast |
| `crates/dome-ui-headless` | `dome-ui-headless` | the off-screen Slint platform (software renderer into a buffer) of the UI tests and measurements, and the tests' shared helpers: gestures, pixels, waits named after the Motion tokens, accessibility queries |
| `crates/cli` | `diskdome-cli` | scan benchmarks and exports; every engine change is measured here |
| `crates/scanner` | `diskdome-scanner` | the small elevated component of scan mode 1: reads one volume's `$MFT` and hands the tree to the interface (§ Administrator rights); no cfg of its own |
| `crates/platform` | `diskdome-platform` | OS services outside the scanners: process memory, this PC's volumes as This PC names them (`volumes`) and a volume's free space (`GetDiskFreeSpaceExW`), Windows' own tools for «Windows' space» (opened never elevated), the window's own title bar, the directory walk's folder listing (`listing`, with NTFS record numbers), the elevated scan's launch and hand-over (`elevated`), the scan summaries' folder by volume serial, their list and the deletion of one or of the old ones (`summaries`), Windows' app theme, «Animation effects» and list separator (`appearance`), the file actions (`file_ops`: Recycle Bin and its restore, permanent delete that never goes through a link, rename, move and copy, one item per call, through long paths, never elevated), the shell commands (`shell`: open with the item's program, Show in File Explorer with one window per folder, Windows' Properties, a terminal — Windows Terminal, else PowerShell —, a web page, Windows' version; the `open` verb only, never elevated), the clipboard (`clipboard`: text, files as File Explorer puts them with copy or cut, an image), Windows' folder picker and Save As (`pickers`) and the owners' account names (`accounts`) |

Packages are prefixed `diskdome-` because `core` is the name of Rust's own core library.

Data flows one way: the scanners write into `core`; `ui`, `treemap` and `cli` read from `core` without
copying; the treemap hands `ui` nothing but a pixel buffer.

## Data model

One array per field (struct of arrays), `u32` indices, no full path stored (a path is rebuilt by walking up
the parents when needed). `diskdome_core::Tree`.

```
names:       Names     every name, UTF-8, in pages (one per scanned chunk, never copied; renames in a page of their own),
                       one global offset
name_off:    Vec<u32>  + name_len: Vec<u16>
parent:      Vec<u32>
size:        Vec<u64>  bytes; folders: the totals of their subtree
alloc:       Vec<u32>  size on disk in clusters (an NTFS volume has at most 2^32); folders: totals
mtime:       Vec<u32>  Unix seconds, enough until 2106 (seconds, to equal what Explorer shows)
ctime:       Vec<u32>  creation, encoded as mtime (NTFS: `$STANDARD_INFORMATION`'s, the one Explorer shows)
flags:       Vec<u8>   present, folder, extra hard link, linked to the root, has hard links, fragmented, not listed
attrs:       Vec<u16>  file attributes, our own 16 bits (`diskdome_core::attr`)
security:    Vec<u16>  number of the security descriptor; the owner is resolved from it later
child_start: Vec<u32>  + children: Vec<u32>  (CSR: the children of i are children[child_start[i]..child_end[i]])
child_end:   Vec<u32>  empty until the first edit, when every list ends at the next one's start (child_start[i+1])
files:       Vec<u32>  the files inside each folder, at every level (a file: 0); counted by `finish`
derived:     built on first use, dropped by `finish`, kept right by the edits: the folders in breadth-first order
             (Vec<u32>), every file's extension number (Vec<u16>, its row in the table of the distinct extensions with
             their category) and the extra hard links sorted by what a file's names share (Vec<u32>)
generation:  u64       bumped by every edit and every `finish`
side:        Side      rare data from the MFT, in side tables (below); empty for a walk
volume:      Option<VolumeFacts>  the volume's numbers from the elevated scanner; None for a walk
```

An entry's index is the scanner's own dense number: for NTFS, the MFT record number. The scanner writes each
record straight into its slot and nothing is copied or renumbered afterwards; free records stay as empty slots
(a few percent). Extra hard links are appended after the last record. `Tree::finish` builds the CSR arrays, then
sums the totals and counts each folder's files in one pass in reverse breadth-first order.

Filters (`docs/screens.md` § 6.6) never touch the tree. `diskdome_core::FilteredTotals` holds one array parallel to
it, a 16-byte record per entry (`Passed`), owned by the caller and reused on every filter change (no allocation once
it has the tree's length):

```
size:   u64  bytes that pass: a file its own size, a folder the sum of what passes below it
alloc:  u32  the same, size on disk in clusters
files:  u32  files that pass (a file: 1 or 0); a folder with 0 is hidden by the filter
```

A recompute reads the tree in index order wherever it can, and splits those passes between the cores (one chunk per
core, `std::thread::scope`): each folder's own byte (hidden, system, compressed, inside an included or an excluded
folder, named by the search), then down the folders' breadth-first order what the folders pass down (the drive's root
passes nothing); every file decided by `Filter::passes` without allocating, its own fields first, its folder's byte
next and its name last, read only when no folder above it matches (`NameQuery`, the `regex` crate on the stored
bytes); each
folder's files summed from its children; last the folders added to their parents in reverse breadth-first order. The
type is read from the file's extension number, so no name is parsed again, and the statistics per extension and per
category of what passes (`FilteredTotals::stats`) add each file to its extension's row by that number. Together about
21.5 bytes per entry: the record 16, the folders' bytes 1, the folders' own sums 2 (16 per folder), and on the tree the
extension numbers 2 and the folder order 0.5 (~300 MB on 13.9 million entries). On the generated drive below a filter
change takes 110 to 135 ms on 8 cores (`diskdome-cli filter`); the first one also builds the tree's derived data, about
0.75 s, most of it the extension numbers, which the first statistics of a scan paid before as well. The
search field's written filters (`ext:mp4 size:>1GB`) are read by `diskdome_core::parse_search`, which returns the
`Filter`, the name to search and the errors as codes with byte spans; `Filter::written` writes a filter back as that
text, and `diskdome_core::suggest` lists the keys and the drive's values for the word being typed. Both read and write
a date (`modified:2026-11-24`) as a local day, from its local midnight to the next, with the rule the Timeline counts
its days with (`diskdome_core::{local_day, day_start, LocalDays}`): the zone is a function the caller gives,
`diskdome_platform::clock::offset_at` (Windows' offset at each moment, daylight saving of that moment included), so
`diskdome-core` stays without an OS dependency and a file is in the bar of the day whose filter it passes.
`FilteredTotals::matched` tells a match from a folder kept only on the way to one. `diskdome-cli filter` times a
recompute, its words that are no filter as the name search.
The interface (`crates/ui/src/filters.rs`) keeps one search per tab, recounts it on a worker after every change, one count per
drive at a time (the latest change waits for the running one, replacing any that waited), each with a ticket so a
count overtaken by the next is dropped, and hands Explore the `FilteredTotals` with the folders that stay
(`explore_tree::RowFilter`): the tree's rows, the File list, the map's dim and the side panel's statistics all read
that one count. The tab's chips are the one source: the Filters panel (`crates/ui/src/filter_panel.rs`) reads its
groups from them through `parse_search` and writes a changed group back through `Filter::written`, in place of that
group's chips. `owner:` names become the drive's owner numbers (`Filter::owners`, matched through `Tree::owner`, a
binary search per file only while an owner is chosen) by `crates/ui/src/owners.rs`, which names the drive's SIDs
(`diskdome_platform::accounts::name_of`, which can wait on a domain controller) on a worker, once per scan, and keeps
them per owner; until then an owner is its SID's text, which `owner:` also takes.

### Side tables

Rare data (`docs/screens.md` § 4.8 › Memory) lives beside the arrays in `diskdome_core::Side` (`crates/core/src/side.rs`):
tables sorted by entry and found by binary search (`Keyed<T>`: the keys, then the values), texts and SIDs laid end to
end with the end of each (`Packed`), never one field per entry and never a hash map. An NTFS scan fills them; a walk
leaves them empty, so every accessor answers `None` or 0 there (Statistics says «Not available folder by folder»).

| Table | Key | Value | Read through |
| --- | --- | --- | --- |
| `owner_sids` | owner number (`OwnerId`, `u16`) | the owner's SID, as Windows stores it | `Tree::owner_sid` |
| `owners` | security descriptor number (`Tree::security`) | owner number | `Tree::owner(i) -> Option<OwnerId>` |
| `links`, `link_targets` | entry | junction, symbolic link or app alias, and the target («C:\Users») | `Tree::link_target(i) -> Option<LinkTarget>` |
| `downloads`, `download_sources` | entry | where it came from: the download's address, else the page's, else empty | `Tree::download_source(i) -> Option<&str>` |
| `streams` | entry | its alternate data streams | `Tree::streams(i) -> u16` |
| `folder_sequences` | folder | its MFT sequence number | `Tree::folder_reference(i) -> Option<u64>` (record and sequence) |

`Tree::volume` holds `VolumeFacts { cluster, mft_bytes, mft_records_in_use, usn_bytes, usn_first_time }` (§ 4.6 NTFS):
the journal's bytes are `NextUsn − FirstUsn`, its first time the time stamp of its oldest record. A download's address
is shown on screen only and never written to the log. The owner's name comes from
`diskdome_platform::accounts::name_of(sid) -> Option<AccountName { short, full }>` (`LookupAccountSidW`, the user's own
rights; it may block on the network for a domain account, so it is asked on a worker and kept per owner). The
model's edits never touch the tables: an index keeps its data, a new entry (an insert, a folder scanned again) has
none.

Cost: a folder's sequence number takes 6 bytes per folder (about 0.75 byte per entry with a folder every 8 entries);
the rest scales with the rare entries only (a link or a download: 4 bytes of key, 4 of end and its text; a stream
count: 6 bytes; the owners: a few hundred bytes). `diskdome-cli scan` prints the tables' size.

### The views' numbers

`diskdome_core::views` computes what the Overview, the Timeline, Statistics and Clean-up's Big and old draw
(`docs/screens.md` § 4.5–4.7), on a worker, below a zoom root and under the filter in force (`FilteredTotals`), from
the tree's own arrays: over the whole drive in index order, below a zoom root down its folders. Nothing is allocated
per entry and the sizes are never copied.

- `places`: the five largest files (an extra hard link or an online-only file left out) and where the space goes: from
  the root's folders, the largest folder still open is taken when none of its folders holds more than 35 % of it, else
  opened, so no place is inside another.
- `dates`: bytes by local day (the last 7, the 371 of the calendar) and month (24 plus «earlier»), the local day given
  by the caller for each moment with its own daylight saving (the app and `diskdome-cli views` give
  `diskdome_core::LocalDays`, the written filters' rule); and the six age buckets of `diskdome_core::age_bucket`
  (7 days, 30, 180, 365, 1095, older; a date on an edge in the newer bucket), the same function the map's Age colours
  use.
- `statistics`: the counts, the size bands, the space on disk and the attributes (hidden, system and compressed also
  from a folder, as the `attr:` filter reads them) in one pass; the sizes counted in a histogram of 56 320 buckets
  (exact below 1 KiB, then 1 024 per doubling) with the key point (the files at least as large as the mean) in a
  second; the median exact from it with one more pass over the files of its bucket (four at most), the Concentration
  curve read from it; the path lengths from the folders' lengths, 2 bytes per folder found through a bitmap of the
  folders; the most common name from 2^20 hash buckets, then the names of the 64 fullest counted exactly. Over the whole
  drive every pass but the median's is split between the cores by index range, the parts merged in index order so the
  first entry found on a tie stays the one kept.
- `big_and_old`: up to 200 places with the days since their newest file, from a 2-byte array of each folder's newest
  day.

The largest extra memory is the statistics' first run, which builds the tree's extension numbers (2 bytes per entry,
kept for the filters) next to the folders' inherited attributes (1 byte per entry), and Big and old's (2 bytes per
entry): under 50 MB on 14.3 million entries. `diskdome-cli views` times the four and counts what each allocates.

### Clean-up's groups and system items

What DiskDome offers to delete, and what it asks twice about (rule 3; `docs/screens.md` § 6.4 point 3, § 6.8). Both
are found from the tree's names, compared as Windows compares them (case ignored); a doubt leaves an item out of a
group, never in.

- `diskdome_core::protected::is_protected`: Windows' folders (`Windows`, `Program Files`, `Program Files (x86)`, from
  `SHGetKnownFolderPath`) and everything inside them; at a drive's root also the `$` names (the NTFS metafiles,
  `$Recycle.Bin`), `pagefile.sys`, `hiberfil.sys`, `swapfile.sys`, `System Volume Information`, `Recovery`, `Boot`,
  `bootmgr`, `BOOTNXT`, and what they hold.
- `diskdome_core::cleanup::is_rebuildable`: `node_modules` with `package.json` and a lockfile beside it; `target` with
  `Cargo.toml` beside it and Cargo's `CACHEDIR.TAG` inside; npm's, pnpm's, Cargo's and Gradle's download caches at
  their usual places. Never a link, nor anything inside `Windows`, `Program Files`, `Program Files (x86)` or
  `ProgramData`; the project kinds never inside `AppData`, where programs keep their own, nor inside a folder whose
  name begins with a dot (`.vscode`, `.cursor`: editors' extensions). A folder scan's root names its whole path, so
  these guards see the folders above it.
- `diskdome_core::cleanup::groups`: the topmost rebuildable folders; the items in `%TEMP%` with nothing modified or
  created in the last 24 hours; the items in Downloads with nothing modified or created for over a year (a file copied
  in keeps its old modification date, its creation is the copy's). An empty item, an item with an entry inside missing
  either date, a link or an online-only file is left out. Temp and Downloads come from
  `diskdome_platform::places::user_places`, which refuses a place at a drive's or share's root (a verbatim
  `\\?\UNC\server\share` path is the share's), in a system folder, holding one of the user's own folders (the profile,
  Desktop, Documents…), a Temp not named `Temp` or `Tmp`, or a place above the scanned folder (a scan inside Temp is
  not Temp). No item is in two groups, nor inside another group's item: a Temp or Downloads item inside a rebuildable
  folder goes with the folder, a rebuildable folder inside such an item with the item, so each byte counts once.
  `can_free_total` adds the groups' bytes on disk and the verified identical copies: the one number of Clean-up's
  header and Overview's «You can free». `diskdome-cli views` times the groups too.

Measured on a generated drive of 14.3 million records (13.9 million entries, `scan --synthetic`): 926 MB,
69.7 bytes per entry (names 286 MB) with every field above; peak private memory of the whole scan 1.00 GB.
On the owner's C: (3.4 million entries, card 4.T13): 266 MB, 82 bytes per entry (a quarter of the MFT's
records are free or extension records, whose slots stay empty), peak 0.39 GB. WizTree: 6.2 GB on the
reference drive.

Checked against Windows (card 4.T12, `diskdome-cli verify` on 3 000 files): last-modified date, size and size
on disk equal for all (files resident in the MFT take 0 bytes, as Explorer shows), attributes for 99.9% (the
API hides the inner flags of cloud placeholders), hard links for 99.97%. `verify` compares the created date too.

## NTFS scan pipeline

1. Get the `$MFT`'s extents with `FSCTL_GET_RETRIEVAL_POINTERS` on `X:\$MFT` (a 13.7 GB MFT is
   fragmented); if that is refused, decode the data runs of record 0.
2. Cut the `$MFT` into 4 MB chunks. A pool of eight threads, whatever the cores (`DEFAULT_THREADS`: more concurrent reads slow an NVMe drive down), takes chunks in turn: each
   reads its chunk with an unbuffered read on its own volume handle (Windows serialises synchronous reads on a
   shared handle), then parses it. With more threads than cores, some always wait on the drive while others
   parse: reading and parsing overlap with no queue.
3. Each record is parsed in place (fixup, `$STANDARD_INFORMATION`, `$FILE_NAME`, unnamed `$DATA`) into its
   own slot: the record number is the index, so no hash map and no lock (`ntfs-reader`'s benchmark: 3.8 s with
   a `Vec`, 5.3 s with a `HashMap`). Names go to a per-chunk buffer, which becomes a page of the tree's names at the
   end: nothing is copied.
4. Extension records (attribute lists) and second hard links are collected per chunk and merged after. So is each
   record's side data (`crates/scan-ntfs/src/side.rs`), keyed by its base record: a folder's sequence number, the
   named `$DATA` streams (Windows' `WofCompressedData` is storage, not an alternate stream), the resident reparse
   point (junction or mount point, symbolic link: the print name, else the substitute name without `\??\`; app
   alias: its program) and the resident `Zone.Identifier` (zone 3 or 4: `HostUrl`, else `ReferrerUrl`). The merge
   sorts them by entry into `Tree::side` and keeps only what the tree holds, as the hand-over refuses the rest: no key
   past the entries (a stale extension record naming a base record the `$MFT` does not have), no sequence number on a
   folder record left out for having no name.
5. On a volume (`Source::security_descriptors`, `Source::journal`): `$Secure:$SDS` is read from the runs of record 9
   (at most 64 MB, parsed in the buffer it was read into; runs continued in an attribute list are left out) and each
   descriptor's owner SID kept once, found again through a `BTreeMap` for that pass only (`$SDS` is written in
   256 KiB blocks each followed by its mirror, skipped; descriptor numbers past 16 bits, which `Tree::security` never
   holds, are skipped too). When `$SDS` cannot be read (a read fails, larger than 64 MB, its runs do not hold
   together) the scan goes on without owners and `ScanReport::owners_unread` says why (`diskdome-cli scan` prints
   it); the USN journal is queried
   (`FSCTL_QUERY_USN_JOURNAL`) and read once from its first record (`FSCTL_READ_USN_JOURNAL`), read-only. Every
   length and offset read there, as in the records, is checked before use.
6. Sum sizes in one bottom-up pass (sequential: 0.55 s for 14 million entries; parallel only if it matters).

Measured (`scan --synthetic 14300000`, Ryzen 7 9700X, 8 cores): parsing and building 1.1 s in all
(read+parse 0.46 s on 16 threads, merge 0.06 s, totals 0.55 s). On a real drive the read is the bound: a
13.7 GB `$MFT` at 4–5 GB/s is 3–3.5 s, so ~4 s is expected; `scripts/proof.ps1` measures it.

What is counted, as WizTree does (checked folder by folder on a 3.4 million entry drive: 99.1% of folders
identical, the rest changed between the two scans or are hard links whose clusters WizTree places on another
link):

- size: the unnamed `$DATA` stream;
- size on disk: every `$DATA` stream, named ones included (files compressed by Windows keep their data in
  `WofCompressedData`, the USN journal in `$J`), using the compressed size for compressed and sparse streams;
  resident data takes no cluster; `$BadClus:$Bad` (a sparse map as large as the volume) is not counted;
- hard links: every link is listed with the file's size; the clusters are counted once, on the record's first
  name; DOS 8.3 aliases are not links.

NTFS cases to handle: attribute lists, non-resident attributes and data runs, hard links (counted once),
sparse and compressed files, alternate data streams, logical vs allocated size, reparse points. Check: folder
totals compared with WizTree's on the same drive.

Crates worth reading before writing our own parser: `ntfs-reader` (MFT in memory + USN journal), `ntfs`
(Colin Finck), `mft`.

## Saved scan summaries

What Compare, History and the next launch read of a past scan (`docs/screens.md` § 4.8, § 12 test 14). A drive read
to its end (by its index or its folders; not a stopped walk, a folder or a network path) leaves one summary,
`diskdome_core::Summary`: the folders at most 6 levels deep that hold at least 0.01 % of the root's size on disk,
each with its parent, its files, size and size on disk, and its MFT file reference (record and sequence,
`Tree::folder_reference`; none on a walk); the totals per extension and per category; the drive's
used and free space; the scan's time. Never a file's name or content. The scan's worker builds it from the tree and
the statistics it already computed for Explore, after the window has the tree, and writes it to
`%LOCALAPPDATA%\DiskDome\scans\<volume serial in 8 hex digits>\<Unix seconds>.ddsum` (`diskdome_platform::summaries`,
`crates/ui/src/scan.rs`), never over an existing file; a failure goes to the log only.

After each write the same worker prunes that volume's folder: the last 30 summaries stay and, of the older ones, the
newest of each calendar month, UTC (`diskdome_core::to_prune`). The others are deleted for good, not to the Recycle
Bin, being DiskDome's own cache; only files named `<10 digits>.ddsum` in that folder, never anything else
(`diskdome_platform::summaries::prune`).

`diskdome_platform::summaries::list` gives a volume's saved scans newest first (path, time, length, and whether it is
kept among the last 30 or as its month's), `list_all` every volume's by serial (Settings › Saved summaries), and
`delete` removes one for good: only after resolving its path, and only a file named as a summary in a volume's folder
of `%LOCALAPPDATA%\DiskDome\scans\`, never anything else. The deletion is final; an interface that offers Undo delays
the call until its notice closes.

The file is DiskDome's own little-endian binary (`crates/core/src/summary_file.rs`): the mark `DDSUMMRY`, a `u16`
version (2), the file's `u64` length; the time, used and free space; the folders, each its parent's index (every
parent before its children), its name, its totals and its `u64` MFT file reference (0 for none); the extension rows,
each its extension, its category and its totals; the twelve category totals; an FNV-1a check sum of everything before
it. A version 1 file, without the references, is still read. Reading gives `NotASummary`, `Version`, `Truncated` or
`Corrupt` instead of a summary (the interface's `SummaryCorrupt`, `docs/screens.md` § 6.14), never a panic; every
length is checked against the bytes left, and no count makes it allocate more than the file holds.

`diskdome_core::compare` matches two summaries' folders by MFT file reference when both hold one for every folder (a
drive read by its index), else by path (`MatchedBy`), and their extensions and categories by key; it lists what grew
and what shrank, the largest change on disk first. Matched by reference, a folder whose parent changed is one
`MovedFolder` (from, to, its totals), and the older summary is compared as if it had already moved: its older totals
are taken off the folders above its old place and given to those above its new place (where the newer summary has
them, so nested moves meet). The move itself makes no folder grow or shrink, what grew inside the moved folder shows on
it and on every folder above it now, and the rows add up to the drive's change; a renamed folder is listed under its
new name. `diskdome-cli summary` writes, times and reads one; `diskdome-cli summary-compare` compares two;
`diskdome-cli summary-list` times the list.

## Settings

Every choice of `docs/screens.md` § 6.10, the window's size, Explore's layout, the tables' columns and the Tree's sort,
the saved filters and the recent lists live in `%LOCALAPPDATA%\DiskDome\settings.txt` (`crates/ui/src/settings.rs`):
UTF-8 `key = value` lines, a list one line per item, `#` for comments. A key DiskDome does not know is skipped, a value
it cannot read keeps its default (the log says which), a file that is not text gives the defaults. Each change is saved
at once, written to `settings.txt.part` and renamed over the file. The app reads it before the window opens: the
language is selected (`slint::select_bundled_translation`, only when forced), the window takes its saved size and
maximised state, and the
theme, the density, the units and reduced motion are set on the window (`Theme.mode`, `Size.compact`,
`table_cells::set_units`, `Motion.reduced`). «Like Windows» and reduced motion follow Windows while the app runs:
`diskdome_platform::appearance` reads the apps' theme and «Animation effects» every 2 s. The window's size is kept as
it closes, and so are Explore's columns, sort and layout (`explore::remember`), put back by `explore::install`. The
Settings dialog (`crates/ui/src/settings_dialog.rs`) changes the settings through `settings::update`, which saves them
and sets the same switches as the launch. Nothing in the file leaves the PC.

## Keeping the model current

Every action of the app (delete, move, rename) updates the model and the totals of every parent folder at
once. Changes made outside the app arrive through the USN change journal, with no rescan.

A move runs item by item through the file queue (`crates/ui/src/file_queue.rs`, rule 3): on one volume it is a rename
that never writes over an item; to another volume the item is copied whole to a free place (`file_ops::copy_to`), the
copy's bytes compared with the original's (`file_ops::bytes_of`), and only then the original deleted; a copy that fails
or does not match is removed and the original stays. «Replace» sends the existing item to the Recycle Bin first and
puts it back when the move fails. A move into a folder of the scan is `move_to` (and `rename` for a «Keep both» name);
an item moved out of the scan is `remove`d.

The edits are methods of `Tree` (`crates/core/src/edit.rs`), each costing the depth of the entry plus its folder's
list, never a pass over the tree:

- `remove(i)` takes the entry and its subtree out of its folder's list, clears their present and linked flags and
  lowers every folder above by the subtree's size, clusters and files; it returns those, the size on disk being what
  was really freed. A removed file whose clusters were counted on this name hands them to another of its names still in
  the tree, which loses its extra-link flag, and that name's folders rise by them. The tree keeps no record number per
  name, so a file's other names are found by what the scanners copy to each of them: size, both dates, attributes and
  owner (a sorted list of the extra links, built on first need).
- `rename(i, name)` appends the name to the names' edit page (a scanner's page, hundreds of megabytes, is never grown)
  and gives a file its new extension's number.
- `move_to(i, parent)` lowers the old folders and raises the new ones; a move below itself is refused.
- `insert(parent, entry)` takes a new slot at the end and raises the folders above.
- `set_own(i, size, alloc, mtime, attrs)` changes what a file holds and its folders by the difference; a file with
  hard links gives its other names the same size, date and attributes.
- `replace_subtree(i, from, from_root)` takes a folder scanned again (F5): the old content leaves whole, the new one
  takes new slots, its clusters converted to this tree's, and the folders above change by the difference. The old
  entries stay in the arrays as dead slots until the next full scan builds a new tree: each F5 adds its folder's entry
  count again, about 70 bytes each (a folder of a million entries, about 70 MB more per F5). The swap runs on the
  interface's thread under the write lock, for a time that grows with the old and the new content (one pass over each,
  its names copied into one page): it is the one edit that holds the lock longer than microseconds, and the interface
  waits for it. Measured with `cargo test -p diskdome-core --release -- --ignored swap_time --nocapture` (a folder of
  a million entries in a tree of two million). The swap is taken only when no reader holds the lock (`try_write`), so
  a worker reading the tree is never waited for; the folder's tree waits for the next poll instead.
- The directory walk marks a folder it could not list (`flag::UNREADABLE`); `unreadable_below(i)` counts them, so a
  folder scanned again takes its old count out of the drive's «folders not read» and puts the new one in.
- The file actions' own edits (`crates/core/src/edit/actions.rs`) are built on these: `recycle(i)` is `remove` telling
  whether a file's clusters went to another of its names (`Clusters::Handed`); `restore(i, parent, clusters)` puts an
  entry taken out back with its content, as a copy in new slots (`replace_subtree` of the removed folder read as a tree
  of its own), a file whose clusters were handed coming back as an extra name without them; `move_in` edits the tree
  for an item moved into a folder (the item «Replace» recycled taken out first, a «Keep both» name, a merge handing the
  children over as the disk named them, an entry the tree still shows at such a name leaving it); `move_back` for an
  Undo of a move (the item «Replace» recycled back only when Undo restored it, `Replaced`); `child_named` and
  `folder_now` find the folder an item goes back into when its own was taken out and put back since.

A folder's list that grows moves to the end of `children` once, and the next additions to it only append; its old
place stays unused until the next `finish`. Every array grows by 1/64 of its length when full, not by doubling, so a
first insert on 14 million entries adds about 1.6 % to the model, and `child_end` its 4 bytes per entry, only once a
list has changed. Removed entries keep their slots and their own lists: a filter's pass over an older folder order adds
only zeros from them. A moved folder drops the folder order and a folder scanned again drops the extension numbers, to
be built again on next use; the other edits keep both right.

The interface shares the tree as `SharedTree`, an `Arc<RwLock<Tree>>`: workers read under the read lock, each edit takes
the write lock for its few microseconds (F5's swap for longer, above), and `generation()` tells a reader that kept numbers of the tree that they are
stale. On the interface's thread Explore takes the read lock once per call and never twice at once
(`crates/ui/src/explore_tree.rs`): a second read on the same thread can wait forever behind a writer queued between the
two.

Changes made outside the app come from the volume's USN change journal (`diskdome_platform::usn`), read with the
user's own rights: `Journal::open(letter)` opens the drive's root folder for attributes only (on the volume itself,
`\\.\C:`, Windows refuses a standard user's journal calls with `ERROR_INVALID_FUNCTION`) and starts at the journal's
end, and `Journal::read(stop)` (`FSCTL_READ_UNPRIVILEGED_USN_JOURNAL`) waits inside Windows until the journal grows
(`BytesToWaitFor`), so an idle drive costs no CPU; the stop flag is looked at every 250 ms and cancels the wait. The
errors are codes: `AccessDenied` (this user may not read it), `NotActive` (no journal), `Wrapped` (changes were lost:
«Scan again», § 6.17) and `VolumeGone`, each in a `UsnFailure` with the call that failed and Windows' code, for the
log. `Journal::changes` folds a batch into one `FileChange` per file, in the order each first appears and with its
last state: `Gone`, or `Now` with its folder, name, attributes and, after a change that can alter them, its sizes and
dates. The unprivileged read gives no names, so a file is opened by reference (`OpenFileById` with the user's rights)
for its name, the last component of its path (`FileNameInfo`), and its sizes; when the user may not open it, or it is
gone since, the tree keeps its own name and sizes. An open waits for whatever a filter driver does to a file just
written (an antivirus scanning a new `.exe`): up to 2 s each was measured during builds, so a batch's folding can take
seconds of waiting, not CPU. `diskdome_core::changes::apply` brings the tree to those states through the edits above: a
change carries a state, not a difference, so one the scan already saw changes nothing. A record of the scan is its
own slot; a record created since takes a new slot, remembered in `Records`; a change whose folder comes later in the
batch waits for it, and one whose folder is not in the tree is counted as missed. A name added to or taken from a
hard-linked file is not followed until the next scan. `diskdome-cli usn C:` reads the journal as the current user and
prints the changes; `cargo run -p diskdome-core --release --example changes_bench` times a 100,000-change burst
(§ 12 test 3).

## Administrator rights

- The interface always runs with the user's normal rights: deletions use the user's rights, and drag and drop
  with Explorer works (Windows blocks it between processes at different integrity levels).
- Only a small elevated component reads the `$MFT` and hands the data to the interface through shared memory
  (the array layout of the model suits it).
- Three scan modes; the recommended one is preselected and said in one line on the Start tab and under a drive's call
  to action, with «Change» (no first-launch dialog, `docs/decisions.md`); the settings change it too:
  1. fast, with a UAC prompt at each scan (recommended where it is offered, below);
  2. fast, without prompts: a service installed once (as Everything does); not built yet;
  3. without administrator rights: directory walk, slower.
- In the app (`crates/ui/src/scan.rs`) the mode is `ScanApi.mode` (`index` or `folders`): «Change» sets it for the
  session, Settings › Scan sets it and keeps it in the settings (`scan_mode`). It starts as the saved mode
  (`settings::mode_of`, set by `scan::install`), `index` only when `diskdome_platform::elevated::runs_from_protected_folder()` says the
  app runs from below Program Files (`SHGetKnownFolderPath`, both Program Files folders; mode 1's requirement below)
  and the settings keep the recommended mode or the index. Each «Scan» runs on
  a worker thread of its own, with the function the mode gives it (`scan::Engines`: the walk, the index read): the
  index read for a local NTFS drive in mode `index`, the walk otherwise. FAT, exFAT and network drives are always
  walked, and so is a drive the scanner finds not to be NTFS (`NotNtfs`), with no message. Tests hand in a fake index
  read, so no test ever shows a UAC prompt.

Mode 1 (`diskdome_platform::elevated`, the binary `diskdome-scanner` of `crates/scanner`):

- The interface calls `scan_volume(letter, owner, &ScanProgress)` on a worker thread. It creates a control block, a
  named mapping of a few atomics (magic, version, status, OS error, stop, taken, heartbeat, files, folders, bytes,
  records read, records total), under a random name `Local\DiskDome-<32 hex>` (128 bits from `BCryptGenRandom`), and
  starts `diskdome-scanner.exe` from its own folder with `ShellExecuteExW` and the `runas` verb: the UAC prompt. That folder
  is the one the protected-folder check approved: the executable's path is resolved once (`elevated::protected`'s
  `executable`, `canonicalize` kept in a `OnceLock`), and the check and every launch read that value, so a junction or
  `subst` drive retargeted after the check cannot change what is elevated. The `\\?\` prefix of a drive path is
  dropped before `ShellExecuteExW`; a `\\?\UNC\` path is kept as it is (never below Program Files). «No» is
  `ElevatedError::Declined`.
- The prompt is owned by the app's window: `owner` is the window's `HWND` (`elevated::Owner::of`, from the window's
  `raw-window-handle`), passed as `SHELLEXECUTEINFOW.hwnd`, so the prompt opens in front of DiskDome, not behind it,
  and its taskbar button is the app's. `ShellExecuteExW` runs inside `CoInitializeEx` (apartment-threaded, OLE1 DDE
  off), as Microsoft asks for shell verbs, released only if it succeeded.
- The records read and the `$MFT`'s record count (`ScanProgress::read_records`, `expect_records`, set by the NTFS
  pipeline) give the progress view its share of the index read and its time left: the pace since the first records
  read, rounded up to whole seconds.
- The scanner takes exactly an upper-case drive letter and that name (`control::parse_args`): no path is ever
  accepted. It opens the control block only if this user owns it, reads the volume as `scan` does (read-only, no
  file written, deleted or moved), publishes its counters every 50 ms and turns the block's stop flag into the scan's
  stop request (checked before each chunk). The interface bumps the heartbeat at each 50 ms poll; when it stands
  still for `HEARTBEAT_TIMEOUT` (5 s: the interface closed or crashed) the scanner stops and exits.
- A scanner that does not end within `STOP_GRACE` (5 s) of a stop request (a read stuck on a failing or sleeping
  drive) is ended by the interface with `TerminateProcess` on the process handle `ShellExecuteExW` returned.
- At the end it writes the tree into a second mapping, `<name>-tree`, of exactly the tree's size, in the flat format
  of `elevated::handover` (version 4: a header with the lengths and the volume's facts, then every array of the model
  and of its side tables 8-aligned, the name pages end to end), sets the status and waits until the interface has
  opened it (or its heartbeat stops), then exits. A scan that fails says why in codes (`control::ScanEnd`): its status
  (an OS call failed, a bad `$MFT`, no memory, not NTFS, no admin) and a failed OS call's error code, which the
  interface logs, since the windowless scanner has no log of its own.
- Both mappings carry the descriptor `O:<user>D:P(A;;GA;;;<user>)`: owned by this user and open to this user only;
  creating over an existing name fails. Each side checks the owner of the mapping it opens (`GetSecurityInfo`,
  `EqualSid`): a scanner elevated as another account refuses (`CallerRejected`). The tree's mapping also carries the
  mandatory label `S:(ML;;NW;;;HI)` (`mapping::Label::ReadOnlyBelowHigh`): a process below high integrity, the
  interface included, can read it but not write it. The interface opens the tree only if its mapping carries a label
  of high integrity or above (`GetSecurityInfo` with `LABEL_SECURITY_INFORMATION`, the RID of the label's SID), which
  a process below high cannot set: a mapping another process of the user created under that name first is refused
  (`BadHandOver`). So the tree read is the scanner's, and nothing at the user's level can change it between the
  scanner's write and the interface's checks. The control block stays unlabelled: the interface writes to it (stop,
  heartbeat), and so can any process of the user, so its status only says when to look, never that the tree is
  genuine.
- The interface's counters add with saturation (`ScanProgress::add`, the pipeline's byte sums): a corrupt record's
  size stops at `u64::MAX`, it never wraps to a small number or panics.
- The interface checks every length, offset and index of the tree, and that it is a tree (each child listed once, in
  its own parent's list, the root in none, every entry flagged linked either the root or in a list), before building
  it (`handover::read_tree`); a mapping whose pages are not committed is refused. The side tables are checked too
  (`BadSide`): keys strictly increasing and inside the tree, sequence numbers on folders only, owners that exist,
  every SID whole, every text UTF-8, every link of a known kind, the volume's facts within their fields.
- The scanner is linked with `/DEPENDENTLOADFLAG:0x800` (`crates/scanner/build.rs`): the DLLs it imports load from
  System32 only, never from its own folder.
- **Requirement for the installer:** mode 1 is offered only when DiskDome runs from a folder standard users cannot
  write to (Program Files). From a user-writable folder (a per-user install, a portable copy in Downloads), malware
  running as the same user could replace `diskdome-scanner.exe` and gain administrator rights the moment the user
  approves the UAC prompt; there the app offers the folder-by-folder mode only. The installer (below) puts it in
  Program Files.

The interface's side measured with `diskdome-cli elevated-scan C:` (`./scripts/proof.ps1 -ScannerPath`).

Peak memory of mode 1 on 14 million entries (the 1.5 GB target): not measured yet. While the interface builds its
tree from the hand-over mapping, both exist at once: the tree's arrays in the scanner's mapping, read by the interface,
and their copy in the interface's model, about twice the ~62 bytes per entry for that moment. The plan:

1. Measure first: `diskdome-cli elevated-scan` on a drive with 14 million entries, the peak working set and commit of
   both processes (`diskdome-cli scan --synthetic 14000000` gives the scan's own share without the hand-over).
2. Only if the peak goes over the target: copy the hand-over one array at a time and unmap each array's pages once
   copied, so the doubled moment covers one array, not all. That needs each array to start on a 64 KiB boundary
   (`handover::ALIGN`, now 8) and a view of a range of the mapping (`Mapping`, `mapping.rs`), about 40 lines in
   `handover.rs`, `mapping.rs` and `client.rs`. It changes the hand-over format, so it waits until the format's other
   change (the per-folder file list, card 251) has landed.

## Installer

An Inno Setup 7 script, `installer/diskdome.iss`, built by `./scripts/installer.ps1` (the workspace's binaries with
`cargo build --release --workspace --bins`, then Inno Setup's `ISCC.exe`, into `target\installer\`). Inno Setup's
licence and why it fits GPL-3.0-or-later: `THIRD_PARTY.md`.

- **Per machine, in Program Files** (`{autopf}\DiskDome`, no folder page): Setup asks for administrator rights with
  its own UAC prompt. That is the installer, not the interface: the app it starts at the end runs as the user who ran
  Setup (`runasoriginaluser`), never elevated (rule 4).
- **Files:** `diskdome.exe`, `diskdome-scanner.exe` beside it (the folder mode 1 launches it from), `diskdome-cli.exe`,
  the mark (`diskdome.ico`) and `LICENSE.txt`. A running DiskDome is closed before its files are replaced.
- **The user's parts**, written for the account that runs Setup, in HKCU only:
  - App Paths (`Software\Microsoft\Windows\CurrentVersion\App Paths\diskdome.exe`), so Win+R finds `diskdome`
    (`docs/screens.md` § 6.20);
  - the program's folder at the end of the user's `PATH` (`Environment\Path`), so a prompt finds `diskdome` and
    `diskdome-cli`; `Software\DiskDome\AddedToPath` records that Setup added it;
  - «Analyze with DiskDome» (§ 6.20), a static verb under the key `DiskDome` of `Software\Classes\Directory\shell`,
    `Drive\shell` (`"%1"`) and `Directory\Background\shell` (`"%V"`), with the mark, the text in Setup's language;
    Settings › File Explorer removes and restores that key (§ 6.10);
  - the Start menu shortcut (the user's Programs folder), with the AppUserModelID `DiskDome.DiskDome` that Windows'
    notifications name the app by; the app is to set the same one on its process when it shows its first
    notification (it sets none yet).
- **Uninstall** removes exactly what Setup added: the files, the shortcut, the App Paths and verb keys, and the
  program's folder from the user's `PATH` only when `AddedToPath` says Setup put it there (a folder the user had
  added stays). What the app wrote itself, the settings and the scan summaries in `%LOCALAPPDATA%\DiskDome`, stays.
- **Code signing** is the owner's: `Invoke-CodeSigning` in the script, called on the binaries before packaging and on
  the setup after, is empty until then.
- Nothing runs the installer in a test; `crates/scanner/tests/installer.rs` checks the script against the workspace:
  every binary shipped and listed for signing, the scanner beside the app, the registry in HKCU only, every key taken
  back by the uninstaller.

## Treemap

Redrawn only on resize, zoom or a change of style: the CPU draws into an RGBA buffer, handed to Slint as a
`SharedPixelBuffer` (stable API). Hover, selection and names are drawn by Slint on top. wgpu (Slint's
integration sits behind an `unstable-wgpu-*` feature) only where the profiler asks for it.

`diskdome-treemap`, reading any tree through `MapSource` (`CoreSource` reads `diskdome_core::Tree` in place; the
interface's `TreeDrive`, `crates/ui/src/map_view/drive.rs`, holds the scan's `SharedTree` and keeps a copy of the two colour
bytes per entry `CoreSource` computes, since a borrowing source cannot sit beside the `Arc`; it reads the tree as
`DriveRead`, under the read lock, and an entry added since takes its colour from its name):

- `layout`: squarified, files only, with an explicit stack; what is under 2 px becomes the folder's remainder,
  coloured with its largest category; the gaps, the «Folders» frames and the free-space block of
  `docs/screens.md` § 4.4.
- `render`: the eight styles of § 4.4, bands of 16 rows drawn in parallel, buffers reused between frames; every file
  painted as a `Fill` says: its category's shade from the `Palette`, or, for «Colours: Age» (§ 4.5), its age bucket's
  colour from the `AgeRamp` (`Data.age`), an entry with no date (`mtime` 0) its `undated` colour (`Data.colour(other,
  base)`). The buckets are `diskdome_core::age`'s; an entry's date is
  `MapSource::mtime`, a folder's piece or remainder takes the folder's own.
- `names`: greedy placement of the names, never overlapping, three tiers, caps 64 / 260 / 700; a name gets its
  rectangle's whole inner width and Slint measures and elides the text there, so the crate needs no font (only the
  room for four characters is estimated, from an average advance).
- `rings` and `layers`: the two other shapes of § 4.4's menu, each a layout of its own over the four folder levels
  under the zoom root, children largest first, each its share of its parent's span. `RingsLayout` is the sunburst of
  § 4.5: the centre disc and four rings share the map's smaller side; arcs under 0.35° are left out; each ring's arcs
  are sorted by angle, so a pixel finds its arc by its radius and a binary search; by category level 1 takes the
  darker shade, 2 the base, 3 the lighter, 4 the lighter 18 % toward white, by age the bucket's colour; 1 px `surface`
  lines; names on level-1 arcs from 16° and level-2 arcs from 14°; hover and selection are drawn into the buffer
  (Slint outlines only rectangles). `LayersLayout` is the icicle of § 4.7: the zoom root as a 22 px bar painted as a
  «Folders» header, four rows under it in the Rings' colours, items under 2 px left out; Slint outlines its hover and
  selection from `outline(entry)`.

Measured (cards 4.T4 and 4.T10, `cargo run -p diskdome-treemap --release --example map_bench`, 1920×1080,
~51 000 rectangles, 8 cores): layout 6.5 ms, redraw 0.4–1.6 ms median / ≤ 1.9 ms p95 depending on the style
(Cushion the slowest; 10.7 ms on one core), name placement ≤ 0.05 ms. Limits: 16 ms and 2 ms.

## Interface (Slint)

- `.slint` files are compiled into Rust at build time (`slint_build::compile` in `build.rs`,
  `slint::include_modules!()`).
- Lists and tables implement Slint's `Model` trait (row count + row N): Slint asks only for the visible rows.
- Live preview while developing: the VS Code extension, and inside the running app with
  `SLINT_LIVE_PREVIEW=1` and the `slint/live-preview` feature.
- Text through `@tr()`.
- The main window (`ui/app.slint`) composes the screens of `ui/screens/` (title bar, toolbar, section bar, Start,
  a drive's call to action, status bar), which talk to Rust through their globals (`DrivesApi`, `WindowApi`,
  `OperationsApi`), answered in `src/main_window.rs`; the status bar's operations have one owner, `src/operations.rs`
  (the scans' and the file actions' rows, one count of ids, each «Stop» sent by the row's kind). This PC's volumes
  are read on a worker thread and become the drive tabs (local drives) and the «+» menu (network drives), as the same
  `Drive` rows the Kit's fake PC uses (`src/drives.rs`). The own title bar is taken over once the native window
  exists (`src/title_bar.rs`). Alt+Space and a right click on its drag area open the app's own window menu
  (`ui/app.slint`), Windows' items with its names; Move and Size go back to Windows (`WM_SYSCOMMAND`), so moving and
  sizing with the arrows stay native. A window that loses the pointer in the middle of a drag (its mouse capture taken
  with a button held, another window activated) tells Slint the pointer left it, which ends the drag.
- A scan that gives a tree writes one line to stderr (`src/scan.rs`): the root, walk or index, done or stopped, the
  seconds from «Scan» (a UAC prompt included) to the tree in the window, the files and folders counted, and the app's
  peak committed memory since its launch (not the elevated scanner's).
- Renderer: Slint's software renderer, the only one compiled in (workspace `Cargo.toml`, decision 9):
  no GPU or driver involved, the lightest in memory. femtovg and Skia were compared in the Kit
  (`docs/screens.md` § 12 test 7).

## CI and releases

- GitHub Actions: `windows-latest` and `macos-latest` run format, clippy and tests; `cargo-deny` checks
  licences, advisories and sources.
- To add: a benchmark of `diskdome-cli` on an NTFS test image, so a time or memory regression shows at once.
- Releases from a tag. Code signing: decided before the first release.

## Technical proof (step 3): the go / no-go

Targets at the time: scan ≤ 8 s, memory ≤ 1.5 GB, folder totals equal to WizTree's (replaced on 2026-11-26 by
§ Performance targets below). Alongside: a Slint table with 14 million fake rows that scrolls smoothly. If the engine missed the target, the project would have stopped
before the design work was spent.

Result (2026-11-24, **go**), measured on the owner's desktop: Ryzen 7 9700X, C: on a Crucial P3 1 TB, 3.4
million entries, a 4.3 GB `$MFT`. Repeated on 2026-11-26 on the laptop with the KIOXIA drive (below).

| | DiskDome | WizTree 4.31, same PC |
| --- | --- | --- |
| scan | 7.0 s (the drive reads the `$MFT` at ~640 MB/s whatever the threads; computing takes 0.3 s) | 22–31 s |
| peak memory | 0.40 GB | 1.6 GB |
| folder totals | 99.1% of folders identical; size +0.04%, size on disk +0.015% on the whole drive | |

The Slint table (headless, software renderer): frames ≤ 2.6 ms at the 99th percentile on 14 million rows, sorts
0.15–1.5 s on a worker thread. Open: Slint's f32 positions lose small scroll steps near the end of such a
list, and the table widget is to be chosen; both go to the design sessions.

## Performance targets

Set on 2026-11-26, after the proof on the 14 million entry drive (`docs/decisions.md`). The `$MFT` is read at
the drive's pace, which depends on the drive, its fragmentation and the PC, never on our code: an absolute time
holds on one drive only. So the scan's target is what DiskDome adds to that read, plus the comparison with
WizTree on the same PC.

| Target | Desktop, 3.4 M entries (2026-11-24) | Laptop, 14.1 M entries (2026-11-26) |
| --- | --- | --- |
| scan ≤ `$MFT` read alone (`mft-read`) + 5 s, average of three runs | 7.0 s (read ~6.7 s; 32 threads) | 7.5 s (read 4.9 s, ~2.9 GB/s); 33.2 s with 32 threads (read 29.6 s) |
| scan ≥ 3× faster than WizTree on the same PC | 3.1–4.4× (22–31 s) | 24× (182 s) |
| peak memory ≤ 1.5 GB on 14 million entries | 0.40 GB | 0.90 GB (model 773 MB, 57.7 bytes per entry) |
| ≥ 99% of folder totals identical to WizTree's, whole drive within 0.1% | 99.1%, +0.04% | 99.8%, −0.03% |

The folders that differ are mostly files changed between the two scans (WizTree runs minutes after ours) and
size on disk of compressed or hard-linked files; the comparison lists them. The laptop's first numbers used
32 threads; a sweep (`./scripts/proof.ps1 -Sweep`) showed the KIOXIA reads the `$MFT` 3–6× faster with 4–10
threads, so the pool is fixed at eight. Open: the desktop with eight threads (it read at ~640 MB/s whatever the
count, so no change is expected); merge and totals, single-threaded, are now ~2.5 s of the laptop's 7.5 s.

`./scripts/proof.ps1` runs it on the PC it is launched on: it builds the CLI, asks for administrator rights
once, reads the `$MFT` alone three times (`mft-read`), scans three times (`scan`), exports the folder totals,
has WizTree export the same drive and compares the two (`compare`). Report in
`%TEMP%\diskdome-proof\<date-time>\report.txt`. With `-Dump` it also saves the `$MFT` to a file, so the
parser can be measured and debugged later without administrator rights (`scan --dump`). With `-ScannerPath` it
also scans through mode 1 as the app does (`elevated-scan`, a second UAC prompt): the CLI stays unelevated like the
interface, prints its own memory and compares the scanner's folder totals with WizTree's (`scanner-path.txt`).
