//! A summary's file (`docs/architecture.md` § Saved scan summaries): our own little-endian binary, no dependency. A
//! mark, the version and the file's length, then the summary's values, then an FNV-1a check sum of everything before
//! it. A file that is not a summary, of another version, cut short or damaged is an error code, never a panic.

use std::hash::Hasher;
use std::io::{ErrorKind, Read, Write};

use crate::category::FileCategory;
use crate::stats::{Fnv, MAX_EXTENSION};
use crate::{Extension, ExtensionRow, Stats, Summary, SummaryFolder, Totals};

/// The first bytes of every summary file.
const MAGIC: [u8; 8] = *b"DDSUMMRY";
/// The format written; a file of another version is not read.
pub const VERSION: u16 = 1;
/// The mark, the version and the file's length.
const HEADER: usize = MAGIC.len() + 2 + 8;
/// The check sum closing the file.
const CHECK: usize = 8;

/// Why a summary file could not be read or written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SummaryError {
    /// Reading or writing failed: the OS's kind; its message goes to the log. `InvalidInput` when a name or a list is
    /// too long for the format.
    Io(ErrorKind),
    /// The file does not start with a summary's mark.
    NotASummary,
    /// A summary of a version this build does not read.
    Version(u16),
    /// The file ends before the summary does.
    Truncated,
    /// The bytes do not add up: the check sum differs or a value is out of its range.
    Corrupt,
}

impl Summary {
    /// Writes the summary to `out` in one call.
    pub fn write_to(&self, mut out: impl Write) -> Result<(), SummaryError> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&MAGIC);
        bytes.extend_from_slice(&VERSION.to_le_bytes());
        // The length, filled in once known.
        bytes.extend_from_slice(&0u64.to_le_bytes());
        for value in [self.time, self.used, self.free] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(&count(self.folders.len())?.to_le_bytes());
        for folder in &self.folders {
            bytes.extend_from_slice(&folder.parent.to_le_bytes());
            let name = folder.name.as_bytes();
            let len =
                u16::try_from(name.len()).map_err(|_| SummaryError::Io(ErrorKind::InvalidInput))?;
            bytes.extend_from_slice(&len.to_le_bytes());
            bytes.extend_from_slice(name);
            put_totals(&mut bytes, folder.totals);
        }
        bytes.extend_from_slice(&count(self.stats.extensions.len())?.to_le_bytes());
        for row in &self.stats.extensions {
            let extension = row.extension.as_str().as_bytes();
            // An extension holds at most `MAX_EXTENSION` bytes: its length fits a byte.
            bytes.push(extension.len() as u8);
            bytes.extend_from_slice(extension);
            bytes.push(row.category as u8);
            put_totals(&mut bytes, row.totals);
        }
        for totals in self.stats.categories {
            put_totals(&mut bytes, totals);
        }
        let length = (bytes.len() + CHECK) as u64;
        bytes[MAGIC.len() + 2..HEADER].copy_from_slice(&length.to_le_bytes());
        bytes.extend_from_slice(&checksum(&bytes).to_le_bytes());
        out.write_all(&bytes)
            .map_err(|error| SummaryError::Io(error.kind()))
    }

    /// Reads a summary written by [`Summary::write_to`].
    pub fn read_from(mut input: impl Read) -> Result<Self, SummaryError> {
        let mut bytes = Vec::new();
        input
            .read_to_end(&mut bytes)
            .map_err(|error| SummaryError::Io(error.kind()))?;
        if !bytes.starts_with(&MAGIC) {
            return Err(if MAGIC.starts_with(&bytes) {
                SummaryError::Truncated
            } else {
                SummaryError::NotASummary
            });
        }
        let mut header = Reader(&bytes[MAGIC.len()..]);
        let (Ok(version), Ok(length)) = (header.u16(), header.u64()) else {
            return Err(SummaryError::Truncated);
        };
        if version != VERSION {
            return Err(SummaryError::Version(version));
        }
        let length = usize::try_from(length).map_err(|_| SummaryError::Corrupt)?;
        if bytes.len() < length {
            return Err(SummaryError::Truncated);
        }
        if bytes.len() > length || length < HEADER + CHECK {
            return Err(SummaryError::Corrupt);
        }
        let (body, check) = bytes.split_at(length - CHECK);
        if checksum(body).to_le_bytes() != check {
            return Err(SummaryError::Corrupt);
        }
        let mut r = Reader(&body[HEADER..]);
        let summary = read_summary(&mut r)?;
        if r.0.is_empty() {
            Ok(summary)
        } else {
            Err(SummaryError::Corrupt)
        }
    }
}

/// The values after the header; a value out of its range is `Corrupt`.
fn read_summary(r: &mut Reader) -> Result<Summary, SummaryError> {
    let (time, used, free) = (r.u64()?, r.u64()?, r.u64()?);
    let folders_len = r.u32()? as usize;
    // Capacities bounded by the bytes left: a damaged count never asks for more memory than the file holds.
    let mut folders = Vec::with_capacity(folders_len.min(r.0.len()));
    for i in 0..folders_len {
        let parent = r.u32()?;
        // The root is its own parent; any other folder comes after its parent.
        if (i == 0 && parent != 0) || (i > 0 && parent as usize >= i) {
            return Err(SummaryError::Corrupt);
        }
        let len = usize::from(r.u16()?);
        let name = String::from_utf8(r.take(len)?.to_vec()).map_err(|_| SummaryError::Corrupt)?;
        folders.push(SummaryFolder {
            parent,
            name,
            totals: r.totals()?,
        });
    }
    let extensions_len = r.u32()? as usize;
    let mut extensions = Vec::with_capacity(extensions_len.min(r.0.len()));
    for _ in 0..extensions_len {
        let len = usize::from(r.u8()?);
        if len > MAX_EXTENSION {
            return Err(SummaryError::Corrupt);
        }
        let written = r.take(len)?;
        // `Extension` is built from a name: a dot, then the extension; it must come back as written.
        let mut name = [b'.'; MAX_EXTENSION + 1];
        name[1..=len].copy_from_slice(written);
        let extension = Extension::of_bytes(&name[..=len]);
        if extension.as_str().as_bytes() != written {
            return Err(SummaryError::Corrupt);
        }
        let category = *FileCategory::ALL
            .get(usize::from(r.u8()?))
            .ok_or(SummaryError::Corrupt)?;
        extensions.push(ExtensionRow {
            extension,
            category,
            totals: r.totals()?,
        });
    }
    let mut categories = [Totals::default(); 12];
    for totals in &mut categories {
        *totals = r.totals()?;
    }
    Ok(Summary {
        time,
        used,
        free,
        folders,
        stats: Stats {
            extensions,
            categories,
        },
    })
}

/// A list's length as the format writes it.
fn count(len: usize) -> Result<u32, SummaryError> {
    u32::try_from(len).map_err(|_| SummaryError::Io(ErrorKind::InvalidInput))
}

fn put_totals(bytes: &mut Vec<u8>, totals: Totals) {
    for value in [totals.files, totals.size, totals.alloc] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
}

fn checksum(bytes: &[u8]) -> u64 {
    let mut hasher = Fnv::default();
    hasher.write(bytes);
    hasher.finish()
}

/// The bytes not read yet; running out is `Corrupt` (past the header, the length and the check sum already matched).
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], SummaryError> {
        if len > self.0.len() {
            return Err(SummaryError::Corrupt);
        }
        let (taken, rest) = self.0.split_at(len);
        self.0 = rest;
        Ok(taken)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], SummaryError> {
        let mut out = [0; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    fn u8(&mut self) -> Result<u8, SummaryError> {
        Ok(self.array::<1>()?[0])
    }

    fn u16(&mut self) -> Result<u16, SummaryError> {
        self.array().map(u16::from_le_bytes)
    }

    fn u32(&mut self) -> Result<u32, SummaryError> {
        self.array().map(u32::from_le_bytes)
    }

    fn u64(&mut self) -> Result<u64, SummaryError> {
        self.array().map(u64::from_le_bytes)
    }

    fn totals(&mut self) -> Result<Totals, SummaryError> {
        Ok(Totals {
            files: self.u64()?,
            size: self.u64()?,
            alloc: self.u64()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{MAGIC, SummaryError};
    use crate::Summary;
    use crate::summary::tests::{empty, summary_of};
    use crate::testing::add;

    /// A summary with folders, extensions and categories.
    fn sample() -> Summary {
        let mut tree = empty();
        let root = add(&mut tree, "C:", 0, 0, true);
        let videos = add(&mut tree, "Vidéos", root, 0, true);
        add(&mut tree, "a.mp4", videos, 300, false);
        add(&mut tree, "notes.txt", root, 20, false);
        add(&mut tree, "pagefile.sys", root, 400, false);
        add(&mut tree, "README", root, 5, false);
        tree.finish(root);
        summary_of(&tree)
    }

    fn written(summary: &Summary) -> Vec<u8> {
        let mut bytes = Vec::new();
        summary.write_to(&mut bytes).expect("written to memory");
        bytes
    }

    #[test]
    fn a_summary_reads_back_as_written() {
        let summary = sample();
        assert!(summary.stats.extensions.len() >= 3, "{summary:?}");
        let read = Summary::read_from(written(&summary).as_slice());
        assert_eq!(read, Ok(summary));
    }

    #[test]
    fn a_file_cut_anywhere_is_an_error() {
        let bytes = written(&sample());
        for cut in 0..bytes.len() {
            assert!(
                Summary::read_from(&bytes[..cut]).is_err(),
                "cut at {cut} of {}",
                bytes.len()
            );
        }
        assert_eq!(
            Summary::read_from(&bytes[..bytes.len() - 1]),
            Err(SummaryError::Truncated)
        );
    }

    #[test]
    fn a_changed_byte_is_corrupt() {
        let mut bytes = written(&sample());
        let middle = bytes.len() / 2;
        bytes[middle] ^= 0x40;
        assert_eq!(
            Summary::read_from(bytes.as_slice()),
            Err(SummaryError::Corrupt)
        );
    }

    #[test]
    fn another_file_is_not_a_summary() {
        assert_eq!(
            Summary::read_from(b"PK\x03\x04 a zip file".as_slice()),
            Err(SummaryError::NotASummary)
        );
        assert_eq!(
            Summary::read_from(&[0u8; 0][..]),
            Err(SummaryError::Truncated)
        );
    }

    #[test]
    fn another_version_is_not_read() {
        let mut bytes = written(&sample());
        bytes[MAGIC.len()..MAGIC.len() + 2].copy_from_slice(&2u16.to_le_bytes());
        assert_eq!(
            Summary::read_from(bytes.as_slice()),
            Err(SummaryError::Version(2))
        );
    }

    #[test]
    fn a_folder_before_its_parent_is_corrupt_even_with_a_good_check_sum() {
        let mut summary = sample();
        summary.folders[1].parent = 1;
        assert_eq!(
            Summary::read_from(written(&summary).as_slice()),
            Err(SummaryError::Corrupt)
        );
    }
}
