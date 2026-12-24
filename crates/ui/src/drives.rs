//! The answers DiskDome's drive components cannot compute in Slint (`ui/components/drive.slint`,
//! `crates/ui/ui/components/drive-tabs.slint`, `crates/ui/ui/components/drive-picker.slint`): the DrivePicker's menu
//! and what its entries stand for, the tabs' «⋯» menu, and where the current tab goes when one closes. Pure functions
//! over the plain `Drive` rows; `install` wires them on a window.

use slint::{ComponentHandle, Image, Model, ModelRc, SharedString, VecModel};

use crate::drive_fit;

use crate::generated::{
    Drive, DriveKind, DriveMenuTexts, DriveNav, DrivePick, DrivePickKind, MenuEntry, MenuEntryKind,
};

/// The ids of the picker's entries: a drive's and a recent path's carry their place after the prefix.
const DRIVE_ID: &str = "drive:";
const RECENT_ID: &str = "recent:";
const CHOOSE_FOLDER_ID: &str = "choose-folder";
const NETWORK_PATH_ID: &str = "network-path";
/// Between the parts of a hint («NTFS · fast»), as the interface writes them everywhere.
const DOT: &str = " · ";

/// Wires the window's `DriveNav` global: call it once per window that shows the drive components.
pub fn install<'a, T>(window: &'a T)
where
    T: ComponentHandle,
    DriveNav<'a>: slint::Global<'a, T>,
{
    let nav = window.global::<DriveNav>();
    nav.on_picker_entries(|drives, recent, texts| {
        model(picker_entries(&rows(&drives), &rows(&recent), &texts))
    });
    nav.on_pick(|id| pick(&id));
    nav.on_tab_entries(|tabs, current, texts| model(tab_entries(&rows(&tabs), current, &texts)));
    nav.on_slots(drive_fit::slots);
    nav.on_room(|sizes, gap, more| drive_fit::room(&drive_fit::tracked(&sizes), gap, more));
    nav.on_fit(|sizes, room, current, gap, more| {
        drive_fit::fit(&drive_fit::tracked(&sizes), room, current, gap, more)
    });
    // Last: the bindings that read an answer before it was wired read it again now.
    nav.set_wired(true);
}

fn rows(model: &ModelRc<Drive>) -> Vec<Drive> {
    model.iter().collect()
}

fn model(entries: Vec<MenuEntry>) -> ModelRc<MenuEntry> {
    ModelRc::new(VecModel::from(entries))
}

/// The name as This PC writes it, «Windows (C:)»; a folder or a network path by its name. The same rule as
/// `DriveLook.title` in Slint, which words the tabs and cards.
pub fn title(drive: &Drive) -> String {
    if drive.label.is_empty() {
        drive.name.to_string()
    } else {
        format!("{} ({})", drive.label, drive.name)
    }
}

fn icon(kind: DriveKind, texts: &DriveMenuTexts) -> Image {
    match kind {
        DriveKind::Fixed => texts.fixed_icon.clone(),
        DriveKind::Removable => texts.removable_icon.clone(),
        DriveKind::Network => texts.network_icon.clone(),
        DriveKind::Folder => texts.folder_icon.clone(),
    }
}

/// «NTFS · fast» for a drive whose index can be read, else its file system alone.
fn drive_hint(drive: &Drive, texts: &DriveMenuTexts) -> SharedString {
    if drive.fast {
        format!("{}{DOT}{}", drive.file_system, texts.fast).into()
    } else {
        drive.file_system.clone()
    }
}

fn item(id: String, label: SharedString, icon: Image) -> MenuEntry {
    MenuEntry {
        id: id.into(),
        kind: MenuEntryKind::Item,
        label,
        icon,
        ..Default::default()
    }
}

/// The DrivePicker's menu (`crates/ui/ui/components/drive-picker.slint`): the drives that have no tab with their usage
/// bar, file system and fast scan; a separator and «Recent» with the recent folders and network paths, their path as
/// hint; a separator, «Choose a folder…» and «Network path…». The menu hides a separator that would lead.
pub fn picker_entries(
    drives: &[Drive],
    recent: &[Drive],
    texts: &DriveMenuTexts,
) -> Vec<MenuEntry> {
    let mut entries: Vec<MenuEntry> = drives
        .iter()
        .enumerate()
        .map(|(index, drive)| MenuEntry {
            hint: drive_hint(drive, texts),
            meter: drive.used,
            meter_max: drive.total,
            ..item(
                format!("{DRIVE_ID}{index}"),
                title(drive).into(),
                icon(drive.kind, texts),
            )
        })
        .collect();
    if !recent.is_empty() {
        entries.push(separator());
        entries.push(MenuEntry {
            kind: MenuEntryKind::Section,
            label: texts.recent.clone(),
            ..Default::default()
        });
        entries.extend(recent.iter().enumerate().map(|(index, path)| MenuEntry {
            hint: path.path.clone(),
            ..item(
                format!("{RECENT_ID}{index}"),
                title(path).into(),
                icon(path.kind, texts),
            )
        }));
    }
    entries.push(separator());
    entries.push(item(
        CHOOSE_FOLDER_ID.to_owned(),
        texts.choose_folder.clone(),
        texts.choose_folder_icon.clone(),
    ));
    entries.push(item(
        NETWORK_PATH_ID.to_owned(),
        texts.network_path.clone(),
        texts.network_icon.clone(),
    ));
    entries
}

fn separator() -> MenuEntry {
    MenuEntry {
        kind: MenuEntryKind::Separator,
        ..Default::default()
    }
}

/// What the picker entry with `id` stands for; `none` for an id it never gave.
pub fn pick(id: &str) -> DrivePick {
    let place = |prefix: &str| {
        id.strip_prefix(prefix)
            .and_then(|index| index.parse::<i32>().ok())
    };
    let (kind, index) = if let Some(index) = place(DRIVE_ID) {
        (DrivePickKind::Drive, index)
    } else if let Some(index) = place(RECENT_ID) {
        (DrivePickKind::Recent, index)
    } else if id == CHOOSE_FOLDER_ID {
        (DrivePickKind::ChooseFolder, -1)
    } else if id == NETWORK_PATH_ID {
        (DrivePickKind::NetworkPath, -1)
    } else {
        (DrivePickKind::None, -1)
    };
    DrivePick { kind, index }
}

/// The tabs' «⋯» menu (`crates/ui/ui/components/drive-tabs.slint`): Start, then every tab as a radio item named as its
/// tooltip names it, the current one checked; the id is the tab's place in the bar (Start is 0).
pub fn tab_entries(tabs: &[Drive], current: i32, texts: &DriveMenuTexts) -> Vec<MenuEntry> {
    let names = std::iter::once(texts.start.to_string()).chain(tabs.iter().map(title));
    names
        .enumerate()
        .map(|(index, label)| MenuEntry {
            id: index.to_string().into(),
            kind: MenuEntryKind::Radio,
            label: label.into(),
            checked: i32::try_from(index).is_ok_and(|index| index == current),
            ..Default::default()
        })
        .collect()
}

/// The current tab once the tab at `closed` has gone from a bar of `count` tabs (Start included, so both are places
/// in the bar): the tab after the closed one takes its place, or the one before it when it was the last, as Windows'
/// tab bars do; a tab before the current one shifts it back by one.
pub fn after_close(current: i32, closed: i32, count: i32) -> i32 {
    let last = (count - 2).max(0);
    if closed < current {
        current - 1
    } else if closed == current {
        current.min(last)
    } else {
        current
    }
}

#[cfg(test)]
mod tests {
    use super::{after_close, pick, picker_entries, tab_entries, title};
    use crate::generated::{
        Drive, DriveKind, DriveMenuTexts, DrivePickKind, MenuEntry, MenuEntryKind,
    };

    fn texts() -> DriveMenuTexts {
        DriveMenuTexts {
            start: "Start".into(),
            recent: "Recent".into(),
            choose_folder: "Choose a folder…".into(),
            network_path: "Network path…".into(),
            fast: "fast".into(),
            ..Default::default()
        }
    }

    fn drive(name: &str, label: &str) -> Drive {
        Drive {
            kind: DriveKind::Fixed,
            name: name.into(),
            label: label.into(),
            file_system: "NTFS".into(),
            ..Default::default()
        }
    }

    fn labels(entries: &[MenuEntry]) -> Vec<String> {
        entries
            .iter()
            .map(|entry| entry.label.to_string())
            .collect()
    }

    #[test]
    fn a_drive_is_named_as_this_pc_names_it() {
        assert_eq!(title(&drive("C:", "Windows")), "Windows (C:)");
        assert_eq!(title(&drive("emu-dome", "")), "emu-dome");
    }

    #[test]
    fn the_picker_lists_drives_then_recent_then_the_two_ways() {
        let network = Drive {
            kind: DriveKind::Network,
            fast: false,
            used: 820.0,
            total: 1000.0,
            ..drive("Z:", "Photos")
        };
        let fast = Drive {
            fast: true,
            ..drive("D:", "Data")
        };
        let recent = Drive {
            kind: DriveKind::Folder,
            path: "D:\\Projects\\emu-dome".into(),
            ..drive("emu-dome", "")
        };
        let entries = picker_entries(&[network, fast], &[recent], &texts());
        assert_eq!(
            labels(&entries),
            [
                "Photos (Z:)",
                "Data (D:)",
                "",
                "Recent",
                "emu-dome",
                "",
                "Choose a folder…",
                "Network path…"
            ]
        );
        assert_eq!(
            entries[0].hint, "NTFS",
            "no fast scan, the file system alone"
        );
        assert_eq!(entries[1].hint, "NTFS · fast");
        assert_eq!(
            (entries[0].meter, entries[0].meter_max),
            (820.0, 1000.0),
            "a drive's row carries its usage bar"
        );
        assert_eq!(entries[3].kind, MenuEntryKind::Section);
        assert_eq!(
            entries[4].hint, "D:\\Projects\\emu-dome",
            "a recent path says where it is"
        );
        assert_eq!(entries[4].meter_max, 0.0, "a folder has no usage bar");
        let picks: Vec<(DrivePickKind, i32)> = entries
            .iter()
            .map(|entry| {
                let picked = pick(&entry.id);
                (picked.kind, picked.index)
            })
            .collect();
        assert_eq!(picks[0], (DrivePickKind::Drive, 0));
        assert_eq!(picks[1], (DrivePickKind::Drive, 1));
        assert_eq!(picks[4], (DrivePickKind::Recent, 0));
        assert_eq!(picks[6], (DrivePickKind::ChooseFolder, -1));
        assert_eq!(picks[7], (DrivePickKind::NetworkPath, -1));
        assert_eq!(
            picks[2].0,
            DrivePickKind::None,
            "a separator stands for nothing"
        );
    }

    #[test]
    fn without_drives_or_recent_the_picker_keeps_the_two_ways() {
        let entries = picker_entries(&[], &[], &texts());
        assert_eq!(labels(&entries), ["", "Choose a folder…", "Network path…"]);
        assert_eq!(
            entries[0].kind,
            MenuEntryKind::Separator,
            "a leading separator, hidden by the menu"
        );
    }

    #[test]
    fn the_tabs_menu_starts_with_start_and_checks_the_current_tab() {
        let entries = tab_entries(&[drive("C:", "Windows"), drive("D:", "Data")], 2, &texts());
        assert_eq!(labels(&entries), ["Start", "Windows (C:)", "Data (D:)"]);
        let checked: Vec<bool> = entries.iter().map(|entry| entry.checked).collect();
        assert_eq!(checked, [false, false, true]);
        assert!(
            entries
                .iter()
                .all(|entry| entry.kind == MenuEntryKind::Radio)
        );
        assert_eq!(entries[2].id, "2", "the id is the tab's place in the bar");
    }

    #[test]
    fn closing_a_tab_moves_the_current_one_as_windows_does() {
        // Start, C:, D:, folder (3), network (4): five tabs.
        assert_eq!(
            after_close(3, 3, 5),
            3,
            "the next tab takes the closed one's place"
        );
        assert_eq!(
            after_close(4, 4, 5),
            3,
            "the last one closed: the one before it"
        );
        assert_eq!(
            after_close(4, 3, 5),
            3,
            "a tab before the current one shifts it back"
        );
        assert_eq!(
            after_close(1, 3, 5),
            1,
            "a tab after the current one changes nothing"
        );
        assert_eq!(
            after_close(1, 1, 2),
            0,
            "the only tab after Start closed: Start"
        );
    }
}
