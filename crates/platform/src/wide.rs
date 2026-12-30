//! The NUL-terminated UTF-16 text Win32 calls take, and the text back from the fixed buffers they fill.

use std::ffi::OsStr;
use std::iter::once;
use std::os::windows::ffi::OsStrExt;

/// A volume label's or a file system name's buffer: `MAX_PATH + 1`, as `GetVolumeInformation*W` asks.
pub(crate) const NAME_LEN: usize = 261;

/// `text` as NUL-terminated UTF-16, for a Win32 call.
pub(crate) fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    nul_terminated(&text.as_ref().encode_wide().collect::<Vec<_>>())
}

/// `units` with a NUL after them.
pub(crate) fn nul_terminated(units: &[u16]) -> Vec<u16> {
    units.iter().copied().chain(once(0)).collect()
}

/// The text in `buffer` up to its first NUL (all of it when it has none), invalid UTF-16 replaced.
pub(crate) fn from_wide_nul(buffer: &[u16]) -> String {
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..len])
}

#[cfg(test)]
mod tests {
    use super::{from_wide_nul, wide};

    #[test]
    fn wide_text_ends_with_one_nul() {
        assert_eq!(wide("C:"), [u16::from(b'C'), u16::from(b':'), 0]);
        assert_eq!(wide(""), [0]);
    }

    #[test]
    fn the_text_stops_at_the_first_nul_or_the_buffer_end() {
        let ntfs = [u16::from(b'N'), u16::from(b'T'), 0, u16::from(b'X')];
        assert_eq!(from_wide_nul(&ntfs), "NT");
        assert_eq!(from_wide_nul(&ntfs[..2]), "NT");
        assert_eq!(from_wide_nul(&[]), "");
    }
}
