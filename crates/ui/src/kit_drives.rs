//! The Kit's «Drives» sections (`docs/slint.md` › The Kit, `crates/ui/ui/components/drive-tabs.slint`,
//! `crates/ui/ui/components/drive-picker.slint`, `crates/ui/ui/components/drive-card.slint`): a fake PC that answers
//! the drive tabs, the «+» menu and the drive cards as a screen would, so the owner drives them in the Kit: tabs open,
//! close, reopen and move, the USB drive is plugged in and removed while the Kit is open, the scans advance. Only with
//! the `kit` feature.

use std::cell::RefCell;
use std::rc::Rc;

use diskdome_platform::volumes::VolumeSpace;
use diskdome_platform::volumes::{Volume, VolumeKind};
use slint::{ComponentHandle, SharedString};

use crate::drives::{self, after_close, close_tab, from_volume, item_at, rows, tab_at, title};
use crate::generated::{Drive, DriveKind, DriveProblem, DriveScanState, KitDrivesData, KitWindow};
use crate::table_cells::{GIB, percent_text, size_text};
use crate::{model, to_int};

// The fake sizes are written in GiB (`GIB`), the unit File Explorer calls GB.
/// How far one click of «Advance the scans» takes a scan.
const SCAN_STEP: f32 = 0.25;
/// A progress written as a share of this, for `percent_text`.
const PROGRESS_WHOLE: f32 = 1000.0;
/// The minutes a released scan says it was read ago.
const RELEASED_MINUTES: i32 = 10;
/// The USB drive's letter: unplugging finds it by name.
const USB: &str = "F:";

/// The tabs closed, last on top, for Ctrl+Shift+T (`drives::keep_closed`).
type Closed = Rc<RefCell<Vec<Drive>>>;

pub fn install(kit: &KitWindow) {
    let data = kit.global::<KitDrivesData>();
    data.set_tabs(model(vec![
        c_drive(),
        scanning(d_drive(), 0.35),
        Drive {
            state: DriveScanState::LivePaused,
            ..usb_drive()
        },
        folder("emu-dome", "D:\\Projects\\emu-dome", 13.2),
        Drive {
            closable: true,
            state: DriveScanState::Scanned,
            ..network("musica", "", "\\\\nas\\musica")
        },
    ]));
    data.set_current_index(1);
    data.set_picker_drives(model(vec![
        e_drive(),
        network("Z:", "foto", "\\\\nas\\foto"),
    ]));
    data.set_recent(model(vec![
        folder("Steam", "C:\\Games\\Steam", 0.0),
        folder("Download", "C:\\Users\\Public\\Downloads", 0.0),
    ]));
    data.set_state_tabs(model(state_tabs()));
    data.set_few_tabs(model(vec![
        c_drive(),
        folder("emu-dome", "D:\\Projects\\emu-dome", 13.2),
    ]));
    data.set_cards(model(cards()));
    wire(kit, &Closed::default());
}

fn wire(kit: &KitWindow, closed: &Closed) {
    let data = kit.global::<KitDrivesData>();
    let with = |answer: fn(&KitDrivesData<'_>, &Closed, i32)| {
        let weak = kit.as_weak();
        let closed = closed.clone();
        move |index: i32| {
            if let Some(kit) = weak.upgrade() {
                answer(&kit.global::<KitDrivesData>(), &closed, index);
            }
        }
    };
    data.on_selected(with(selected));
    data.on_close_requested(with(close));
    data.on_moved({
        let weak = kit.as_weak();
        move |from, to| {
            if let Some(kit) = weak.upgrade() {
                moved(&kit.global::<KitDrivesData>(), from, to);
            }
        }
    });
    data.on_drive_chosen(with(drive_chosen));
    data.on_recent_chosen(with(recent_chosen));
    data.on_card_scan_requested(with(card_scan));
    data.on_card_open_requested(with(card_open));
    let reopen_now = with(reopen);
    data.on_reopen_requested(move || reopen_now(0));
    let usb_now = with(toggle_usb);
    data.on_usb_toggled(move || usb_now(0));
    let advance_now = with(advance);
    data.on_scans_advanced(move || advance_now(0));
    data.on_choose_folder_requested({
        let weak = kit.as_weak();
        move || {
            say(
                &weak,
                "Choose a folder…: the app opens Windows' folder dialog",
            )
        }
    });
    data.on_network_path_requested({
        let weak = kit.as_weak();
        move || {
            say(
                &weak,
                "Open network path…: the app asks for a \\\\server\\share path",
            )
        }
    });
}

fn say(weak: &slint::Weak<KitWindow>, text: &str) {
    if let Some(kit) = weak.upgrade() {
        kit.global::<KitDrivesData>().set_went(text.into());
    }
}

fn selected(data: &KitDrivesData<'_>, _: &Closed, index: i32) {
    let tabs = rows(&data.get_tabs());
    let name = tab_at(&tabs, index).map_or_else(|| "Start".to_owned(), |at| title(&tabs[at]));
    data.set_went(format!("Selected {name}").into());
}

fn close(data: &KitDrivesData<'_>, closed: &Closed, index: i32) {
    let mut tabs = rows(&data.get_tabs());
    let Some((gone, current)) = close_tab(&mut tabs, data.get_current_index(), index) else {
        return;
    };
    data.set_went(format!("Closed {}", title(&gone)).into());
    // A drive that was unplugged has nothing to reopen.
    if gone.problem != DriveProblem::Gone {
        drives::keep_closed(&mut *closed.borrow_mut(), gone);
    }
    data.set_tabs(model(tabs));
    data.set_current_index(current);
}

fn moved(data: &KitDrivesData<'_>, from: i32, to: i32) {
    let mut tabs = rows(&data.get_tabs());
    if drives::move_tab(&mut tabs, from, to) {
        let name = tab_at(&tabs, to).map_or_else(String::new, |at| title(&tabs[at]));
        data.set_went(format!("Moved {name} to place {to}").into());
        data.set_tabs(model(tabs));
    }
}

fn open_tab(data: &KitDrivesData<'_>, drive: Drive) {
    let mut tabs = rows(&data.get_tabs());
    data.set_went(format!("Opened {}", title(&drive)).into());
    let current = drives::open_tab(&mut tabs, drive);
    data.set_current_index(current);
    data.set_tabs(model(tabs));
}

fn reopen(data: &KitDrivesData<'_>, closed: &Closed, _: i32) {
    let last = closed.borrow_mut().pop();
    match last {
        Some(drive) => open_tab(data, drive),
        None => data.set_went("Nothing to reopen".into()),
    }
}

fn drive_chosen(data: &KitDrivesData<'_>, _: &Closed, index: i32) {
    let mut drives = rows(&data.get_picker_drives());
    if let Some(at) = item_at(&drives, index) {
        let drive = drives.remove(at);
        data.set_picker_drives(model(drives));
        open_tab(data, drive);
    }
}

fn recent_chosen(data: &KitDrivesData<'_>, _: &Closed, index: i32) {
    let recent = rows(&data.get_recent());
    if let Some(at) = item_at(&recent, index) {
        open_tab(data, scanning(recent[at].clone(), 0.0));
    }
}

/// Unplugged: its tab goes, or says it is gone while it is the current one (closable then, to be put away); plugged
/// in again: the tab comes back to life, or a new one opens after the drives' tabs, the current tab unchanged.
fn toggle_usb(data: &KitDrivesData<'_>, closed: &Closed, _: i32) {
    let plugged = !data.get_usb_plugged();
    data.set_usb_plugged(plugged);
    let mut tabs = rows(&data.get_tabs());
    let tab = tabs.iter().position(|drive| drive.name == USB);
    if plugged {
        data.set_went("USB drive plugged in".into());
        match tab {
            Some(at) => {
                tabs[at].problem = DriveProblem::None;
                tabs[at].closable = false;
            }
            None => {
                // Before the folders' and network paths' tabs, the closable ones.
                let at = tabs
                    .iter()
                    .position(|drive| drive.closable)
                    .unwrap_or(tabs.len());
                tabs.insert(at, usb_drive());
                if data.get_current_index() > to_int(at) {
                    data.set_current_index(data.get_current_index() + 1);
                }
            }
        }
    } else {
        data.set_went("USB drive removed".into());
        closed.borrow_mut().retain(|drive| drive.name != USB);
        if let Some(at) = tab {
            let index = to_int(at + 1);
            if index == data.get_current_index() {
                tabs[at].problem = DriveProblem::Gone;
                tabs[at].closable = true;
            } else {
                let count = to_int(tabs.len() + 1);
                tabs.remove(at);
                data.set_current_index(after_close(data.get_current_index(), index, count));
            }
        }
    }
    data.set_tabs(model(tabs));
}

fn advance(data: &KitDrivesData<'_>, _: &Closed, _: i32) {
    data.set_tabs(model(
        rows(&data.get_tabs()).into_iter().map(step_scan).collect(),
    ));
    data.set_cards(model(
        rows(&data.get_cards()).into_iter().map(step_scan).collect(),
    ));
    data.set_went("The scans moved on".into());
}

fn step_scan(drive: Drive) -> Drive {
    if drive.state != DriveScanState::Scanning {
        return drive;
    }
    let progress = drive.progress + SCAN_STEP;
    if progress < 1.0 {
        return scanning(drive, progress);
    }
    Drive {
        state: DriveScanState::Scanned,
        progress: 1.0,
        ..drive
    }
}

fn card_scan(data: &KitDrivesData<'_>, _: &Closed, index: i32) {
    let mut cards = rows(&data.get_cards());
    if let Some(at) = item_at(&cards, index) {
        data.set_went(format!("Scan {}", title(&cards[at])).into());
        cards[at] = scanning(
            Drive {
                problem: DriveProblem::None,
                ..cards[at].clone()
            },
            0.0,
        );
        data.set_cards(model(cards));
    }
}

fn card_open(data: &KitDrivesData<'_>, _: &Closed, index: i32) {
    let cards = rows(&data.get_cards());
    if let Some(at) = item_at(&cards, index) {
        data.set_went(format!("Open {}", title(&cards[at])).into());
    }
}

fn scanning(drive: Drive, progress: f32) -> Drive {
    Drive {
        // Every other state has a last scan; one already scanning keeps what it had.
        has_scan: drive.has_scan
            || !matches!(
                drive.state,
                DriveScanState::NotScanned | DriveScanState::Scanning
            ),
        state: DriveScanState::Scanning,
        progress,
        progress_text: progress_text(progress),
        ..drive
    }
}

fn progress_text(progress: f32) -> SharedString {
    let share = (progress * PROGRESS_WHOLE).round() as u64;
    percent_text(share, PROGRESS_WHOLE as u64).into()
}

/// A fake volume as Windows would give it, `used` of `total` GiB, through the app's own mapping; scanned.
fn volume(
    kind: VolumeKind,
    name: &str,
    label: &str,
    file_system: &str,
    used: f32,
    total: f32,
) -> Drive {
    let bytes = |gib: f32| (f64::from(gib) * GIB) as u64;
    let free = bytes(total - used);
    Drive {
        state: DriveScanState::Scanned,
        ..from_volume(&Volume {
            kind,
            name: name.to_owned(),
            label: label.to_owned(),
            file_system: file_system.to_owned(),
            space: Some(VolumeSpace {
                capacity: bytes(total),
                free,
                free_to_user: free,
            }),
            system: false,
        })
    }
}

fn c_drive() -> Drive {
    volume(VolumeKind::Fixed, "C:", "Windows", "NTFS", 670.0, 953.0)
}

fn d_drive() -> Drive {
    volume(VolumeKind::Fixed, "D:", "Dati", "NTFS", 1210.0, 1863.0)
}

/// A long Italian label, as Windows lets a user name a drive.
fn e_drive() -> Drive {
    Drive {
        state: DriveScanState::NotScanned,
        ..volume(
            VolumeKind::Fixed,
            "E:",
            "Archivio fotografico di famiglia e backup dei telefoni",
            "exFAT",
            931.0,
            953.0,
        )
    }
}

fn usb_drive() -> Drive {
    Drive {
        state: DriveScanState::NotScanned,
        ..volume(
            VolumeKind::Removable,
            USB,
            "SanDisk Ultra",
            "exFAT",
            12.0,
            58.0,
        )
    }
}

fn network(name: &str, label: &str, path: &str) -> Drive {
    Drive {
        path: path.into(),
        state: DriveScanState::NotScanned,
        ..volume(VolumeKind::Network, name, label, "NTFS", 2900.0, 3725.0)
    }
}

/// A folder has a size and no total: no usage bar.
fn folder(name: &str, path: &str, size_gib: f32) -> Drive {
    Drive {
        kind: DriveKind::Folder,
        name: name.into(),
        path: path.into(),
        used_text: if size_gib > 0.0 {
            size_text(f64::from(size_gib) * GIB).into()
        } else {
            SharedString::new()
        },
        state: DriveScanState::Scanned,
        closable: true,
        ..Default::default()
    }
}

/// One tab per state of `crates/ui/ui/components/drive-tabs.slint` and § 6.14.
fn state_tabs() -> Vec<Drive> {
    vec![
        c_drive(),
        scanning(d_drive(), 0.35),
        // A first scan, beside D:'s new one: no usage bar yet.
        scanning(
            Drive {
                state: DriveScanState::NotScanned,
                ..volume(VolumeKind::Fixed, "J:", "Foto", "NTFS", 210.0, 476.0)
            },
            0.1,
        ),
        e_drive(),
        Drive {
            state: DriveScanState::LivePaused,
            ..volume(VolumeKind::Fixed, "G:", "Giochi", "NTFS", 410.0, 476.0)
        },
        Drive {
            state: DriveScanState::Stopped,
            progress: 0.62,
            progress_text: progress_text(0.62),
            ..volume(VolumeKind::Fixed, "H:", "Backup", "NTFS", 1500.0, 1863.0)
        },
        Drive {
            state: DriveScanState::Released,
            scanned_minutes: RELEASED_MINUTES,
            ..volume(VolumeKind::Fixed, "I:", "Video", "NTFS", 800.0, 931.0)
        },
        Drive {
            problem: DriveProblem::Gone,
            closable: true,
            ..usb_drive()
        },
        folder("emu-dome", "D:\\Projects\\emu-dome", 13.2),
        Drive {
            closable: true,
            problem: DriveProblem::Unreachable,
            ..network("musica", "", "\\\\nas\\musica")
        },
    ]
}

/// One card per state of `crates/ui/ui/components/drive-card.slint`, the first the recommended drive.
fn cards() -> Vec<Drive> {
    vec![
        Drive {
            state: DriveScanState::NotScanned,
            ..c_drive()
        },
        scanning(d_drive(), 0.35),
        e_drive(),
        // Scanned before: their state's words in place of the space line.
        Drive {
            state: DriveScanState::Stopped,
            progress: 0.62,
            progress_text: progress_text(0.62),
            ..volume(VolumeKind::Fixed, "G:", "Giochi", "NTFS", 410.0, 476.0)
        },
        Drive {
            state: DriveScanState::LivePaused,
            ..volume(VolumeKind::Fixed, "J:", "Foto", "NTFS", 210.0, 476.0)
        },
        Drive {
            state: DriveScanState::NotScanned,
            problem: DriveProblem::Locked,
            ..volume(VolumeKind::Fixed, "H:", "Backup", "NTFS", 1500.0, 1863.0)
        },
        Drive {
            problem: DriveProblem::Unreachable,
            ..network("Z:", "foto", "\\\\nas\\foto")
        },
        Drive {
            problem: DriveProblem::Failed,
            ..volume(VolumeKind::Fixed, "I:", "Video", "NTFS", 800.0, 931.0)
        },
    ]
}
