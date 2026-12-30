//! DiskDome command line: scan benchmarks and exports.
//!
//! Every engine change is measured here first (time and memory on a real volume).
//!
//! ```text
//! diskdome-cli mft-read C: [--threads N] [--chunk-mb M]      read the $MFT only (admin)
//! diskdome-cli scan C: [options] [--export FILE.csv]         read, parse, build, sum (admin)
//! diskdome-cli scan --dump FILE [options]                    the same from an $MFT dump
//! diskdome-cli scan --synthetic RECORDS [options]            the same on a generated drive
//! diskdome-cli elevated-scan C: [--export FILE.csv]          mode 1: the scanner behind a UAC prompt
//! diskdome-cli mft-dump C: FILE                              save the $MFT to a file (admin)
//! diskdome-cli walk FOLDER                                   walk a folder, no admin rights
//! diskdome-cli compare OURS.csv WIZTREE.csv [--top N]        compare folder totals
//! diskdome-cli verify --dump FILE [--top N] [--drive X]       MFT values vs Windows' for N files
//! diskdome-cli inspect --dump FILE --path "C:\dir" [--top N]  a folder's children and their records
//! diskdome-cli filter (C: | --dump FILE | --synthetic RECORDS) [TEXT]  time a filter recompute
//! diskdome-cli views (C: | --dump FILE | --synthetic RECORDS)   time the numbers of the views and Clean-up
//! diskdome-cli summary (C: | FOLDER | --synthetic RECORDS) --out FILE  write, time and read a scan summary
//! diskdome-cli summary-compare OLDER NEWER [--top N]         what changed between two summaries
//! diskdome-cli summary-list [--synthetic FILES]              time the list of the saved summaries
//! diskdome-cli usn C: [SECONDS]                              read the USN journal as this user, print the changes
//! ```

mod compare;
mod elevated;
mod export;
mod filter;
mod inspect;
mod space;
mod summary;
mod tools;
mod usn;
mod verify;
mod views;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use diskdome_core::Tree;
use diskdome_scan_ntfs::dump::{DumpSource, write_dump};
use diskdome_scan_ntfs::synthetic::SyntheticSource;
use diskdome_scan_ntfs::{Options, ScanError, ScanReport, Source, Volume, read_only, scan};

const USAGE: &str = "\
usage:
  diskdome-cli mft-read C: [--threads N] [--chunk-mb M]
  diskdome-cli scan (C: | --dump FILE | --synthetic RECORDS) [--threads N] [--chunk-mb M]
                    [--export FILE.csv] [--drive X]
  diskdome-cli elevated-scan C: [--export FILE.csv]
  diskdome-cli mft-dump C: FILE
  diskdome-cli walk FOLDER
  diskdome-cli compare OURS.csv WIZTREE.csv [--top N]
  diskdome-cli inspect --dump FILE --path FOLDER [--top N]
  diskdome-cli verify --dump FILE [--top N] [--drive X]
  diskdome-cli filter (C: | --dump FILE | --synthetic RECORDS) [TEXT]
  diskdome-cli views (C: | --dump FILE | --synthetic RECORDS) [--drive X]
  diskdome-cli summary (C: | FOLDER | --synthetic RECORDS) --out FILE
  diskdome-cli summary-compare OLDER NEWER [--top N]
  diskdome-cli summary-list [--synthetic FILES]
  diskdome-cli space PATH
  diskdome-cli windows-tool (performance | power | protection | cleanup | recycle-bin)
  diskdome-cli usn C: [SECONDS]

mft-read, scan C: and mft-dump read the volume directly: run them as administrator.
elevated-scan runs from a normal prompt: it asks for administrator rights (UAC) for the scanner only.
scan C: also checks the bytes it found plus Windows' free space against the capacity (within 1 %).
walk reads a folder and everything below it with the directory walker: no admin rights, size on disk estimated.
filter scans, then times a recompute of the written filter TEXT (the search field's syntax) over the tree.
views scans, then times the four computations of the views' numbers and Clean-up's groups (Temp and Downloads
  of this user, on the drive scanned or --drive X) and the extra memory each allocates.
summary walks a drive or folder (no admin rights) or generates a drive, writes its scan summary to FILE, prints
  its size and the write and read times; summary-compare prints the largest changes between two such files.
summary-list times the list of this PC's saved summaries (read only), or of FILES empty ones in a temporary folder.
space prints a volume's capacity and free space, for a drive, a folder or a network share.
windows-tool opens one of Windows' own tools, never elevated (a tool that needs it asks itself).
usn reads a drive's change journal with this user's rights (run it from a normal prompt) and prints the changes
  for SECONDS (30 by default).";

struct Args {
    positional: Vec<String>,
    threads: Option<usize>,
    chunk_mb: Option<usize>,
    export: Option<PathBuf>,
    out: Option<PathBuf>,
    dump: Option<PathBuf>,
    synthetic: Option<u64>,
    drive: Option<char>,
    path: Option<String>,
    top: usize,
}

fn parse_args(raw: &[String]) -> Result<Args, String> {
    let mut args = Args {
        positional: Vec::new(),
        threads: None,
        chunk_mb: None,
        export: None,
        out: None,
        dump: None,
        synthetic: None,
        drive: None,
        path: None,
        top: 20,
    };
    let mut it = raw.iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value"))
        };
        let number = |name: &str, v: String| {
            v.replace('_', "")
                .parse::<u64>()
                .map_err(|_| format!("{name}: not a number: {v}"))
        };
        match a.as_str() {
            "--threads" => args.threads = Some(number(a, value(a)?)? as usize),
            "--chunk-mb" => args.chunk_mb = Some(number(a, value(a)?)? as usize),
            "--export" => args.export = Some(PathBuf::from(value(a)?)),
            "--out" => args.out = Some(PathBuf::from(value(a)?)),
            "--dump" => args.dump = Some(PathBuf::from(value(a)?)),
            "--synthetic" => args.synthetic = Some(number(a, value(a)?)?),
            "--top" => args.top = number(a, value(a)?)? as usize,
            "--drive" => args.drive = drive_letter(&value(a)?),
            "--path" => args.path = Some(value(a)?),
            other if other.starts_with("--") => return Err(format!("unknown option {other}")),
            other => args.positional.push(other.to_string()),
        }
    }
    Ok(args)
}

fn drive_letter(s: &str) -> Option<char> {
    let c = s.chars().next()?.to_ascii_uppercase();
    c.is_ascii_alphabetic().then_some(c)
}

fn options(args: &Args) -> Options {
    let mut o = Options::default();
    if let Some(t) = args.threads {
        o.threads = t.max(1);
    }
    if let Some(mb) = args.chunk_mb {
        o.chunk_bytes = mb.max(1) << 20;
    }
    o
}

fn mb(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

fn secs(d: Duration) -> f64 {
    d.as_secs_f64()
}

fn print_memory(label: &str) {
    match diskdome_platform::memory() {
        Some(m) => println!(
            "{label}: working set {:.0} MB (peak {:.0} MB), private {:.0} MB (peak {:.0} MB)",
            mb(m.working_set),
            mb(m.peak_working_set),
            mb(m.private),
            mb(m.peak_private)
        ),
        None => println!("{label}: not measured on this platform"),
    }
}

fn open_volume(args: &Args) -> Result<(Volume, char), String> {
    let letter = args
        .positional
        .get(1)
        .and_then(|s| drive_letter(s))
        .ok_or("which drive? e.g. C:")?;
    let volume = Volume::open(letter).map_err(|e| e.to_string())?;
    let s = volume.summary();
    println!(
        "volume {letter}: cluster {} B, record {} B, $MFT {:.0} MB in {} extents (from {})",
        s.bytes_per_cluster,
        s.record_size,
        mb(s.mft_bytes),
        s.extents,
        if s.from_retrieval_pointers {
            "FSCTL_GET_RETRIEVAL_POINTERS"
        } else {
            "record 0"
        }
    );
    Ok((volume, letter))
}

fn cmd_mft_read(args: &Args) -> Result<(), String> {
    let (volume, _) = open_volume(args)?;
    let opts = options(args);
    let r = read_only(&volume, &opts).map_err(|e| e.to_string())?;
    println!(
        "read {:.0} MB in {:.2} s: {:.0} MB/s ({} threads, {} MB chunks)",
        mb(r.bytes),
        secs(r.wall),
        mb(r.bytes) / secs(r.wall).max(1e-9),
        r.threads,
        r.chunk_bytes >> 20
    );
    print_memory("memory");
    Ok(())
}

/// Scans `source` and prints the report; returns the bytes the scan found allocated under the root.
fn run_scan(source: &impl Source, args: &Args, drive: char) -> Result<u64, String> {
    let opts = options(args);
    let total = Instant::now();
    let (tree, r) = scan(source, &opts).map_err(|e: ScanError| e.to_string())?;
    let wall = total.elapsed();
    println!(
        "records {} ({:.0} MB of $MFT), {} threads, {} KB chunks",
        r.records,
        mb(r.mft_bytes),
        r.threads,
        r.chunk_bytes >> 10
    );
    println!(
        "entries {} = {} files + {} folders; {} extension records, {} extra hard links, {} unreachable",
        r.tree.linked,
        r.tree.files,
        r.tree.dirs,
        r.extension_records,
        r.extra_links,
        r.tree.unreachable
    );
    println!(
        "time {:.2} s = read+parse {:.2} s + merge {:.2} s + totals {:.2} s ({:.0} MB/s)",
        secs(wall),
        secs(r.read_parse),
        secs(r.merge),
        secs(r.finish),
        mb(r.mft_bytes) / secs(r.read_parse).max(1e-9)
    );
    println!(
        "model {:.0} MB = {:.1} bytes per entry (names {:.0} MB)",
        mb(tree.heap_bytes() as u64),
        tree.heap_bytes() as f64 / f64::from(r.tree.linked.max(1)),
        mb(tree.names.heap_bytes() as u64)
    );
    println!(
        "side tables {:.1} MB = {:.2} bytes per entry: {} links, {} downloads, {} with streams, {} folders, {} owners ({:.2} s of the merge)",
        mb(tree.side.heap_bytes() as u64),
        tree.side.heap_bytes() as f64 / f64::from(r.tree.linked.max(1)),
        tree.side.links.len(),
        tree.side.downloads.len(),
        tree.side.streams.len(),
        tree.side.folder_sequences.len(),
        tree.side.owner_sids.len(),
        secs(r.side)
    );
    if let Some(e) = r.owners_unread {
        println!("owners not read: {e}");
    }
    println!(
        "root: size {:.3} GB, allocated {:.3} GB",
        tree.size[tree.root as usize] as f64 / 1e9,
        tree.alloc_bytes(tree.root) as f64 / 1e9
    );
    let start = Instant::now();
    let totals = diskdome_core::stats(&tree);
    println!(
        "stats {} extensions, {} categories in {:.3} s",
        totals.extensions.len(),
        totals.categories.iter().filter(|c| c.files > 0).count(),
        secs(start.elapsed())
    );
    print_memory("memory after the scan");
    if let Some(path) = &args.export {
        let start = Instant::now();
        let folders = export::folders_csv(&tree, drive, path).map_err(|e| e.to_string())?;
        println!(
            "exported {folders} folders to {} in {:.2} s",
            path.display(),
            secs(start.elapsed())
        );
    }
    Ok(tree.alloc_bytes(tree.root))
}

fn cmd_scan(args: &Args) -> Result<(), String> {
    if let Some(path) = &args.dump {
        let source = DumpSource::open(path.clone()).map_err(|e| e.to_string())?;
        return run_scan(&source, args, args.drive.unwrap_or('C')).map(drop);
    }
    if let Some(records) = args.synthetic {
        let source = SyntheticSource {
            records,
            record_size: 1024,
        };
        if args.threads.is_some() || args.chunk_mb.is_some() {
            // Generation alone, to subtract from the scan time.
            let r = read_only(&source, &options(args)).map_err(|e| e.to_string())?;
            println!(
                "generating the records alone: {:.2} s (part of read+parse below)",
                secs(r.wall)
            );
        }
        return run_scan(&source, args, args.drive.unwrap_or('S')).map(drop);
    }
    let (volume, letter) = open_volume(args)?;
    let used = run_scan(&volume, args, letter)?;
    space::check_scan(letter, used);
    Ok(())
}

fn cmd_walk(args: &Args) -> Result<(), String> {
    let root = args
        .positional
        .get(1)
        .ok_or(r"which folder? e.g. E:\ or C:\Users")?;
    let progress = diskdome_core::ScanProgress::default();
    let start = Instant::now();
    let walk = diskdome_scan_fs::scan(Path::new(root), &progress).map_err(|e| format!("{e:?}"))?;
    let wall = start.elapsed();
    let tree = &walk.tree;
    println!(
        "entries {} = root + {} files + {} folders; {} folders unreadable",
        tree.len(),
        progress.files(),
        progress.folders(),
        walk.unreadable
    );
    println!("time {:.2} s", secs(wall));
    println!(
        "model {:.0} MB = {:.1} bytes per entry (names {:.0} MB)",
        mb(tree.heap_bytes() as u64),
        tree.heap_bytes() as f64 / tree.len().max(1) as f64,
        mb(tree.names.heap_bytes() as u64)
    );
    println!(
        "root: size {:.3} GB, allocated {:.3} GB (estimated in 4 KiB clusters)",
        tree.size[tree.root as usize] as f64 / 1e9,
        tree.alloc_bytes(tree.root) as f64 / 1e9
    );
    print_memory("memory after the walk");
    Ok(())
}

/// The position of the first positional argument after the scanned source: a dump or a generated drive comes as an
/// option, right after the command; a volume is named after the command.
const AFTER_COMMAND: usize = 1;
const AFTER_VOLUME: usize = 2;

/// Scans what the command names (an `$MFT` dump, a generated drive, or a volume as administrator), with the position of
/// the first positional argument after it.
fn scan_source(args: &Args) -> Result<(Tree, ScanReport, usize), String> {
    let opts = options(args);
    let (scanned, next) = if let Some(path) = &args.dump {
        let source = DumpSource::open(path.clone()).map_err(|e| e.to_string())?;
        (scan(&source, &opts), AFTER_COMMAND)
    } else if let Some(records) = args.synthetic {
        let source = SyntheticSource {
            records,
            record_size: 1024,
        };
        (scan(&source, &opts), AFTER_COMMAND)
    } else {
        let (volume, _) = open_volume(args)?;
        (scan(&volume, &opts), AFTER_VOLUME)
    };
    let (tree, report) = scanned.map_err(|e| e.to_string())?;
    Ok((tree, report, next))
}

fn cmd_filter(args: &Args) -> Result<(), String> {
    let (tree, report, next) = scan_source(args)?;
    let text = args
        .positional
        .get(next)
        .map_or(filter::DEFAULT, String::as_str);
    filter::run(&tree, report.tree.linked, text)
}

fn cmd_views(args: &Args) -> Result<(), String> {
    let (tree, report, next) = scan_source(args)?;
    // The volume named, else the drive a dump or a generated drive stands for: where Clean-up looks for Temp and Downloads.
    let letter = (next == AFTER_VOLUME)
        .then(|| {
            args.positional
                .get(AFTER_COMMAND)
                .and_then(|s| drive_letter(s))
        })
        .flatten()
        .or(args.drive)
        .unwrap_or('C');
    views::run(&tree, report.tree.linked, &format!("{letter}:\\"))
}

fn cmd_summary(args: &Args) -> Result<(), String> {
    let out = args.out.as_deref().ok_or("summary needs --out FILE")?;
    if let Some(records) = args.synthetic {
        let source = SyntheticSource {
            records,
            record_size: 1024,
        };
        let (tree, _) = scan(&source, &options(args)).map_err(|e| e.to_string())?;
        return summary::run(&tree, None, out);
    }
    let given = args
        .positional
        .get(1)
        .ok_or(r"which drive or folder? e.g. C: or C:\Users")?;
    // «C:» alone is the drive's current folder for Windows; its root is meant.
    let root = if given.len() == 2 && given.ends_with(':') && drive_letter(given).is_some() {
        format!("{given}{}", std::path::MAIN_SEPARATOR)
    } else {
        given.clone()
    };
    let progress = diskdome_core::ScanProgress::default();
    let start = Instant::now();
    let walk = diskdome_scan_fs::scan(Path::new(&root), &progress).map_err(|e| format!("{e:?}"))?;
    println!(
        "walked {root} in {:.2} s: {} entries",
        secs(start.elapsed()),
        walk.tree.len()
    );
    let space =
        diskdome_platform::volumes::volume_space(&root).map(|space| (space.capacity, space.free));
    summary::run(&walk.tree, space, out)
}

fn cmd_inspect(args: &Args) -> Result<(), String> {
    let dump = args.dump.as_ref().ok_or("inspect needs --dump FILE")?;
    let path = args.path.as_deref().ok_or("inspect needs --path FOLDER")?;
    let source = DumpSource::open(dump.clone()).map_err(|e| e.to_string())?;
    let (tree, report) = scan(&source, &options(args)).map_err(|e| e.to_string())?;
    inspect::run(&tree, &source, report.records, path, args.top)
}

fn cmd_verify(args: &Args) -> Result<(), String> {
    let dump = args.dump.as_ref().ok_or("verify needs --dump FILE")?;
    let source = DumpSource::open(dump.clone()).map_err(|e| e.to_string())?;
    let (tree, report) = scan(&source, &options(args)).map_err(|e| e.to_string())?;
    // `--top` is the sample size here; 20 is too few, so the default is 1000.
    let sample = if args.top == 20 { 1000 } else { args.top };
    verify::run(&tree, report.records, args.drive.unwrap_or('C'), sample);
    Ok(())
}

fn cmd_mft_dump(args: &Args) -> Result<(), String> {
    let (volume, _) = open_volume(args)?;
    let path = args.positional.get(2).ok_or("where to? a file path")?;
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut out = std::io::BufWriter::with_capacity(1 << 20, file);
    let start = Instant::now();
    let bytes = write_dump(&volume, &mut out).map_err(|e| e.to_string())?;
    println!(
        "saved {:.0} MB to {path} in {:.1} s",
        mb(bytes),
        secs(start.elapsed())
    );
    Ok(())
}

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let args = match parse_args(&raw) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}\n\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    let result = match args.positional.first().map(String::as_str) {
        Some("mft-read") => cmd_mft_read(&args),
        Some("scan") => cmd_scan(&args),
        Some("elevated-scan") => elevated::run(&args),
        Some("mft-dump") => cmd_mft_dump(&args),
        Some("walk") => cmd_walk(&args),
        Some("inspect") => cmd_inspect(&args),
        Some("verify") => cmd_verify(&args),
        Some("filter") => cmd_filter(&args),
        Some("views") => cmd_views(&args),
        Some("summary") => cmd_summary(&args),
        Some("summary-compare") => summary::run_compare(&args.positional[1..], args.top),
        Some("summary-list") => summary::run_list(args.synthetic),
        Some("compare") => compare::run(&args.positional[1..], args.top),
        Some("usn") => usn::run(&args),
        Some("windows-tool") => tools::run(args.positional.get(1).map(String::as_str)),
        Some("space") => args
            .positional
            .get(1)
            .ok_or_else(|| r"which path? e.g. C:\ or \\server\share\".to_owned())
            .and_then(|path| space::run(path)),
        Some(_) | None => {
            println!("diskdome-cli {}\n\n{USAGE}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
