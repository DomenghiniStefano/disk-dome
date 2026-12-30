//! The main window (`ui/app.slint`, `docs/screens.md` § 2.1, § 2.2): this PC's drives in the tabs, on Start and in the
//! call to action, read from Windows on a worker thread; the own title bar; and the answers to what the screens ask
//! (`DrivesApi`, `WindowApi`). «Scan» reads the drive, its index or its folders (`scan.rs`); Explore shows the result
//! (`explore.rs`).

use std::cell::RefCell;
use std::sync::Arc;

use diskdome_platform::titlebar::{self, Event, MenuPlace, NativeCommand, Regions};
use diskdome_platform::volumes::{Volume, VolumeKind};
use slint::platform::WindowEvent;
use slint::{ComponentHandle, SharedString, Weak};

use crate::drives::{self, close_tab, from_volume, item_at, rows};
use crate::generated::{Drive, DriveKind, DriveScanState, DrivesApi, MainWindow, WindowApi};
use crate::settings::{self, Settings};
use crate::{design_system, explore, model, operations, scan, table_cells, title_bar, to_int};

/// A drive fuller than this is recommended before the system drive (§ 6.16); the same share turns its usage bar
/// `warning` (`Size.usage-warning`).
const ALMOST_FULL: f64 = 0.9;

thread_local! {
    // The volumes Windows listed for the window, hidden ones included (§ 6.10 Scan lists them all); the window's thread
    // only, as its settings.
    static VOLUMES: RefCell<Vec<Volume>> = const { RefCell::new(Vec::new()) };
}

/// Opens the main window on this PC's drives, with the settings saved on this PC (`settings.rs`), and runs it until it
/// closes; its size is kept for the next launch.
pub fn run() -> Result<(), slint::PlatformError> {
    let window = MainWindow::new()?;
    let folder = settings::folder();
    let saved = folder
        .as_deref()
        .map_or_else(Settings::default, settings::load_from);
    // Before `install`, whose figures take the separators of the language chosen.
    settings::use_language(saved.language);
    settings::install(&window, saved, folder);
    install(&window);
    // Only here, the app's own run: every other path keeps the silent browser (`commands::use_browser`).
    crate::commands::use_browser(crate::commands::Browser::system());
    crate::context_menu::use_shell(crate::context_menu::Shell::system());
    crate::overview::use_tools(diskdome_platform::windows_tools::open);
    crate::file_actions::use_file_ops(std::sync::Arc::new(crate::file_queue::SystemFileOps));
    crate::folder_scan::use_shell(crate::folder_scan::Shell::system());
    crate::notices::use_notifier(crate::notices::system_notifier());
    crate::saved_summaries::use_store(crate::saved_summaries::Store::system());
    let weak = window.as_weak();
    // Windows can take seconds to answer for a drive that is slow or offline: never on the interface's thread.
    std::thread::spawn(move || {
        let volumes = diskdome_platform::volumes::volumes();
        if let Err(error) =
            weak.upgrade_in_event_loop(move |window| show_volumes(&window, &volumes))
        {
            eprintln!("drives: not shown, the event loop has ended: {error}");
        }
    });
    window.show()?;
    title_bar::take_over(window.as_weak(), regions, on_title_bar_event);
    let ended = slint::run_event_loop();
    // A file action in hand ends its item before the app exits, whatever ended the loop (§ 6.13).
    crate::file_actions::finish();
    // A saved summary deleted with its notice still open goes now: no «Undo» can come any more.
    crate::saved_summaries::flush();
    // A notification's icon would stay in the notification area after its window is gone.
    diskdome_platform::notify::clear();
    ended?;
    explore::remember(&window);
    crate::file_list::remember(&window);
    settings::remember_window(&window);
    Ok(())
}

/// Wires the window, its scans reading the drives with the real engines (`install_with`): the drive's index through the
/// elevated scanner, offered only when the app runs from a protected folder, and the folder walk.
pub fn install(window: &MainWindow) {
    install_with(
        window,
        scan::Engines {
            walk: Arc::new(diskdome_scan_fs::scan),
            index: Arc::new(diskdome_platform::elevated::scan_volume),
            index_offered: diskdome_platform::elevated::runs_from_protected_folder(),
            save: Arc::new(scan::save_summary),
        },
    );
}

/// Wires the window: Dome UI's answers, the figures' separators, the drive components', the operations', the scans'
/// (reading with `engines`), Explore's, the Overview's, and the screens' requests.
pub fn install_with(window: &MainWindow, engines: scan::Engines) {
    design_system::install(window);
    table_cells::follow_language(window);
    drives::install(window);
    operations::install(window);
    // Before the scans and the file actions, which add their rows.
    operations::install_rows(window);
    let scanner = scan::install(window, engines);
    explore::install(window);
    crate::explore_map::install(window);
    crate::file_list::install(window);
    crate::navigation::install(window);
    crate::commands::install(window);
    crate::context_menu::install(window);
    crate::filters::install(window);
    crate::filter_panel::install(window);
    crate::saved_filters::install(window);
    crate::owners::install(window);
    crate::overview::install(window);
    crate::timeline::install(window);
    crate::timeline_changes::install(window);
    crate::statistics::install(window);
    crate::file_actions::install(window);
    crate::rename_move::install(window);
    crate::folder_scan::install(window);
    crate::settings_dialog::install(window);
    crate::about::install(window);
    crate::palette::install(window);
    crate::shortcuts::install(window);
    crate::saved_summaries::install(window);

    let api = window.global::<DrivesApi>();
    api.on_drive_chosen(with_api(window.as_weak(), open_picked));
    let weak = window.as_weak();
    api.on_close_requested(move |index| {
        if let Some(window) = weak.upgrade()
            && let Some(drive) = close_picked(&window, index)
        {
            // A closed tab keeps no scan (its tree is hundreds of MB): opened again, it is scanned again.
            scanner.forget(&drive);
        }
    });
    let weak = window.as_weak();
    api.on_moved(move |from, to| {
        if let Some(window) = weak.upgrade() {
            let api = window.global::<DrivesApi>();
            let mut tabs = rows(&api.get_tabs());
            if drives::move_tab(&mut tabs, from, to) {
                api.set_tabs(model(tabs));
            }
        }
    });

    let caption = window.global::<WindowApi>();
    caption.on_minimize_requested(with_window(window.as_weak(), |window| {
        window.window().set_minimized(true);
    }));
    caption.on_maximize_requested(with_window(window.as_weak(), |window| {
        let maximized = !window.window().is_maximized();
        window.window().set_maximized(maximized);
        window.global::<WindowApi>().set_maximized(maximized);
    }));
    // While a file action runs, closing asks first (§ 6.13).
    caption.on_close_requested(with_window(
        window.as_weak(),
        crate::file_actions::close_requested,
    ));
    caption.on_move_requested(|| titlebar::run_native(NativeCommand::Move));
    caption.on_size_requested(|| titlebar::run_native(NativeCommand::Size));
    caption.on_regions_placed(with_window(window.as_weak(), |window| {
        titlebar::set_regions(regions(window));
    }));
}

/// A callback of the window that runs `answer` on it while the window lives (the window's own globals and other areas
/// that answer a click).
pub(crate) fn with_window(weak: Weak<MainWindow>, answer: fn(&MainWindow)) -> impl Fn() {
    move || {
        if let Some(window) = weak.upgrade() {
            answer(&window);
        }
    }
}

fn with_api(weak: Weak<MainWindow>, answer: fn(&DrivesApi<'_>, i32)) -> impl Fn(i32) {
    move |index| {
        if let Some(window) = weak.upgrade() {
            answer(&window.global::<DrivesApi>(), index);
        }
    }
}

/// This PC's volumes in the window: the local drives as tabs, the network drives in the «+» menu, and the recommended
/// drive's tab current (Start when there is none). The drives Settings › Scan hides are left out (§ 6.10), and kept for
/// `all_drives`.
pub fn show_volumes(window: &MainWindow, volumes: &[Volume]) {
    VOLUMES.set(volumes.to_vec());
    let hidden = settings::current(window).hidden_drives;
    let (local, network): (Vec<&Volume>, Vec<&Volume>) = volumes
        .iter()
        .filter(|volume| !is_hidden(&hidden, &volume.name))
        .partition(|volume| volume.kind != VolumeKind::Network);
    let api = window.global::<DrivesApi>();
    let recommended = recommended(&local);
    let current = recommended
        .and_then(|chosen| local.iter().position(|volume| volume.name == chosen.name))
        .map_or(0, |at| to_int(at + 1));
    api.set_tabs(model(
        local.iter().map(|volume| from_volume(volume)).collect(),
    ));
    api.set_picker_drives(model(
        network.iter().map(|volume| from_volume(volume)).collect(),
    ));
    set_recommended(&api, recommended);
    api.set_current_index(current);
}

/// Whether the settings' `hidden` drives name `name`.
fn is_hidden(hidden: &[String], name: &str) -> bool {
    hidden.iter().any(|hidden| hidden.as_str() == name)
}

fn set_recommended(api: &DrivesApi<'_>, volume: Option<&Volume>) {
    api.set_recommended(volume.map_or_else(Default::default, |volume| volume.name.as_str().into()));
}

/// Every drive Windows listed, hidden ones included, as rows: what Settings › Scan ticks (§ 6.10).
pub fn all_drives() -> Vec<Drive> {
    VOLUMES.with_borrow(|volumes| volumes.iter().map(from_volume).collect())
}

/// A drive ticked (`shown`) or unticked in Settings › Scan, applied at once (§ 6.10): unticked, it leaves the «+» menu,
/// and its tab closes if it was never scanned (a scanned one keeps its scan until the next launch); ticked again, it
/// comes back in the letters' order, a local drive among the drives' tabs, a network drive in the «+» menu. The
/// recommended drive is chosen again among the drives shown.
pub fn set_drive_shown(window: &MainWindow, name: &str, shown: bool) {
    let api = window.global::<DrivesApi>();
    let mut tabs = rows(&api.get_tabs());
    let mut picker = rows(&api.get_picker_drives());
    if shown {
        let open = tabs.iter().chain(&picker).any(|drive| drive.name == name);
        if let Some(drive) = all_drives().into_iter().find(|drive| drive.name == name)
            && !open
        {
            if drive.kind == DriveKind::Network {
                let at = picker
                    .iter()
                    .position(|other| other.name.as_str() > name)
                    .unwrap_or(picker.len());
                picker.insert(at, drive);
                api.set_picker_drives(model(picker));
            } else {
                // The drives' own tabs come first, in the letters' order; opened ones (closable) after them.
                let at = tabs
                    .iter()
                    .position(|other| other.closable || other.name.as_str() > name)
                    .unwrap_or(tabs.len());
                tabs.insert(at, drive);
                let current = api.get_current_index();
                api.set_tabs(model(tabs));
                if to_int(at + 1) <= current {
                    api.set_current_index(current + 1);
                }
            }
        }
    } else {
        if let Some(at) = picker.iter().position(|drive| drive.name == name) {
            picker.remove(at);
            api.set_picker_drives(model(picker));
        }
        if let Some(at) = tabs.iter().position(|drive| {
            drive.name == name
                && drive.kind != DriveKind::Folder
                && drive.state == DriveScanState::NotScanned
        }) {
            let count = to_int(tabs.len() + 1);
            tabs.remove(at);
            let current = drives::after_close(api.get_current_index(), to_int(at + 1), count);
            api.set_tabs(model(tabs));
            api.set_current_index(current);
        }
    }
    let hidden = settings::current(window).hidden_drives;
    VOLUMES.with_borrow(|volumes| {
        let local: Vec<&Volume> = volumes
            .iter()
            .filter(|volume| {
                volume.kind != VolumeKind::Network && !is_hidden(&hidden, &volume.name)
            })
            .collect();
        set_recommended(&api, recommended(&local));
    });
}

/// The drive DiskDome recommends (§ 6.16, source «DiskDome»): the fullest one past `ALMOST_FULL`, else the system
/// drive, else the first.
pub fn recommended<'a>(volumes: &[&'a Volume]) -> Option<&'a Volume> {
    volumes
        .iter()
        .copied()
        .filter(|volume| fill(volume) > ALMOST_FULL)
        .max_by(|a, b| fill(a).total_cmp(&fill(b)))
        .or_else(|| volumes.iter().copied().find(|volume| volume.system))
        .or_else(|| volumes.first().copied())
}

/// How full a volume is, 0 when Windows does not say.
fn fill(volume: &Volume) -> f64 {
    volume.space.map_or(0.0, |space| {
        if space.capacity == 0 {
            0.0
        } else {
            space.capacity.saturating_sub(space.free) as f64 / space.capacity as f64
        }
    })
}

/// A drive of the «+» menu chosen: it leaves the menu for a tab of its own, closable, and becomes the current one.
fn open_picked(api: &DrivesApi<'_>, index: i32) {
    let mut picker = rows(&api.get_picker_drives());
    let Some(at) = item_at(&picker, index) else {
        return;
    };
    let mut tabs = rows(&api.get_tabs());
    let current = drives::open_picked(&mut tabs, &mut picker, at);
    api.set_picker_drives(model(picker));
    api.set_tabs(model(tabs));
    api.set_current_index(current);
}

/// A closable tab closed: a drive opened from the «+» menu goes back to the menu, in the letters' order; a folder or a
/// network path is forgotten, back among the recent ones. The tab's name.
fn close_picked(window: &MainWindow, index: i32) -> Option<SharedString> {
    let api = window.global::<DrivesApi>();
    let mut tabs = rows(&api.get_tabs());
    let (drive, current) = close_tab(&mut tabs, api.get_current_index(), index)?;
    let name = drive.name.clone();
    let opened = drives::opened_path(&drive);
    if !opened {
        let mut picker = rows(&api.get_picker_drives());
        picker.push(Drive {
            closable: false,
            ..drive
        });
        picker.sort_by(|a, b| a.name.cmp(&b.name));
        api.set_picker_drives(model(picker));
    }
    api.set_tabs(model(tabs));
    api.set_current_index(current);
    if opened {
        drives::show_recent(window);
    }
    Some(name)
}

/// The title bar's own controls for Windows' hit test, from where the bar placed them (`WindowApi`).
fn regions(window: &MainWindow) -> Regions {
    let caption = window.global::<WindowApi>();
    let width = window
        .window()
        .size()
        .to_logical(window.window().scale_factor())
        .width;
    Regions {
        height: caption.get_bar_height(),
        interactive: vec![
            (caption.get_tabs_start(), caption.get_tabs_end()),
            (caption.get_captions_start(), width),
        ],
        // Every caption button is the bar's own: its hover and press show (Windows kept the maximise button's events
        // and never opened Snap Layouts on hovering it, decision of 2026-11-25).
        maximize: (0.0, 0.0),
    }
}

/// What Windows does to the parts of the title bar it keeps, shown by the window.
pub fn on_title_bar_event(window: &MainWindow, event: Event) {
    match event {
        Event::Maximized(on) => window.global::<WindowApi>().set_maximized(on),
        Event::Active(on) => window.global::<WindowApi>().set_active(on),
        // As the pointer leaving the window: a drag in progress (a splitter's) ends there.
        Event::PointerLost => window.window().dispatch_event(WindowEvent::PointerExited),
        Event::WindowMenu(MenuPlace::Mark) => window.invoke_open_window_menu(),
        Event::WindowMenu(MenuPlace::Pointer { x, y }) => {
            let scale = window.window().scale_factor();
            window.invoke_open_window_menu_at(x as f32 / scale, y as f32 / scale);
        }
        // Windows keeps no caption button of ours.
        Event::MaximizeHover(_) | Event::MaximizePressed(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use diskdome_platform::volumes::VolumeSpace;
    use diskdome_platform::volumes::{Volume, VolumeKind};

    use super::recommended;

    fn volume(name: &str, used: u64, system: bool) -> Volume {
        Volume {
            kind: VolumeKind::Fixed,
            name: name.to_owned(),
            label: String::new(),
            file_system: "NTFS".to_owned(),
            space: Some(VolumeSpace {
                capacity: 100,
                free: 100 - used,
                free_to_user: 100 - used,
            }),
            system,
        }
    }

    fn pick(volumes: &[Volume]) -> Option<&str> {
        let all: Vec<&Volume> = volumes.iter().collect();
        recommended(&all).map(|volume| volume.name.as_str())
    }

    #[test]
    fn the_system_drive_is_recommended_unless_another_is_almost_full() {
        assert_eq!(
            pick(&[volume("C:", 50, true), volume("D:", 80, false)]),
            Some("C:"),
            "nothing past 90 %: the system drive"
        );
        assert_eq!(
            pick(&[
                volume("C:", 50, true),
                volume("D:", 92, false),
                volume("E:", 97, false)
            ]),
            Some("E:"),
            "the fullest past 90 %"
        );
        assert_eq!(
            pick(&[volume("C:", 50, true), volume("D:", 90, false)]),
            Some("C:"),
            "exactly 90 % is not past it"
        );
        assert_eq!(
            pick(&[volume("D:", 10, false), volume("E:", 80, false)]),
            Some("D:"),
            "with no system drive and none almost full, the first"
        );
        assert_eq!(pick(&[]), None);
    }
}
