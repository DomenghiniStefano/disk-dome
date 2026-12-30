//! End-to-end tests of the pipeline on `$MFT` images built in memory.

use diskdome_core::{ScanProgress, flag};

use crate::pipeline::{
    DEFAULT_CHUNK_BYTES, DEFAULT_THREADS, Options, ScanError, Source, scan, scan_with_progress,
};
use crate::record::{NS_DOS, NS_POSIX, NS_WIN32, NS_WIN32_AND_DOS};
use crate::synthetic::{
    EXTENSIONS, MemoryReader, MemorySource, RecordSpec, SyntheticSource, write_record,
};

const RS: usize = 1024;

/// An image of `count` records, all free except those `fill` writes.
fn image(count: usize, fill: impl Fn(u64, &mut [u8])) -> MemorySource {
    let mut data = vec![0u8; count * RS];
    let (records, _) = data.as_chunks_mut::<RS>();
    for (r, rec) in records.iter_mut().enumerate() {
        fill(r as u64, rec);
    }
    MemorySource {
        data,
        record_size: RS,
    }
}

fn small_options() -> Options {
    // Tiny chunks and several threads, so records spread over many chunks and workers.
    Options {
        threads: 3,
        chunk_bytes: 4 * RS,
    }
}

#[test]
fn builds_the_tree_with_totals() {
    let src = image(40, |r, rec| match r {
        5 => write_record(
            rec,
            r,
            &RecordSpec {
                dir: true,
                names: &[(5, ".", NS_WIN32_AND_DOS)],
                ..RecordSpec::default()
            },
        ),
        // $MFT-like system file in the root.
        0 => write_record(
            rec,
            r,
            &RecordSpec {
                names: &[(5, "$MFT", NS_WIN32_AND_DOS)],
                size: Some((40 * 1024, 40 * 1024)),
                ..RecordSpec::default()
            },
        ),
        // Folder "Users" with a long name and a DOS alias.
        16 => write_record(
            rec,
            r,
            &RecordSpec {
                dir: true,
                names: &[(5, "USERS~1", NS_DOS), (5, "Users", NS_WIN32)],
                ..RecordSpec::default()
            },
        ),
        // Files in Users.
        17 => write_record(
            rec,
            r,
            &RecordSpec {
                names: &[(16, "big.bin", NS_WIN32_AND_DOS)],
                size: Some((10_000, 12_288)),
                mtime_unix: 1_650_000_000,
                ctime_unix: 1_550_000_000,
                ..RecordSpec::default()
            },
        ),
        18 => write_record(
            rec,
            r,
            &RecordSpec {
                names: &[(16, "tiny.txt", NS_POSIX)],
                size: Some((100, 0)),
                ..RecordSpec::default()
            },
        ),
        // A file hard-linked into the root and into Users: counted once.
        19 => write_record(
            rec,
            r,
            &RecordSpec {
                names: &[(16, "link-a", NS_WIN32), (5, "link-b", NS_WIN32)],
                size: Some((5_000, 8_192)),
                ctime_unix: 1_560_000_000,
                ..RecordSpec::default()
            },
        ),
        // A file whose sizes and name live in an extension record (attribute list).
        20 => write_record(
            rec,
            r,
            &RecordSpec {
                ..RecordSpec::default()
            },
        ),
        33 => write_record(
            rec,
            r,
            &RecordSpec {
                base: 20,
                names: &[(16, "fragmented.vhdx", NS_WIN32)],
                size: Some((1_000_000, 1_048_576)),
                ..RecordSpec::default()
            },
        ),
        // A deleted file: not in use.
        21 => write_record(
            rec,
            r,
            &RecordSpec {
                in_use: false,
                names: &[(16, "deleted", NS_WIN32)],
                size: Some((999_999, 1_000_000)),
                ..RecordSpec::default()
            },
        ),
        // A torn record: fixup fails.
        22 => {
            write_record(
                rec,
                r,
                &RecordSpec {
                    names: &[(16, "torn", NS_WIN32)],
                    size: Some((777, 4096)),
                    ..RecordSpec::default()
                },
            );
            rec[1022] ^= 0xFF;
        }
        // An orphan: its parent is a free record.
        23 => write_record(
            rec,
            r,
            &RecordSpec {
                names: &[(30, "orphan", NS_WIN32)],
                size: Some((1, 0)),
                ..RecordSpec::default()
            },
        ),
        _ => {}
    });

    let (tree, report) = scan(&src, &small_options()).expect("scan");
    assert_eq!(report.records, 40);
    assert_eq!(report.extension_records, 1);
    assert_eq!(report.extra_links, 1);
    assert_eq!(report.tree.unreachable, 1, "the orphan");

    assert_eq!(
        tree.name(16),
        "Users",
        "the long name wins over the DOS alias"
    );
    assert_eq!(tree.name(20), "fragmented.vhdx");
    assert_eq!(tree.mtime[17], 1_650_000_000);
    assert_eq!(tree.ctime[17], 1_550_000_000);
    assert_eq!(tree.size[20], 1_000_000);
    assert_eq!(tree.flags[21] & flag::PRESENT, 0);
    assert_eq!(tree.flags[22] & flag::PRESENT, 0);

    let users = 10_000 + 100 + 5_000 + 1_000_000;
    assert_eq!(tree.size[16], users);
    assert_eq!(tree.alloc_bytes(16), 12_288 + 8_192 + 1_048_576);
    assert_eq!(
        tree.size[5],
        users + 40 * 1024 + 5_000,
        "the extra link shows the file's size"
    );
    assert_eq!(
        tree.alloc_bytes(5),
        12_288 + 8_192 + 1_048_576 + 40 * 1024,
        "the extra link's clusters are counted once"
    );
    assert_eq!(tree.path(20, '\\'), "Users\\fragmented.vhdx");

    let extra = tree
        .children(5)
        .iter()
        .copied()
        .find(|&c| tree.name(c) == "link-b");
    let extra = extra.expect("the second link is listed in the root");
    assert_ne!(tree.flags[extra as usize] & flag::EXTRA_LINK, 0);
    assert_eq!(tree.size[extra as usize], 5_000);
    assert_eq!(tree.alloc[extra as usize], 0);
    assert_eq!(
        tree.ctime[extra as usize], 1_560_000_000,
        "the extra link is the same file, created once"
    );
    assert_ne!(tree.flags[extra as usize] & flag::HARD_LINKS, 0);
    assert_ne!(tree.flags[19] & flag::HARD_LINKS, 0);
}

#[test]
fn chunking_does_not_change_the_result() {
    let src = SyntheticSource {
        records: 50_000,
        record_size: RS,
    };
    let (a, ra) = scan(
        &src,
        &Options {
            threads: 1,
            chunk_bytes: 1 << 20,
        },
    )
    .expect("scan");
    let (b, rb) = scan(
        &src,
        &Options {
            threads: 7,
            chunk_bytes: 3 * RS,
        },
    )
    .expect("scan");
    assert_eq!(ra.tree, rb.tree);
    assert_eq!(a.size, b.size);
    assert_eq!(a.alloc, b.alloc);
    assert_eq!(a.names, b.names);
    assert!(ra.tree.dirs > 6000 && ra.tree.files > 40_000);
    assert_eq!(ra.tree.unreachable, 0);
    // The root holds the sum of every file.
    let files: u64 = (0..a.len() as u32)
        .filter(|&i| a.flags[i as usize] & flag::LINKED != 0 && !a.is_dir(i))
        .map(|i| a.size[i as usize])
        .sum();
    assert_eq!(a.size[5], files);
}

/// A type filter measured on the generated drive lets files through: every extension of the list is there.
#[test]
fn generated_files_carry_every_listed_extension() {
    let src = SyntheticSource {
        records: 5_000,
        record_size: RS,
    };
    let (tree, _) = scan(&src, &small_options()).expect("scan");
    let stats = diskdome_core::stats(&tree);
    let mut found: Vec<&str> = stats
        .extensions
        .iter()
        .map(|row| row.extension.as_str())
        .collect();
    found.sort_unstable();
    let mut listed = EXTENSIONS.to_vec();
    listed.sort_unstable();
    assert_eq!(found, listed);
}

#[test]
fn a_dump_scans_like_its_source() {
    use crate::dump::{DumpSource, write_dump};
    let src = SyntheticSource {
        records: 5_000,
        record_size: RS,
    };
    let path = std::env::temp_dir().join(format!("diskdome-test-{}.ddmft", std::process::id()));
    let mut file = std::fs::File::create(&path).expect("create");
    let bytes = write_dump(&src, &mut file).expect("dump");
    drop(file);
    assert_eq!(bytes, 5_000 * RS as u64);
    let dump = DumpSource::open(path.clone()).expect("open");
    let (a, _) = scan(&src, &small_options()).expect("scan");
    let (b, _) = scan(&dump, &small_options()).expect("scan dump");
    let _ = std::fs::remove_file(&path);
    assert_eq!(a.size, b.size);
    assert_eq!(a.names, b.names);
}

/// More concurrent reads slow an NVMe drive down: the pool stays at eight threads whatever the
/// cores, with 4 MB reads.
#[test]
fn default_options_use_eight_threads_and_4_mb_chunks() {
    let o = Options::default();
    assert_eq!(o.threads, 8);
    assert_eq!(o.chunk_bytes, 4 * 1024 * 1024);
    assert_eq!(
        (o.threads, o.chunk_bytes),
        (DEFAULT_THREADS, DEFAULT_CHUNK_BYTES)
    );
}

#[test]
fn the_live_counters_count_the_records_read() {
    let src = image(24, |r, rec| {
        let spec = match r {
            5 => RecordSpec {
                dir: true,
                names: &[(5, ".", NS_WIN32_AND_DOS)],
                ..RecordSpec::default()
            },
            16 => RecordSpec {
                dir: true,
                names: &[(5, "Users", NS_WIN32)],
                ..RecordSpec::default()
            },
            17 => RecordSpec {
                names: &[(16, "big.bin", NS_WIN32)],
                size: Some((10_000, 12_288)),
                ..RecordSpec::default()
            },
            18 => RecordSpec {
                names: &[(16, "tiny.txt", NS_WIN32)],
                size: Some((100, 0)),
                ..RecordSpec::default()
            },
            // Not in use: not counted.
            19 => RecordSpec {
                in_use: false,
                names: &[(16, "deleted", NS_WIN32)],
                size: Some((999, 4096)),
                ..RecordSpec::default()
            },
            _ => return,
        };
        write_record(rec, r, &spec);
    });
    let progress = ScanProgress::default();
    scan_with_progress(&src, &small_options(), &progress).expect("scan");
    assert_eq!(progress.folders(), 2, "the root and Users");
    assert_eq!(progress.files(), 2);
    assert_eq!(progress.bytes(), 10_100);
}

/// § 2.2: the interface's time left needs how many records the index holds and how many were read; over many small
/// chunks and threads, every record is counted once.
#[test]
fn the_index_read_counts_every_record_once() {
    let src = SyntheticSource {
        records: 5_000,
        record_size: RS,
    };
    let progress = ScanProgress::default();
    scan_with_progress(&src, &small_options(), &progress).expect("scan");
    assert_eq!(progress.records_total(), 5_000);
    assert_eq!(progress.records_read(), 5_000);
}

#[test]
fn a_stop_request_ends_the_scan() {
    let src = SyntheticSource {
        records: 5_000,
        record_size: RS,
    };
    let progress = ScanProgress::default();
    progress.request_stop();
    assert_eq!(
        scan_with_progress(&src, &small_options(), &progress).err(),
        Some(ScanError::Stopped)
    );
}

#[test]
fn the_side_tables_come_from_the_records() {
    let junction = crate::side::tests::name_link(0xA000_0003, "\\??\\C:\\Users", "C:\\Users");
    let zone: &[u8] = b"[ZoneTransfer]\r\nZoneId=3\r\nHostUrl=https://example.com/a.zip\r\n";
    let src = image(40, |r, rec| match r {
        5 => write_record(
            rec,
            r,
            &RecordSpec {
                dir: true,
                names: &[(5, ".", NS_WIN32_AND_DOS)],
                sequence: 5,
                ..RecordSpec::default()
            },
        ),
        // A junction in the root.
        16 => write_record(
            rec,
            r,
            &RecordSpec {
                dir: true,
                names: &[(5, "Documents and Settings", NS_WIN32)],
                sequence: 3,
                reparse: Some(junction.as_slice()),
                ..RecordSpec::default()
            },
        ),
        // A download with a second stream of its own; its third stream lives in an extension record.
        17 => write_record(
            rec,
            r,
            &RecordSpec {
                names: &[(5, "a.zip", NS_WIN32)],
                size: Some((10, 0)),
                streams: &[("Zone.Identifier", zone), ("notes", &b"x"[..])],
                ..RecordSpec::default()
            },
        ),
        30 => write_record(
            rec,
            r,
            &RecordSpec {
                base: 17,
                streams: &[("more", &b"y"[..])],
                ..RecordSpec::default()
            },
        ),
        // Compressed by Windows: its compression stream is no alternate stream.
        18 => write_record(
            rec,
            r,
            &RecordSpec {
                names: &[(5, "game.exe", NS_WIN32)],
                size: Some((10, 0)),
                streams: &[("WofCompressedData", &b"z"[..])],
                ..RecordSpec::default()
            },
        ),
        _ => {}
    });
    let (tree, report) = scan(&src, &small_options()).expect("scan");
    let target = tree.link_target(16).expect("a junction");
    assert_eq!(
        (target.kind, target.target),
        (diskdome_core::LinkKind::Junction, "C:\\Users")
    );
    assert_eq!(tree.download_source(17), Some("https://example.com/a.zip"));
    assert_eq!(tree.download_source(18), None);
    assert_eq!(
        tree.streams(17),
        3,
        "the mark, notes and the extension record's"
    );
    assert_eq!(tree.streams(18), 0);
    assert_eq!(tree.folder_reference(16), Some(16 | (3 << 48)));
    assert_eq!(tree.folder_reference(5), Some(5 | (5 << 48)));
    assert_eq!(tree.folder_reference(17), None, "a file");
    let volume = tree.volume.expect("an index read knows its volume");
    assert_eq!(volume.mft_bytes, 40 * RS as u64);
    assert_eq!(
        volume.mft_records_in_use, 5,
        "four base records and one extension"
    );
    assert_eq!(report.records_in_use, 5);
    assert_eq!(tree.owner(17), None, "a memory image has no $Secure");
}

/// The scan's own marks never leave it: no entry keeps the DOS-name mark (core's `SCAN_SCRATCH`), and none carries
/// `UNREADABLE`, which only the directory walk sets.
#[test]
fn the_scans_scratch_bits_are_cleared_before_hand_out() {
    let src = image(40, |r, rec| {
        let spec = match r {
            5 => RecordSpec {
                dir: true,
                names: &[(5, ".", NS_WIN32_AND_DOS)],
                ..RecordSpec::default()
            },
            // Only a DOS name: its mark is set at parse and no long name ever replaces it.
            16 => RecordSpec {
                names: &[(5, "DOSONLY.TXT", NS_DOS)],
                size: Some((10, 0)),
                ..RecordSpec::default()
            },
            // A DOS name in the base record, the long one in an extension record: replaced in the merge.
            17 => RecordSpec {
                names: &[(5, "LONGNA~1.TXT", NS_DOS)],
                ..RecordSpec::default()
            },
            30 => RecordSpec {
                base: 17,
                names: &[(5, "long name.txt", NS_WIN32)],
                ..RecordSpec::default()
            },
            // The slot keeps a DOS name in one folder, the long name in another becomes an extra link.
            18 => RecordSpec {
                dir: true,
                names: &[(5, "Folder", NS_WIN32)],
                ..RecordSpec::default()
            },
            19 => RecordSpec {
                names: &[(18, "B~1.TXT", NS_DOS), (5, "b.txt", NS_WIN32)],
                size: Some((5, 0)),
                ..RecordSpec::default()
            },
            // Not in use.
            20 => RecordSpec {
                in_use: false,
                names: &[(5, "gone", NS_WIN32)],
                ..RecordSpec::default()
            },
            _ => return,
        };
        write_record(rec, r, &spec);
    });
    let (tree, report) = scan(&src, &small_options()).expect("scan");
    assert_eq!(tree.name(16), "DOSONLY.TXT");
    assert_ne!(
        tree.flags[16] & flag::PRESENT,
        0,
        "a DOS-only name is an entry"
    );
    assert_eq!(tree.name(17), "long name.txt");
    assert_eq!(tree.name(19), "B~1.TXT");
    assert_eq!(report.extra_links, 1, "b.txt in the root");
    for (i, f) in tree.flags.iter().enumerate() {
        assert_eq!(
            f & (flag::SCAN_SCRATCH | flag::UNREADABLE),
            0,
            "entry {i}: {f:#010b}"
        );
    }
}

/// A volume whose `$Secure` cannot be read is scanned without its owners, and the report says why.
#[test]
fn owners_that_cannot_be_read_are_reported() {
    const DENIED: ScanError = ScanError::Io {
        op: "ReadFile",
        code: 5,
    };
    struct NoSecure(MemorySource);
    impl Source for NoSecure {
        type Reader<'a> = MemoryReader<'a>;
        fn open_reader(&self) -> Result<Self::Reader<'_>, ScanError> {
            self.0.open_reader()
        }
        fn len(&self) -> u64 {
            self.0.len()
        }
        fn record_size(&self) -> usize {
            self.0.record_size()
        }
        fn alignment(&self) -> usize {
            self.0.alignment()
        }
        fn security_descriptors(&self, _read: &mut dyn FnMut(&[u8])) -> Result<(), ScanError> {
            Err(DENIED)
        }
    }
    let root = |r: u64, rec: &mut [u8]| {
        if r == 5 {
            write_record(
                rec,
                r,
                &RecordSpec {
                    dir: true,
                    names: &[(5, ".", NS_WIN32_AND_DOS)],
                    ..RecordSpec::default()
                },
            );
        }
    };
    let (tree, report) = scan(&NoSecure(image(24, root)), &small_options()).expect("scan");
    assert_eq!(report.owners_unread, Some(DENIED));
    assert!(tree.side.owner_sids.is_empty());
    let (_, report) = scan(&image(24, root), &small_options()).expect("scan");
    assert_eq!(
        report.owners_unread, None,
        "a memory image has no $Secure: nothing to read, nothing failed"
    );
}
