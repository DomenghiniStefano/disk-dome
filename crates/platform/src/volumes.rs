//! The volumes of this PC as File Explorer's «This PC» lists them (`docs/screens.md` § 6.16: Windows is the source of
//! the drives, their names, type and space). Structured data only: the interface words it.

use crate::VolumeSpace;

/// What a volume is, as the interface shows it: its icon, and whether it gets a drive tab of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeKind {
    /// An internal drive (a RAM disk counts as one).
    Fixed,
    /// A USB drive, a memory card, a disc.
    Removable,
    /// A mapped network drive.
    Network,
}

/// One volume with a drive letter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Volume {
    pub kind: VolumeKind,
    /// The letter with its colon, «C:».
    pub name: String,
    /// The name This PC gives it, without the letter: the volume's label («Windows»), or Windows' own words for a
    /// drive without one («Local Disk» on an English Windows).
    pub label: String,
    /// Windows' name of its file system, «NTFS», «exFAT».
    pub file_system: String,
    /// `None` when Windows does not tell the space.
    pub space: Option<VolumeSpace>,
    /// Windows runs from it (`%SystemDrive%`).
    pub system: bool,
}

/// The volumes with a drive letter, in the letters' order, with the user's own rights. A drive with nothing in it (an
/// empty card reader or disc drive) or that does not answer (a network drive offline) is left out. Its calls can wait
/// on a slow drive: call it away from the interface's thread.
#[cfg(windows)]
pub fn volumes() -> Vec<Volume> {
    imp::volumes()
}

/// The volumes: none on this platform yet.
#[cfg(not(windows))]
pub fn volumes() -> Vec<Volume> {
    Vec::new()
}

#[cfg(windows)]
mod imp {
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Storage::FileSystem::{
        GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
    };
    use windows_sys::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize,
    };
    use windows_sys::Win32::UI::Shell::{SHFILEINFOW, SHGFI_DISPLAYNAME, SHGetFileInfoW};

    use super::{Volume, VolumeKind};

    // `GetDriveTypeW`'s answers (WinBase.h). Written here because windows-sys keeps them behind a feature
    // (`Win32_System_WindowsProgramming`) that nothing else needs.
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    const DRIVE_REMOTE: u32 = 4;
    const DRIVE_CDROM: u32 = 5;
    const DRIVE_RAMDISK: u32 = 6;
    /// A volume label's and a file system name's buffer: `MAX_PATH + 1`, as `GetVolumeInformationW` asks.
    const NAME_LEN: usize = 261;
    /// The letters a drive can have.
    const LETTERS: u32 = 26;

    /// COM on the calling thread for as long as it lives: `SHGetFileInfoW` asks for it (Microsoft's documentation),
    /// and `volumes` runs on a worker thread that has none. A thread that already has COM keeps it as it was.
    struct Com {
        joined: bool,
    }

    impl Com {
        fn join() -> Self {
            // SAFETY: no reserved pointer; an apartment, as the shell's functions expect.
            let result = unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) };
            // S_OK and S_FALSE both count a join to undo; a thread already in another mode is left alone.
            Self {
                joined: result >= 0,
            }
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            if self.joined {
                // SAFETY: balances the successful `CoInitializeEx` of this thread.
                unsafe { CoUninitialize() };
            }
        }
    }

    pub fn volumes() -> Vec<Volume> {
        let _com = Com::join();
        let system = std::env::var("SystemDrive").unwrap_or_default();
        // SAFETY: no arguments; a bit mask of the letters in use.
        let mask = unsafe { GetLogicalDrives() };
        letters(mask)
            .filter_map(|letter| volume(letter, &system))
            .collect()
    }

    /// The letters set in `GetLogicalDrives`' mask, A first.
    pub(super) fn letters(mask: u32) -> impl Iterator<Item = char> {
        (0..LETTERS)
            .filter(move |bit| mask & (1 << bit) != 0)
            .filter_map(|bit| char::from_u32(u32::from('A') + bit))
    }

    /// The kind of a drive by `GetDriveTypeW`'s answer; `None` for no drive or one Windows does not know.
    pub(super) fn kind(drive_type: u32) -> Option<VolumeKind> {
        match drive_type {
            DRIVE_FIXED | DRIVE_RAMDISK => Some(VolumeKind::Fixed),
            // A disc has no kind of its own in the interface: it comes and goes as a USB drive does.
            DRIVE_REMOVABLE | DRIVE_CDROM => Some(VolumeKind::Removable),
            DRIVE_REMOTE => Some(VolumeKind::Network),
            _ => None,
        }
    }

    /// This PC's name of a drive without its letter: «Windows (C:)» is «Windows». A name without the letter stays
    /// whole; one that is only the letter is no label.
    pub(super) fn label(display_name: &str, name: &str) -> String {
        let label = display_name
            .strip_suffix(&format!(" ({name})"))
            .unwrap_or(display_name);
        if label == name {
            String::new()
        } else {
            label.to_owned()
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// A NUL-terminated UTF-16 buffer as text.
    fn text(buffer: &[u16]) -> String {
        let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..end])
    }

    fn volume(letter: char, system: &str) -> Option<Volume> {
        let name = format!("{letter}:");
        let root = format!("{name}\\");
        let root_wide = wide(&root);
        // SAFETY: `root_wide` is NUL-terminated and outlives the call.
        let kind = kind(unsafe { GetDriveTypeW(root_wide.as_ptr()) })?;
        let mut label_buffer = [0u16; NAME_LEN];
        let mut file_system = [0u16; NAME_LEN];
        // SAFETY: `root_wide` is NUL-terminated; the two buffers are `NAME_LEN` long, as passed; the outputs not
        // wanted are null, which the function accepts.
        let read = unsafe {
            GetVolumeInformationW(
                root_wide.as_ptr(),
                label_buffer.as_mut_ptr(),
                NAME_LEN as u32,
                null_mut(),
                null_mut(),
                null_mut(),
                file_system.as_mut_ptr(),
                NAME_LEN as u32,
            ) != 0
        };
        if !read {
            return None;
        }
        Some(Volume {
            kind,
            label: shell_label(&root_wide, &name).unwrap_or_else(|| text(&label_buffer)),
            file_system: text(&file_system),
            space: crate::volume_space(&root),
            system: name.eq_ignore_ascii_case(system),
            name,
        })
    }

    /// The name File Explorer shows, without the letter; `None` when the shell does not answer.
    fn shell_label(root: &[u16], name: &str) -> Option<String> {
        // SAFETY: plain-old-data structure, zero is a valid value.
        let mut info: SHFILEINFOW = unsafe { std::mem::zeroed() };
        // SAFETY: `root` is NUL-terminated; `info` is the structure of the size passed.
        let answered = unsafe {
            SHGetFileInfoW(
                root.as_ptr(),
                0,
                &mut info,
                size_of::<SHFILEINFOW>() as u32,
                SHGFI_DISPLAYNAME,
            ) != 0
        };
        answered.then(|| label(&text(&info.szDisplayName), name))
    }

    #[cfg(test)]
    mod tests {
        use super::{
            DRIVE_CDROM, DRIVE_FIXED, DRIVE_RAMDISK, DRIVE_REMOTE, DRIVE_REMOVABLE, kind, label,
            letters,
        };
        use crate::volumes::VolumeKind;

        #[test]
        fn a_drive_type_maps_to_its_kind() {
            assert_eq!(kind(DRIVE_FIXED), Some(VolumeKind::Fixed));
            assert_eq!(
                kind(DRIVE_RAMDISK),
                Some(VolumeKind::Fixed),
                "a RAM disk is local"
            );
            assert_eq!(kind(DRIVE_REMOVABLE), Some(VolumeKind::Removable));
            assert_eq!(kind(DRIVE_CDROM), Some(VolumeKind::Removable));
            assert_eq!(kind(DRIVE_REMOTE), Some(VolumeKind::Network));
            assert_eq!(kind(0), None, "unknown");
            assert_eq!(kind(1), None, "no root folder");
        }

        #[test]
        fn the_letters_come_in_order() {
            // A, C, D and Z.
            let mask = 1 | (1 << 2) | (1 << 3) | (1 << 25);
            assert_eq!(letters(mask).collect::<String>(), "ACDZ");
            assert_eq!(letters(0).count(), 0);
        }

        #[test]
        fn this_pc_names_lose_their_letter() {
            assert_eq!(label("Windows (C:)", "C:"), "Windows");
            assert_eq!(label("Disco locale (D:)", "D:"), "Disco locale");
            assert_eq!(
                label("musica (\\\\nas) (Z:)", "Z:"),
                "musica (\\\\nas)",
                "only the last parentheses are the letter"
            );
            assert_eq!(label("E:", "E:"), "", "the letter alone is no label");
            assert_eq!(label("Backup", "F:"), "Backup");
        }
    }
}

#[cfg(test)]
mod tests {
    /// The real call, on this PC: Windows runs from a fixed drive, which has a file system and a size.
    #[test]
    fn the_system_drive_is_listed_on_windows() {
        let volumes = super::volumes();
        if cfg!(windows) {
            let system: Vec<_> = volumes.iter().filter(|volume| volume.system).collect();
            assert_eq!(system.len(), 1, "one system drive in {volumes:?}");
            let system = system[0];
            assert_eq!(system.kind, super::VolumeKind::Fixed);
            assert!(!system.file_system.is_empty(), "{system:?}");
            assert!(
                system.space.is_some_and(|space| space.capacity > 0),
                "{system:?}"
            );
            let names: Vec<&str> = volumes.iter().map(|volume| volume.name.as_str()).collect();
            let mut sorted = names.clone();
            sorted.sort_unstable();
            assert_eq!(names, sorted, "in the letters' order");
        } else {
            assert!(volumes.is_empty());
        }
    }
}
