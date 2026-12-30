//! The answers DiskDome's drive components cannot compute in Slint (`ui/components/drive.slint`,
//! `crates/ui/ui/components/drive-tabs.slint`, `crates/ui/ui/components/drive-picker.slint`): the DrivePicker's menu
//! and what its entries stand for, the tabs' «⋯» menu, and where the current tab goes when one closes; a drive's name,
//! written here once for these menus and for Slint (`DriveLook.title`); and the plain `Drive` rows themselves: a volume
//! of this PC as a row, a tab opened, closed or moved. Pure functions over the rows; `install` wires them on a window.
//! On the main window, a folder or a network path opens in a closable tab of its own and joins the recent ones
//! (`open_folder`, `open_network`, `show_recent`, § 6.16, § 6.17).
//! The main window (`main_window.rs`) and the Kit's fake PC (`kit_drives.rs`) both build on them.

use std::path::Path;

use diskdome_platform::volumes::{Volume, VolumeKind};
use dome_ui::model::tracked;
use slint::{ComponentHandle, Image, Model, ModelRc, SharedString};

use crate::table_cells::size_text;
use crate::{design_system, drive_fit, model, settings, to_int};

use crate::generated::{
    Drive, DriveKind, DriveLook, DriveMenuTexts, DriveNav, DrivePick, DrivePickKind,
    DriveScanState, DrivesApi, MainWindow, MenuEntry, MenuEntryKind, TabItem,
};

/// The file system whose index DiskDome reads (the fast scan, § 6.7).
const INDEX_FILE_SYSTEM: &str = "NTFS";

/// The ids of the picker's entries: a drive's and a recent path's carry their place after the prefix.
const DRIVE_ID: &str = "drive:";
const RECENT_ID: &str = "recent:";
const CHOOSE_FOLDER_ID: &str = "choose-folder";
const NETWORK_PATH_ID: &str = "network-path";

/// Wires the window's `DriveNav` global: call it once per window that shows the drive components.
pub fn install<T>(window: &T)
where
    T: ComponentHandle + 'static,
    for<'a> DriveNav<'a>: slint::Global<'a, T>,
    for<'a> DriveLook<'a>: slint::Global<'a, T>,
{
    let nav = window.global::<DriveNav>();
    let weak = window.as_weak();
    nav.on_picker_entries(move |drives, recent, texts| {
        // The icons are Slint's assets: each entry takes its drive's from `DriveLook.icon`.
        let icon = |kind| {
            weak.upgrade()
                .map(|window| window.global::<DriveLook>().invoke_icon(kind))
                .unwrap_or_default()
        };
        model(picker_entries(&rows(&drives), &rows(&recent), &texts, icon))
    });
    nav.on_pick(|id| pick(&id));
    nav.on_title(|drive| title(&drive).into());
    nav.on_tab_entries(|tabs, current, texts| model(tab_entries(&rows(&tabs), current, &texts)));
    nav.on_slots(drive_fit::slots);
    nav.on_room(|sizes, gap, more| drive_fit::room(&tracked(&sizes), gap, more));
    nav.on_fit(|sizes, room, current, gap, more| {
        drive_fit::fit(&tracked(&sizes), room, current, gap, more)
    });
    nav.on_drop_index(|fit, from, centre| {
        drive_fit::drop_index(&fit.places.iter().collect::<Vec<_>>(), from, centre)
    });
    // The tabs' keys are the app's list's (§ 6.2), in the Kit and the test windows too.
    nav.on_tab_command(|text, ctrl, alt, shift, meta| {
        crate::commands::tab_key(&text, ctrl, alt, shift, meta)
    });
    // Last: the bindings that read an answer before it was wired read it again now.
    nav.set_wired(true);
}

/// The rows of a drives model, to change and give back with `crate::model`.
pub fn rows(model: &ModelRc<Drive>) -> Vec<Drive> {
    model.iter().collect()
}

/// A place in `items` (a picker's drives, Start's cards) as an index, if it is one.
pub fn item_at(items: &[Drive], index: i32) -> Option<usize> {
    usize::try_from(index).ok().filter(|&at| at < items.len())
}

/// A tab's place in the bar (Start is 0) as an index into the tabs, if it is one.
pub fn tab_at(tabs: &[Drive], index: i32) -> Option<usize> {
    item_at(tabs, index - 1)
}

/// A volume of this PC as a row (§ 6.16: Windows' name, type and space), not scanned yet: the space as
/// `size_text` writes it, and the fast scan for NTFS on a local drive.
pub fn from_volume(volume: &Volume) -> Drive {
    let space = volume.space.unwrap_or_default();
    let used = space.capacity.saturating_sub(space.free);
    let text = |bytes: u64| -> SharedString {
        if space.capacity > 0 {
            size_text(bytes as f64).into()
        } else {
            SharedString::new()
        }
    };
    let kind = match volume.kind {
        VolumeKind::Fixed => DriveKind::Fixed,
        VolumeKind::Removable => DriveKind::Removable,
        VolumeKind::Network => DriveKind::Network,
    };
    Drive {
        kind,
        name: volume.name.as_str().into(),
        label: volume.label.as_str().into(),
        path: format!("{}{}", volume.name, std::path::MAIN_SEPARATOR).into(),
        file_system: volume.file_system.as_str().into(),
        fast: volume.file_system == INDEX_FILE_SYSTEM && kind != DriveKind::Network,
        used: used as f32,
        total: space.capacity as f32,
        used_text: text(used),
        total_text: text(space.capacity),
        state: DriveScanState::NotScanned,
        system: volume.system,
        ..Default::default()
    }
}

/// Opens `drive` in a new tab after the others: the new tab's place, to make it the current one.
pub fn open_tab(tabs: &mut Vec<Drive>, drive: Drive) -> i32 {
    tabs.push(drive);
    to_int(tabs.len())
}

/// Moves the «+» menu's drive at `from` (a place in `picker`, which the caller checked) into a tab of its own after the
/// others, closable as a drive opened from there is (§ 2.1): the new tab's place, for the caller to make current or not.
pub fn open_picked(tabs: &mut Vec<Drive>, picker: &mut Vec<Drive>, from: usize) -> i32 {
    let drive = Drive {
        closable: true,
        ..picker.remove(from)
    };
    open_tab(tabs, drive)
}

/// How many recent folders, and how many recent network paths, the settings keep: as many as § 6.5's recent
/// destinations, a glance in the «+» menu.
pub const RECENT: usize = 5;

/// What opens a network path: two backslashes, then the server (`\\server\share`).
const NETWORK_PREFIX: &str = r"\\";

/// Opens `path`, a folder or a network path (`\\server\share\…`), in a closable tab of its own and scans it at once: its
/// folders are walked, never its drive's index, and no summary is saved (§ 6.16, § 6.17, § 4.8). A path that already has
/// a tab (a drive's root too) has that tab chosen instead, scanned as it was; a drive's root in the «+» menu opens that
/// drive's own tab, as the menu does, never a folder tab. The path joins the recent folders or network paths. The tab's
/// place in the bar, now the current one.
pub fn open_folder(window: &MainWindow, path: &Path) -> i32 {
    let api = window.global::<DrivesApi>();
    let mut tabs = rows(&api.get_tabs());
    let text = path.display().to_string();
    let mut picker = rows(&api.get_picker_drives());
    if let Some(from) = picker
        .iter()
        .position(|drive| same_path(&drive.path, &text))
    {
        let place = open_picked(&mut tabs, &mut picker, from);
        api.set_picker_drives(model(picker));
        api.set_tabs(model(tabs));
        api.set_current_index(place);
        return place;
    }
    if let Some(at) = tabs.iter().position(|tab| same_path(&tab.path, &text)) {
        // A drive's root chosen as a folder is the drive, not a recent folder. The tab's own spelling, so the list
        // keeps the path once.
        if opened_path(&tabs[at]) {
            remember(window, &tabs[at].path);
        }
        let place = to_int(at + 1);
        api.set_current_index(place);
        return place;
    }
    let drive = path_row(&text, &tabs);
    let place = open_tab(&mut tabs, drive.clone());
    api.set_tabs(model(tabs));
    // Current before the scan starts, so its progress shows in the tab.
    api.set_current_index(place);
    api.invoke_scan_requested(drive);
    remember(window, &text);
    place
}

/// Opens the network path `path` (`\\server\share`) as [`open_folder`] does, once the dialog found it answers.
pub fn open_network(window: &MainWindow, path: &str) {
    open_folder(window, Path::new(path));
}

/// Whether `drive` is a path the user opened (a folder or a network path), not a drive of this PC: closing its tab
/// forgets it, where a drive's goes back to the «+» menu.
pub fn opened_path(drive: &Drive) -> bool {
    drive.kind == DriveKind::Folder || is_network(&drive.path)
}

/// Shows the recent folders, then the recent network paths, as the settings keep them, without those that have a tab
/// (`DrivesApi.recent`: the «+» menu's «Recent» and Start).
pub fn show_recent(window: &MainWindow) {
    let saved = settings::current(window);
    let api = window.global::<DrivesApi>();
    let tabs = rows(&api.get_tabs());
    let recent: Vec<Drive> = saved
        .recent_folders
        .iter()
        .chain(&saved.recent_network)
        .filter(|path| !tabs.iter().any(|tab| same_path(&tab.path, path)))
        .map(|path| path_row(path, &[]))
        .collect();
    api.set_recent(model(recent));
}

/// The path of `DrivesApi.recent`'s row at `index` opened in its tab ([`open_folder`]); nothing past the list.
pub fn open_recent(window: &MainWindow, index: i32) {
    let recent = rows(&window.global::<DrivesApi>().get_recent());
    if let Some(at) = item_at(&recent, index) {
        open_folder(window, Path::new(recent[at].path.as_str()));
    }
}

/// `path` first among its recent list, the network paths' or the folders', and the lists shown again.
fn remember(window: &MainWindow, path: &str) {
    settings::update(window, |saved| {
        let list = if is_network(path) {
            &mut saved.recent_network
        } else {
            &mut saved.recent_folders
        };
        settings::push_recent(list, path, RECENT, same_path);
    });
    show_recent(window);
}

/// A folder or a network path as a tab's row, not scanned yet: named by its last folder («emu-dome», «foto»), or by
/// its whole path when that name is already a tab's or the path is a drive's root, so every tab keeps a name of its
/// own (the scans know a tab by it) and none is taken for a drive's letter.
fn path_row(path: &str, tabs: &[Drive]) -> Drive {
    let last = path.rsplit(['\\', '/']).find(|part| !part.is_empty());
    let name = last
        .filter(|name| !name.ends_with(':') && !tabs.iter().any(|tab| tab.name == *name))
        .unwrap_or(path);
    Drive {
        kind: if is_network(path) {
            DriveKind::Network
        } else {
            DriveKind::Folder
        },
        name: name.into(),
        path: path.into(),
        state: DriveScanState::NotScanned,
        closable: true,
        ..Default::default()
    }
}

/// Whether `path` is a network path (`\\server\share`), not a drive's.
fn is_network(path: &str) -> bool {
    path.starts_with(NETWORK_PREFIX)
}

/// Whether two paths name the same place as Windows reads them: letters' case and a closing backslash aside.
pub(crate) fn same_path(a: &str, b: &str) -> bool {
    let trimmed = |path: &str| path.trim_end_matches(['\\', '/']).to_owned();
    !a.is_empty() && trimmed(a).eq_ignore_ascii_case(&trimmed(b))
}

/// Closes the tab at `index` (a place in the bar, Start is 0) of the bar whose current tab is `current`: the drive it
/// held and the current tab after it (`after_close`); nothing for Start, a drive's tab (only a folder's or a network
/// drive's closes, § 2.1) or a place past the tabs.
pub fn close_tab(tabs: &mut Vec<Drive>, current: i32, index: i32) -> Option<(Drive, i32)> {
    let at = tab_at(tabs, index).filter(|&at| tabs[at].closable)?;
    let count = to_int(tabs.len() + 1);
    Some((tabs.remove(at), after_close(current, index, count)))
}

/// How many closed tabs Ctrl+Shift+T can reopen (§ 6.2): as many actions as Undo keeps (§ 6.13).
pub const CLOSED_KEPT: usize = 10;

/// `tab` kept on top of the tabs `closed`, for Ctrl+Shift+T to reopen the last first; past `CLOSED_KEPT` the oldest
/// goes.
pub fn keep_closed<T>(closed: &mut Vec<T>, tab: T) {
    closed.push(tab);
    let over = closed.len().saturating_sub(CLOSED_KEPT);
    closed.drain(..over);
}

/// Moves the tab at `from` to `to` (places in the bar, Start is 0 and never moves), the others closing up behind it:
/// whether it moved.
pub fn move_tab(tabs: &mut Vec<Drive>, from: i32, to: i32) -> bool {
    let (Some(from), Some(to)) = (tab_at(tabs, from), tab_at(tabs, to)) else {
        return false;
    };
    let drive = tabs.remove(from);
    tabs.insert(to, drive);
    from != to
}

/// The name as This PC writes it, «Windows (C:)»; a folder or a network path by its name. The tabs and cards show it
/// through `DriveNav.title`.
pub fn title(drive: &Drive) -> String {
    if drive.label.is_empty() {
        drive.name.to_string()
    } else {
        format!("{} ({})", drive.label, drive.name)
    }
}

/// «NTFS · fast» for a drive whose index can be read, else its file system alone.
fn drive_hint(drive: &Drive, texts: &DriveMenuTexts) -> SharedString {
    if drive.fast {
        format!("{}{}{}", drive.file_system, texts.dot, texts.fast).into()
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
/// hint; a separator, «Choose a folder…» and «Network path…». The menu hides a separator that would lead. `icon` is a
/// drive kind's icon (`DriveLook.icon`).
pub fn picker_entries(
    drives: &[Drive],
    recent: &[Drive],
    texts: &DriveMenuTexts,
    icon: impl Fn(DriveKind) -> Image,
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
                icon(drive.kind),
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
                icon(path.kind),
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
        icon(DriveKind::Network),
    ));
    entries
}

pub(crate) fn separator() -> MenuEntry {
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

/// The tabs' «⋯» menu (`crates/ui/ui/components/drive-tabs.slint`): Start, then every tab named as its tooltip names
/// it, as Dome UI's tabs build theirs (one radio item per tab, the current one checked, the id its place in the bar).
pub fn tab_entries(tabs: &[Drive], current: i32, texts: &DriveMenuTexts) -> Vec<MenuEntry> {
    let names = std::iter::once(texts.start.to_string()).chain(tabs.iter().map(title));
    let items = names.map(|text| TabItem {
        text: text.into(),
        ..Default::default()
    });
    design_system::tab_menu_entries(items, current)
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
    use diskdome_platform::volumes::VolumeSpace;
    use diskdome_platform::volumes::{Volume, VolumeKind};

    use slint::{Image, SharedPixelBuffer};

    use super::{
        CLOSED_KEPT, after_close, close_tab, from_volume, keep_closed, move_tab, open_picked,
        open_tab, path_row, pick, picker_entries, same_path, tab_entries, title,
    };
    use crate::generated::{
        Drive, DriveKind, DriveMenuTexts, DrivePickKind, DriveScanState, MenuEntry, MenuEntryKind,
    };
    use crate::table_cells;

    /// `table_cells::GIB` as a volume's `u64` bytes.
    const GIB: u64 = table_cells::GIB as u64;

    /// A kind's stand-in for `DriveLook.icon`, told apart by its width.
    fn icon(kind: DriveKind) -> Image {
        let width = match kind {
            DriveKind::Fixed => 1,
            DriveKind::Removable => 2,
            DriveKind::Network => 3,
            DriveKind::Folder => 4,
        };
        Image::from_rgba8(SharedPixelBuffer::new(width, 1))
    }

    fn volume(kind: VolumeKind, file_system: &str) -> Volume {
        Volume {
            kind,
            name: "C:".to_owned(),
            label: "Windows".to_owned(),
            file_system: file_system.to_owned(),
            space: Some(VolumeSpace {
                capacity: 953 * GIB,
                free: 283 * GIB,
                free_to_user: 283 * GIB,
            }),
            system: true,
        }
    }

    #[test]
    fn a_volume_becomes_a_drive_not_scanned_yet() {
        let drive = from_volume(&volume(VolumeKind::Fixed, "NTFS"));
        assert_eq!(drive.kind, DriveKind::Fixed);
        assert_eq!(title(&drive), "Windows (C:)");
        assert_eq!(drive.path, format!("C:{}", std::path::MAIN_SEPARATOR));
        assert_eq!(drive.state, DriveScanState::NotScanned);
        assert!(drive.fast, "a local NTFS drive's index can be read");
        assert_eq!(
            (drive.used_text.as_str(), drive.total_text.as_str()),
            ("670 GB", "953 GB")
        );
        assert_eq!(drive.used / drive.total, 670.0 / 953.0, "the bar's share");
        assert!(!drive.closable, "a drive's tab never closes");
        assert!(!from_volume(&volume(VolumeKind::Fixed, "exFAT")).fast);
        let network = from_volume(&volume(VolumeKind::Network, "NTFS"));
        assert_eq!(network.kind, DriveKind::Network);
        assert!(!network.fast, "a network drive is read folder by folder");
        let removable = from_volume(&volume(VolumeKind::Removable, "NTFS"));
        assert_eq!(removable.kind, DriveKind::Removable);
        let unknown = from_volume(&Volume {
            space: None,
            ..volume(VolumeKind::Removable, "FAT32")
        });
        assert_eq!(
            (unknown.used_text.as_str(), unknown.total, unknown.used),
            ("", 0.0, 0.0),
            "no space known: no numbers and no bar"
        );
    }

    #[test]
    fn a_drive_of_the_picker_leaves_it_for_a_closable_tab_after_the_others() {
        let mut tabs = vec![drive("C:", "Windows")];
        let mut picker = vec![drive("Y:", "backup"), drive("Z:", "foto")];
        assert_eq!(
            open_picked(&mut tabs, &mut picker, 1),
            2,
            "the new tab's place"
        );
        assert_eq!(tabs[1].name, "Z:");
        assert!(tabs[1].closable, "a drive opened from «+» closes");
        assert_eq!(picker.len(), 1);
        assert_eq!(picker[0].name, "Y:");
    }

    #[test]
    fn a_tab_opens_last_and_closes_as_windows_does() {
        let mut tabs = vec![drive("C:", "Windows"), drive("D:", "Data")];
        let network = Drive {
            closable: true,
            ..drive("Z:", "foto")
        };
        assert_eq!(open_tab(&mut tabs, network), 3, "the new tab's place");
        let (closed, current) = close_tab(&mut tabs, 3, 3).expect("a tab");
        assert_eq!(closed.name, "Z:");
        assert_eq!(current, 2, "the last one closed: the one before it");
        assert_eq!(tabs.len(), 2);
        assert!(close_tab(&mut tabs, 1, 0).is_none(), "Start never closes");
        assert!(
            close_tab(&mut tabs, 1, 1).is_none(),
            "a drive's tab never closes"
        );
        assert!(close_tab(&mut tabs, 1, 3).is_none(), "no tab there");
        assert_eq!(tabs.len(), 2);
    }

    /// § 6.2: the closed tabs are kept last on top, at most `CLOSED_KEPT`, the oldest going first.
    #[test]
    fn the_closed_tabs_keep_the_last_ones_newest_on_top() {
        let mut closed = Vec::new();
        for tab in 0..=CLOSED_KEPT {
            keep_closed(&mut closed, tab);
        }
        assert_eq!(closed.len(), CLOSED_KEPT);
        assert_eq!(closed.first(), Some(&1), "the oldest went");
        assert_eq!(closed.last(), Some(&CLOSED_KEPT), "the last closed on top");
    }

    #[test]
    fn a_tab_moves_and_the_others_close_up_behind_it() {
        let names = |tabs: &[Drive]| -> Vec<String> {
            tabs.iter().map(|tab| tab.name.to_string()).collect()
        };
        let mut tabs = vec![drive("C:", ""), drive("D:", ""), drive("E:", "")];
        assert!(move_tab(&mut tabs, 1, 3));
        assert_eq!(names(&tabs), ["D:", "E:", "C:"]);
        assert!(move_tab(&mut tabs, 3, 2));
        assert_eq!(names(&tabs), ["D:", "C:", "E:"]);
        assert!(!move_tab(&mut tabs, 2, 0), "never before Start");
        assert!(!move_tab(&mut tabs, 0, 2), "Start never moves");
        assert!(!move_tab(&mut tabs, 2, 4), "no place there");
        assert!(!move_tab(&mut tabs, 2, 2), "in its own place");
        assert_eq!(names(&tabs), ["D:", "C:", "E:"]);
    }

    fn texts() -> DriveMenuTexts {
        DriveMenuTexts {
            start: "Start".into(),
            recent: "Recent".into(),
            choose_folder: "Choose a folder…".into(),
            network_path: "Open network path…".into(),
            fast: "fast".into(),
            dot: " · ".into(),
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

    /// § 6.16, § 6.17: a folder's tab is named by its last folder, a network path's by its share's, and by the whole
    /// path when that name is taken or the path is a drive's root.
    #[test]
    fn an_opened_path_is_named_by_its_last_folder_unless_taken() {
        let folder = path_row(r"D:\Projects\emu-dome\", &[]);
        assert_eq!(
            (folder.kind, folder.name.as_str()),
            (DriveKind::Folder, "emu-dome")
        );
        assert!(folder.closable, "a folder's tab closes");
        assert_eq!(folder.path, r"D:\Projects\emu-dome\");
        let share = path_row(r"\\nas\foto", &[]);
        assert_eq!(
            (share.kind, share.name.as_str()),
            (DriveKind::Network, "foto")
        );
        let taken = path_row(r"E:\emu-dome", &[folder]);
        assert_eq!(taken.name, r"E:\emu-dome", "two tabs never share a name");
        assert_eq!(
            path_row(r"Z:\", &[]).name,
            r"Z:\",
            "a root is not named as a drive's letter"
        );
    }

    #[test]
    fn two_paths_are_the_same_place_whatever_their_case_and_closing_backslash() {
        assert!(same_path(r"C:\", "c:"));
        assert!(same_path(r"\\NAS\Foto\", r"\\nas\foto"));
        assert!(!same_path(r"C:\Users", r"C:\User"));
        assert!(!same_path("", ""), "a row with no path is no place");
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
        let entries = picker_entries(&[network, fast], &[recent], &texts(), icon);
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
                "Open network path…"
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
        let icons: Vec<u32> = entries
            .iter()
            .map(|entry| entry.icon.size().width)
            .collect();
        assert_eq!(
            icons,
            [3, 1, 0, 0, 4, 0, 0, 3],
            "each entry takes its kind's icon; «Network path…» the network's"
        );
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
        let entries = picker_entries(&[], &[], &texts(), icon);
        assert_eq!(
            labels(&entries),
            ["", "Choose a folder…", "Open network path…"]
        );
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
