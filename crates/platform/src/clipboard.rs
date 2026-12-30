//! The clipboard (`docs/screens.md` § 6.3 group 2, § 6.5 Copy, Cut and Paste, § 4.4 Copy as image): text, files the
//! way File Explorer puts them (so they paste in Explorer, on the desktop and back into DiskDome), and an image.

use std::path::PathBuf;

use crate::shell::ShellError;

/// What a paste of files does to the originals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipEffect {
    /// Ctrl+C: the originals stay.
    Copy,
    /// Ctrl+X: the paste moves them.
    Cut,
}

/// The size of a `BITMAPINFOHEADER`, the header of a device-independent bitmap (`CF_DIB`).
#[cfg(any(windows, test))]
const DIB_HEADER_BYTES: u32 = 40;
/// A DIB has one colour plane.
#[cfg(any(windows, test))]
const DIB_PLANES: u16 = 1;
/// Four bytes per pixel, blue, green, red, then a byte Windows' `BI_RGB` ignores.
#[cfg(any(windows, test))]
const DIB_BITS_PER_PIXEL: u16 = 32;
/// `BI_RGB`: no compression.
#[cfg(any(windows, test))]
const DIB_UNCOMPRESSED: u32 = 0;
#[cfg(any(windows, test))]
const BYTES_PER_PIXEL: usize = 4;

/// `rgba` (rows top to bottom, 4 bytes a pixel) as a `CF_DIB`: the header, then the rows bottom to top in blue, green,
/// red order. `None` when `rgba` is not `width × height` pixels or the size does not fit a DIB.
#[cfg(any(windows, test))]
fn dib(rgba: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let row = usize::try_from(width).ok()?.checked_mul(BYTES_PER_PIXEL)?;
    let size = row.checked_mul(usize::try_from(height).ok()?)?;
    if rgba.len() != size || size == 0 {
        return None;
    }
    let mut out = Vec::with_capacity(DIB_HEADER_BYTES as usize + size);
    out.extend_from_slice(&DIB_HEADER_BYTES.to_le_bytes());
    out.extend_from_slice(&i32::try_from(width).ok()?.to_le_bytes());
    // A positive height: the rows go bottom to top.
    out.extend_from_slice(&i32::try_from(height).ok()?.to_le_bytes());
    out.extend_from_slice(&DIB_PLANES.to_le_bytes());
    out.extend_from_slice(&DIB_BITS_PER_PIXEL.to_le_bytes());
    out.extend_from_slice(&DIB_UNCOMPRESSED.to_le_bytes());
    out.extend_from_slice(&u32::try_from(size).ok()?.to_le_bytes());
    // Resolution (2 × 4 bytes) and palette counts (2 × 4 bytes): none.
    out.extend_from_slice(&[0; 16]);
    for line in rgba.chunks_exact(row).rev() {
        for pixel in line.as_chunks::<BYTES_PER_PIXEL>().0 {
            out.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
        }
    }
    Some(out)
}

/// Where a `DROPFILES` header keeps its fields: the list's offset first, the «wide characters» flag after the drop
/// point (two `i32`) and the `fNC` flag.
#[cfg(any(windows, test))]
const DROP_FILES_OFFSET: usize = 0;
#[cfg(any(windows, test))]
const DROP_WIDE_OFFSET: usize = 16;
/// The size of a `DROPFILES` header: the list follows it.
#[cfg(any(windows, test))]
const DROP_HEADER_BYTES: usize = 20;

/// A `CF_HDROP` block: the `DROPFILES` header, then each path in UTF-16 ending with a NUL, and one more NUL.
#[cfg(any(windows, test))]
fn drop_files(paths: &[Vec<u16>]) -> Vec<u8> {
    let mut out = vec![0u8; DROP_HEADER_BYTES];
    out[DROP_FILES_OFFSET..DROP_FILES_OFFSET + 4]
        .copy_from_slice(&(DROP_HEADER_BYTES as u32).to_le_bytes());
    out[DROP_WIDE_OFFSET..DROP_WIDE_OFFSET + 4].copy_from_slice(&1u32.to_le_bytes());
    for unit in paths
        .iter()
        .flat_map(|path| path.iter().copied().chain([0]))
    {
        out.extend_from_slice(&unit.to_le_bytes());
    }
    out.extend_from_slice(&[0, 0]);
    out
}

/// The paths of a `CF_HDROP` block, in UTF-16. `None` when the block is malformed or holds ANSI names.
// shortcut: ANSI lists (programs from before Windows 2000) are not read; read them if a user meets one.
#[cfg(any(windows, test))]
fn dropped_files(block: &[u8]) -> Option<Vec<Vec<u16>>> {
    let field = |at: usize| -> Option<u32> {
        Some(u32::from_le_bytes(block.get(at..at + 4)?.try_into().ok()?))
    };
    if field(DROP_WIDE_OFFSET)? == 0 {
        return None;
    }
    let start = usize::try_from(field(DROP_FILES_OFFSET)?).ok()?;
    let units: Vec<u16> = block
        .get(start..)?
        .as_chunks::<{ size_of::<u16>() }>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    Some(
        units
            .split(|&unit| unit == 0)
            .take_while(|path| !path.is_empty())
            .map(<[u16]>::to_vec)
            .collect(),
    )
}

/// Puts `text` on the clipboard, replacing what was there.
#[cfg(windows)]
pub fn set_text(text: &str) -> Result<(), ShellError> {
    use windows_sys::Win32::System::Ole::CF_UNICODETEXT;

    let bytes: Vec<u8> = text
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect();
    win::put(&[(u32::from(CF_UNICODETEXT), bytes)])
}

/// Puts text on the clipboard: not on this platform yet.
#[cfg(not(windows))]
pub fn set_text(_text: &str) -> Result<(), ShellError> {
    Err(crate::shell::UNSUPPORTED)
}

/// Puts files on the clipboard as File Explorer does: Explorer, the desktop and DiskDome paste them, and a cut tells
/// the paste to move them.
#[cfg(windows)]
pub fn set_files(paths: &[PathBuf], effect: ClipEffect) -> Result<(), ShellError> {
    use std::os::windows::ffi::OsStrExt;

    use windows_sys::Win32::System::Ole::{CF_HDROP, DROPEFFECT_COPY, DROPEFFECT_MOVE};

    let preferred = win::preferred_effect_format().ok_or_else(win::refused)?;
    let wide: Vec<Vec<u16>> = paths
        .iter()
        .map(|path| path.as_os_str().encode_wide().collect())
        .collect();
    let drop_effect = match effect {
        ClipEffect::Copy => DROPEFFECT_COPY,
        ClipEffect::Cut => DROPEFFECT_MOVE,
    };
    win::put(&[
        (u32::from(CF_HDROP), drop_files(&wide)),
        (preferred, drop_effect.to_le_bytes().to_vec()),
    ])
}

/// Puts files on the clipboard: not on this platform yet.
#[cfg(not(windows))]
pub fn set_files(_paths: &[PathBuf], _effect: ClipEffect) -> Result<(), ShellError> {
    Err(crate::shell::UNSUPPORTED)
}

/// The files on the clipboard, put there by DiskDome, File Explorer or another program, and whether they were cut.
/// `None` when the clipboard holds no files.
#[cfg(windows)]
pub fn files() -> Option<(Vec<PathBuf>, ClipEffect)> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    use windows_sys::Win32::System::Ole::{CF_HDROP, DROPEFFECT_MOVE};

    let _open = win::Opened::new()?;
    let paths = dropped_files(&win::read(u32::from(CF_HDROP))?)?
        .iter()
        .map(|wide| PathBuf::from(OsString::from_wide(wide)))
        .collect();
    let moved = win::preferred_effect_format()
        .and_then(win::read)
        .and_then(|bytes| Some(u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?)))
        .is_some_and(|effect| effect & DROPEFFECT_MOVE != 0);
    Some((
        paths,
        if moved {
            ClipEffect::Cut
        } else {
            ClipEffect::Copy
        },
    ))
}

/// The files on the clipboard: none on this platform yet.
#[cfg(not(windows))]
pub fn files() -> Option<(Vec<PathBuf>, ClipEffect)> {
    None
}

/// Puts an image on the clipboard: `rgba` holds `width × height` pixels, rows top to bottom, 4 bytes each. `false`
/// when the size does not match. Not called yet: it is the map menu's «Copy as image» (§ 4.4), built with that menu.
#[cfg(windows)]
pub fn set_image(rgba: &[u8], width: u32, height: u32) -> bool {
    use windows_sys::Win32::System::Ole::CF_DIB;

    dib(rgba, width, height).is_some_and(|bitmap| win::put(&[(u32::from(CF_DIB), bitmap)]).is_ok())
}

/// Puts an image on the clipboard: not on this platform yet.
#[cfg(not(windows))]
pub fn set_image(_rgba: &[u8], _width: u32, _height: u32) -> bool {
    false
}

#[cfg(windows)]
mod win {
    use std::ptr::null_mut;
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{GlobalFree, HGLOBAL};
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, RegisterClipboardFormatW,
        SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
    };
    use windows_sys::Win32::UI::Shell::CFSTR_PREFERREDDROPEFFECT;

    use crate::file_ops::win::last_error;
    use crate::shell::{ShellCause, ShellError};

    /// Another program may hold the clipboard for a moment (a clipboard manager reading it): try this many times.
    const OPEN_TRIES: u32 = 10;
    const OPEN_WAIT: Duration = Duration::from_millis(10);

    /// The clipboard, open on this thread until dropped.
    pub(super) struct Opened(());

    impl Opened {
        pub(super) fn new() -> Option<Self> {
            for _ in 0..OPEN_TRIES {
                // SAFETY: no owner window: the clipboard is opened for this thread.
                if unsafe { OpenClipboard(null_mut()) } != 0 {
                    return Some(Self(()));
                }
                std::thread::sleep(OPEN_WAIT);
            }
            None
        }
    }

    impl Drop for Opened {
        fn drop(&mut self) {
            // SAFETY: the clipboard was opened by `new` on this thread, closed once.
            unsafe { CloseClipboard() };
        }
    }

    /// The format File Explorer reads to tell a cut from a copy.
    pub(super) fn preferred_effect_format() -> Option<u32> {
        // SAFETY: a NUL-terminated constant.
        let format = unsafe { RegisterClipboardFormatW(CFSTR_PREFERREDDROPEFFECT) };
        (format != 0).then_some(format)
    }

    /// `bytes` in a movable global block, as the clipboard takes it.
    fn global(bytes: &[u8]) -> Option<HGLOBAL> {
        // SAFETY: a plain allocation of `bytes.len()` bytes (at least one, as Windows wants).
        let block = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) };
        if block.is_null() {
            return None;
        }
        // SAFETY: `block` is ours and unlocked.
        let target = unsafe { GlobalLock(block) };
        if target.is_null() {
            // SAFETY: ours, never handed to the clipboard.
            unsafe { GlobalFree(block) };
            return None;
        }
        // SAFETY: `target` holds at least `bytes.len()` bytes and does not overlap `bytes`; unlocked once.
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), target.cast::<u8>(), bytes.len());
            GlobalUnlock(block);
        }
        Some(block)
    }

    /// Windows refused a step of the clipboard, with its last error. Called right after the refused call, before
    /// anything else can overwrite that error.
    pub(super) fn refused() -> ShellError {
        ShellError {
            cause: ShellCause::Other,
            os_code: last_error(),
        }
    }

    /// Empties the clipboard and puts each `(format, bytes)` on it. [`ShellCause::ClipboardBusy`] when another program
    /// keeps it open, else Windows' error when it refuses one of them.
    pub(super) fn put(formats: &[(u32, Vec<u8>)]) -> Result<(), ShellError> {
        let Some(_open) = Opened::new() else {
            return Err(ShellError {
                cause: ShellCause::ClipboardBusy,
                os_code: last_error(),
            });
        };
        // SAFETY: the clipboard is open on this thread.
        if unsafe { EmptyClipboard() } == 0 {
            return Err(refused());
        }
        for (format, bytes) in formats {
            let block = global(bytes).ok_or_else(refused)?;
            // SAFETY: the clipboard is open; on success it owns `block`.
            if unsafe { SetClipboardData(*format, block) }.is_null() {
                let error = refused();
                // SAFETY: the clipboard refused it: still ours.
                unsafe { GlobalFree(block) };
                return Err(error);
            }
        }
        Ok(())
    }

    /// The bytes of `format` on the clipboard, which the caller holds open ([`Opened`]).
    pub(super) fn read(format: u32) -> Option<Vec<u8>> {
        // SAFETY: the clipboard is open on this thread; the block stays the clipboard's.
        let block = unsafe { GetClipboardData(format) };
        if block.is_null() {
            return None;
        }
        // SAFETY: a global block of the clipboard: its size, then locked and unlocked once while it is read.
        unsafe {
            let size = GlobalSize(block);
            let source = GlobalLock(block);
            if source.is_null() {
                return None;
            }
            let bytes = std::slice::from_raw_parts(source.cast::<u8>(), size).to_vec();
            GlobalUnlock(block);
            Some(bytes)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{dib, drop_files, dropped_files};

    /// § 4.4 Copy as image: a DIB holds the rows bottom to top, blue first; the header says the size.
    #[test]
    fn an_image_becomes_a_bottom_up_dib() {
        let top = [1, 2, 3, 255];
        let bottom = [4, 5, 6, 255];
        let bitmap = dib(&[top, bottom].concat(), 1, 2).expect("a 1 × 2 image");
        let header = super::DIB_HEADER_BYTES as usize;
        assert_eq!(bitmap.len(), header + 8);
        assert_eq!(bitmap[4..8], 1i32.to_le_bytes(), "width");
        assert_eq!(
            bitmap[8..12],
            2i32.to_le_bytes(),
            "height, positive: bottom to top"
        );
        assert_eq!(bitmap[header..], [6, 5, 4, 255, 3, 2, 1, 255]);
    }

    /// An image whose bytes are not `width × height` pixels is refused, not read past its end.
    #[test]
    fn an_image_of_the_wrong_size_is_refused() {
        assert_eq!(dib(&[0; 12], 2, 2), None);
        assert_eq!(dib(&[], 0, 0), None);
    }

    /// A list of files reads back as written, names outside ASCII included.
    #[test]
    fn a_file_list_reads_back() {
        let paths: Vec<Vec<u16>> = [r"C:\Foto\è.jpg", r"\\nas\share\a b"]
            .iter()
            .map(|p| p.encode_utf16().collect())
            .collect();
        assert_eq!(dropped_files(&drop_files(&paths)), Some(paths));
    }

    /// A list of ANSI names, from an old program, is not misread as UTF-16.
    #[test]
    fn an_ansi_file_list_is_not_read() {
        let mut block = drop_files(&[vec![u16::from(b'a')]]);
        block[super::DROP_WIDE_OFFSET] = 0;
        assert_eq!(dropped_files(&block), None);
    }

    /// The round trips through Windows' clipboard. Each test keeps what the clipboard held and puts it back, even when
    /// it fails; one at a time, since the clipboard is the session's.
    #[cfg(windows)]
    mod windows {
        use std::path::PathBuf;
        use std::sync::{Mutex, MutexGuard};

        use windows_sys::Win32::System::DataExchange::EnumClipboardFormats;
        use windows_sys::Win32::System::Ole::{
            CF_BITMAP, CF_DIB, CF_DSPBITMAP, CF_DSPENHMETAFILE, CF_DSPMETAFILEPICT, CF_ENHMETAFILE,
            CF_GDIOBJLAST, CF_METAFILEPICT, CF_OWNERDISPLAY, CF_PALETTE, CF_PRIVATEFIRST,
            CF_UNICODETEXT,
        };

        use super::super::win::{Opened, put, read};
        use super::super::{ClipEffect, dib, files, set_files, set_image, set_text};

        static CLIPBOARD: Mutex<()> = Mutex::new(());

        /// Formats held as handles that are not global memory blocks: they cannot be copied as bytes. The private
        /// and GDI formats (`CF_PRIVATEFIRST` to `CF_GDIOBJLAST`) are handles too.
        const NOT_BYTES: [u16; 8] = [
            CF_BITMAP,
            CF_METAFILEPICT,
            CF_PALETTE,
            CF_ENHMETAFILE,
            CF_OWNERDISPLAY,
            CF_DSPBITMAP,
            CF_DSPMETAFILEPICT,
            CF_DSPENHMETAFILE,
        ];

        /// What the clipboard held before the test, put back when dropped.
        struct Saved {
            formats: Vec<(u32, Vec<u8>)>,
            _one_at_a_time: MutexGuard<'static, ()>,
        }

        impl Saved {
            fn take() -> Self {
                let guard = CLIPBOARD.lock().unwrap_or_else(|e| e.into_inner());
                let _open = Opened::new().expect("the clipboard opens");
                let mut formats = Vec::new();
                let mut format = 0;
                loop {
                    // SAFETY: the clipboard is open on this thread.
                    format = unsafe { EnumClipboardFormats(format) };
                    if format == 0 {
                        break;
                    }
                    let bytes_held = u16::try_from(format).is_ok_and(|f| {
                        !(CF_PRIVATEFIRST..=CF_GDIOBJLAST).contains(&f) && !NOT_BYTES.contains(&f)
                    });
                    if let Some(bytes) = bytes_held.then(|| read(format)).flatten() {
                        formats.push((format, bytes));
                    }
                }
                Self {
                    formats,
                    _one_at_a_time: guard,
                }
            }
        }

        impl Drop for Saved {
            fn drop(&mut self) {
                // Nothing more to do when Windows refuses it: the test's own result is what it reports.
                let _ = put(&self.formats);
            }
        }

        fn clipboard_bytes(format: u16) -> Option<Vec<u8>> {
            let _open = Opened::new().expect("the clipboard opens");
            read(u32::from(format))
        }

        #[test]
        fn text_reads_back() {
            let _saved = Saved::take();
            let text = "Cartella è\tC:\\x";
            assert_eq!(set_text(text), Ok(()));
            let units: Vec<u16> = clipboard_bytes(CF_UNICODETEXT)
                .expect("text on the clipboard")
                .as_chunks::<{ size_of::<u16>() }>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes(*pair))
                .take_while(|&unit| unit != 0)
                .collect();
            assert_eq!(String::from_utf16_lossy(&units), text);
        }

        fn files_read_back(effect: ClipEffect) {
            let _saved = Saved::take();
            let paths = vec![PathBuf::from(r"C:\Foto\è.jpg"), PathBuf::from(r"D:\a b")];
            assert_eq!(set_files(&paths, effect), Ok(()));
            assert_eq!(files(), Some((paths, effect)));
        }

        /// § 6.5 Ctrl+C: the files paste as a copy.
        #[test]
        fn copied_files_read_back_as_a_copy() {
            files_read_back(ClipEffect::Copy);
        }

        /// § 6.5 Ctrl+X: the files paste as a move.
        #[test]
        fn cut_files_read_back_as_cut() {
            files_read_back(ClipEffect::Cut);
        }

        /// Text on the clipboard is not files: Paste has nothing to paste.
        #[test]
        fn text_is_not_files() {
            let _saved = Saved::take();
            assert_eq!(set_text("C:\\not-a-file-list"), Ok(()));
            assert_eq!(files(), None);
        }

        /// § 4.4 Copy as image: the bitmap on the clipboard is the image's DIB.
        #[test]
        fn an_image_reads_back() {
            let _saved = Saved::take();
            let rgba = [10, 20, 30, 255, 40, 50, 60, 255];
            assert!(set_image(&rgba, 2, 1));
            let expected = dib(&rgba, 2, 1).expect("a 2 × 1 image");
            let held = clipboard_bytes(CF_DIB).expect("a bitmap on the clipboard");
            assert_eq!(held.get(..expected.len()), Some(&expected[..]));
        }
    }
}
