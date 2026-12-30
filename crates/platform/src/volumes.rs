//! The volumes of this PC as File Explorer's «This PC» lists them (`docs/screens.md` § 6.16: Windows is the source of
//! the drives, their names, type and space), a volume's space and its serial number. Structured data only: the
//! interface words it.

/// A volume's space as Windows reports it (`docs/screens.md` § 4.4: the map's free block, the drive tabs).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VolumeSpace {
    /// The volume's size.
    pub capacity: u64,
    /// Free bytes on the volume: what the map shows as free space.
    pub free: u64,
    /// Free bytes this user may still write: less than `free` under a disk quota, said in the tooltip.
    pub free_to_user: u64,
}

impl VolumeSpace {
    /// A disk quota leaves this user less room than the volume has.
    pub fn quota_limited(&self) -> bool {
        self.free_to_user < self.free
    }
}

/// The space of the volume holding `path` (a drive root, a folder, a `\\server\share\`), with the user's own
/// rights. `None` when Windows cannot answer (no such path, no access).
#[cfg(windows)]
pub fn volume_space(path: &str) -> Option<VolumeSpace> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let wide = crate::wide::wide(path);
    let (mut free_to_user, mut capacity, mut free) = (0u64, 0u64, 0u64);
    // SAFETY: `wide` is NUL-terminated and outlives the call; the three outputs are local `u64`s.
    let ok =
        unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free_to_user, &mut capacity, &mut free) };
    (ok != 0).then_some(VolumeSpace {
        capacity,
        free,
        free_to_user,
    })
}

/// A volume's space: not implemented on this platform yet.
#[cfg(not(windows))]
pub fn volume_space(_path: &str) -> Option<VolumeSpace> {
    None
}

/// The serial number of the volume whose root is `root` («C:\», «\\server\share\»), with the user's own rights;
/// `None` when Windows cannot answer.
#[cfg(windows)]
pub fn volume_serial(root: &str) -> Option<u32> {
    imp::information(&crate::wide::wide(root)).map(|information| information.serial)
}

/// A volume's serial number: not implemented on this platform yet.
#[cfg(not(windows))]
pub fn volume_serial(_root: &str) -> Option<u32> {
    None
}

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
    use std::ptr::null_mut;

    use windows_sys::Win32::Storage::FileSystem::{
        GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
    };
    use windows_sys::Win32::UI::Shell::{SHFILEINFOW, SHGFI_DISPLAYNAME, SHGetFileInfoW};

    use super::{Volume, VolumeKind};
    use crate::com::Com;
    use crate::wide::{NAME_LEN, from_wide_nul, wide};

    // `GetDriveTypeW`'s answers (WinBase.h). Written here because windows-sys keeps them behind a feature
    // (`Win32_System_WindowsProgramming`) that nothing else needs.
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    const DRIVE_REMOTE: u32 = 4;
    const DRIVE_CDROM: u32 = 5;
    const DRIVE_RAMDISK: u32 = 6;
    /// The letters a drive can have.
    const LETTERS: u32 = 26;

    pub fn volumes() -> Vec<Volume> {
        // `SHGetFileInfoW` asks for COM (Microsoft's documentation), and `volumes` runs on a worker thread.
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

    fn volume(letter: char, system: &str) -> Option<Volume> {
        let name = format!("{letter}:");
        let root = format!("{name}\\");
        let root_wide = wide(&root);
        // SAFETY: `root_wide` is NUL-terminated and outlives the call.
        let kind = kind(unsafe { GetDriveTypeW(root_wide.as_ptr()) })?;
        let information = information(&root_wide)?;
        Some(Volume {
            kind,
            label: shell_label(&root_wide, &name).unwrap_or(information.label),
            file_system: information.file_system,
            space: super::volume_space(&root),
            system: name.eq_ignore_ascii_case(system),
            name,
        })
    }

    /// What `GetVolumeInformationW` tells of a volume.
    pub(super) struct Information {
        label: String,
        file_system: String,
        pub(super) serial: u32,
    }

    /// The label, file system and serial of the volume whose root is `root` (NUL-terminated), with the user's own
    /// rights; `None` when Windows cannot answer.
    pub(super) fn information(root: &[u16]) -> Option<Information> {
        let mut label = [0u16; NAME_LEN];
        let mut file_system = [0u16; NAME_LEN];
        let mut serial = 0u32;
        // SAFETY: `root` is NUL-terminated; the two buffers are `NAME_LEN` long, as passed; `serial` is a local `u32`;
        // the outputs not wanted are null, which the function accepts.
        let read = unsafe {
            GetVolumeInformationW(
                root.as_ptr(),
                label.as_mut_ptr(),
                NAME_LEN as u32,
                &mut serial,
                null_mut(),
                null_mut(),
                file_system.as_mut_ptr(),
                NAME_LEN as u32,
            ) != 0
        };
        read.then(|| Information {
            label: from_wide_nul(&label),
            file_system: from_wide_nul(&file_system),
            serial,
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
        answered.then(|| label(&from_wide_nul(&info.szDisplayName), name))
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
    #[test]
    fn volume_space_is_consistent_on_windows() {
        let here = std::env::current_dir().expect("a working directory");
        let space = super::volume_space(&here.to_string_lossy());
        if cfg!(windows) {
            let s = space.expect("available on Windows");
            assert!(s.capacity > 0, "a volume has a size");
            assert!(s.free <= s.capacity, "free within the capacity: {s:?}");
            assert!(
                s.free_to_user <= s.free,
                "the user's share within the free space: {s:?}"
            );
        }
        let missing = here.join("no-such-folder-for-diskdome");
        assert!(
            super::volume_space(&missing.to_string_lossy()).is_none(),
            "no answer for a missing folder"
        );
    }

    #[test]
    fn a_quota_shows_as_less_room_for_the_user() {
        let open = super::VolumeSpace {
            capacity: 100,
            free: 40,
            free_to_user: 40,
        };
        let quota = super::VolumeSpace {
            free_to_user: 10,
            ..open
        };
        assert!(!open.quota_limited());
        assert!(quota.quota_limited());
    }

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
