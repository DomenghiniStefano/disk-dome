//! The Settings dialog off screen (`crates/ui/ui/screens/settings-dialog.slint`, `src/settings_dialog.rs`,
//! `docs/screens.md` § 6.10) in the main window over a fake C: and D: (`support/scan.rs`, which saves no setting):
//! Ctrl+, opens it at General and Esc closes it, it opens at the section asked, ↓ in the side column opens the next
//! section and a screen reader hears its name, a theme, the units and the density apply at once, a map style is chosen
//! from tiles drawn by the treemap's renderer, and «Restore the defaults…» asks in the bar, then keeps the saved
//! filters and the recent searches and puts the columns, the scan mode and the hidden drives back. The status bar's
//! mode and unit, the toolbar and the scan mode line open it; Scan's mode, switches and drive check boxes are kept,
//! a drive unticked leaving the «+» menu and, never scanned, its tab at once.

#![cfg(feature = "kit")]

mod support;

use diskdome_platform::volumes::VolumeSpace;
use diskdome_platform::volumes::{Volume, VolumeKind};
use diskdome_treemap::MapStyle;
use diskdome_ui::generated::{
    DrivesApi, ExploreApi, MainWindow, MenuEntry, ScanApi, ScanMode, SettingsApi, SettingsSection,
    Size, Theme, ThemeMode,
};
use diskdome_ui::settings::{self, SavedFilter, SavedScanMode, ThemeChoice, Units};
use diskdome_ui::table_cells::size_text;
use diskdome_ui::{main_window, settings_dialog};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{delegated_focus, named, only, press_button};
use dome_ui_headless::waits::PAST_BASE;
use i_slint_backend_testing::AccessibleRole;
use slint::platform::Key;
use slint::{ComponentHandle, Model};
use support::scan::{open_main, scan_to_the_end};

/// The dialog opened at `section`, its fade over.
fn open_at(headless: &mut Headless, window: &MainWindow, section: SettingsSection) {
    settings_dialog::open(window, section);
    headless.settle();
    headless.wait(PAST_BASE);
}

/// A click on the one radio button (a segmented item, an option card) named `label`.
fn choose(headless: &mut Headless, window: &MainWindow, label: &str) {
    only(window, label, AccessibleRole::RadioButton).invoke_accessible_default_action();
    headless.settle();
}

/// § 6.2: Ctrl+, opens Settings at General, with the keyboard in the side column; Esc closes it.
#[test]
fn ctrl_comma_opens_settings_at_general_and_esc_closes_it() {
    let (mut headless, window, _walks) = open_main();
    headless.chord(&[Key::Control], ",");
    headless.settle();
    headless.wait(PAST_BASE);
    let api = window.global::<SettingsApi>();
    assert!(api.get_shown(), "Ctrl+, opens Settings");
    assert_eq!(api.get_section(), SettingsSection::General);
    assert_eq!(delegated_focus(window.window()).as_deref(), Some("General"));
    headless.key(Key::Escape);
    headless.wait(PAST_BASE);
    assert!(!api.get_shown(), "Esc closes Settings");
}

/// § 6.10: `settings_dialog::open` opens Settings at the section it is given.
#[test]
fn settings_opens_at_the_section_asked() {
    let (mut headless, window, _walks) = open_main();
    open_at(&mut headless, &window, SettingsSection::Scan);
    assert_eq!(
        window.global::<SettingsApi>().get_section(),
        SettingsSection::Scan
    );
    assert_eq!(
        named(&window, "Folder by folder", AccessibleRole::RadioButton).len(),
        1,
        "Scan's mode cards show"
    );
}

/// § 6.10: ↓ in the side column opens the next section, and Narrator reads its name.
#[test]
fn down_in_the_side_column_opens_the_next_section() {
    let (mut headless, window, _walks) = open_main();
    headless.chord(&[Key::Control], ",");
    headless.settle();
    headless.wait(PAST_BASE);
    headless.key(Key::DownArrow);
    assert_eq!(
        window.global::<SettingsApi>().get_section(),
        SettingsSection::Appearance
    );
    assert_eq!(
        delegated_focus(window.window()).as_deref(),
        Some("Appearance")
    );
    assert_eq!(
        named(&window, "Theme", AccessibleRole::RadioGroup).len(),
        1,
        "Appearance's controls show"
    );
}

/// § 6.10: a theme chosen applies at once and is kept.
#[test]
fn a_theme_applies_at_once() {
    let (mut headless, window, _walks) = open_main();
    open_at(&mut headless, &window, SettingsSection::Appearance);
    choose(&mut headless, &window, "Light");
    assert_eq!(window.global::<Theme>().get_mode(), ThemeMode::Light);
    choose(&mut headless, &window, "Dark");
    assert_eq!(window.global::<Theme>().get_mode(), ThemeMode::Dark);
    assert_eq!(settings::current(&window).theme, ThemeChoice::Dark);
}

/// § 6.10, § 4.1: binary units write sizes in GiB at once, and the status bar's unit says so.
#[test]
fn binary_units_apply_at_once() {
    let (mut headless, window, _walks) = open_main();
    open_at(&mut headless, &window, SettingsSection::General);
    choose(&mut headless, &window, "Binary (GiB)");
    assert_eq!(settings::current(&window).units, Units::Binary);
    assert_eq!(size_text(1e12), "931 GiB");
    assert_eq!(window.global::<SettingsApi>().get_unit_text(), "GiB");
    assert_eq!(
        named(&window, "Units: GiB", AccessibleRole::Button).len(),
        1,
        "the status bar's unit"
    );
}

/// § 6.10: Compact applies to the whole window at once, the preview's rows with it.
#[test]
fn compact_density_applies_at_once() {
    let (mut headless, window, _walks) = open_main();
    open_at(&mut headless, &window, SettingsSection::Appearance);
    choose(&mut headless, &window, "Compact");
    assert!(window.global::<Size>().get_compact());
    assert!(settings::current(&window).compact);
}

/// § 6.10: the eight styles are tiles drawn by the treemap's renderer, and one chosen is the map's style.
#[test]
fn a_map_style_is_chosen_from_drawn_tiles() {
    let (mut headless, window, _walks) = open_main();
    open_at(&mut headless, &window, SettingsSection::Appearance);
    let tiles = window.global::<SettingsApi>().get_style_previews();
    assert_eq!(tiles.row_count(), MapStyle::ALL.len());
    assert!(
        tiles.iter().all(|tile| tile.size().width > 0),
        "each tile is drawn"
    );
    choose(&mut headless, &window, "Cushion");
    assert_eq!(settings::current(&window).map_style, MapStyle::Cushion);
}

/// § 6.10: «Restore the defaults…» changes nothing until asked in the bar, and «Cancel» puts the bar back.
#[test]
fn restore_asks_in_the_bar_first() {
    let (mut headless, window, _walks) = open_main();
    settings::update(&window, |s| s.theme = ThemeChoice::Light);
    open_at(&mut headless, &window, SettingsSection::General);
    press_button(&mut headless, &window, "Restore the defaults…");
    assert_eq!(settings::current(&window).theme, ThemeChoice::Light);
    assert!(
        window.global::<SettingsApi>().get_shown(),
        "the dialog stays"
    );
    assert_eq!(named(&window, "Restore", AccessibleRole::Button).len(), 1);
    press_button(&mut headless, &window, "Cancel");
    assert_eq!(settings::current(&window).theme, ThemeChoice::Light);
    assert_eq!(
        named(&window, "Restore the defaults…", AccessibleRole::Button).len(),
        1,
        "the bar is back"
    );
}

/// § 6.10: «Restore» puts the settings back as at the start and keeps the saved filters and the recent searches.
#[test]
fn restore_keeps_saved_filters_and_recent_searches() {
    let (mut headless, window, _walks) = open_main();
    let filter = SavedFilter {
        name: "Big videos".into(),
        written: "size:>1GB type:video".into(),
    };
    settings::update(&window, |s| {
        s.theme = ThemeChoice::Light;
        s.compact = true;
        s.units = Units::Binary;
        s.saved_filters = vec![filter.clone()];
        s.recent_searches = vec!["vhdx".into()];
    });
    open_at(&mut headless, &window, SettingsSection::General);
    press_button(&mut headless, &window, "Restore the defaults…");
    press_button(&mut headless, &window, "Restore");
    let restored = settings::current(&window);
    assert_eq!(restored.theme, ThemeChoice::LikeWindows);
    assert!(!restored.compact);
    assert!(!window.global::<Size>().get_compact(), "applied at once");
    assert_eq!(restored.units, Units::LikeExplorer);
    assert_eq!(restored.saved_filters, vec![filter]);
    assert_eq!(restored.recent_searches, vec!["vhdx".to_owned()]);
    assert!(
        window.global::<SettingsApi>().get_shown(),
        "the dialog stays"
    );
}

/// A volume of the fake PC: 100 GB, half free.
fn volume(name: &str, kind: VolumeKind) -> Volume {
    Volume {
        kind,
        name: name.to_owned(),
        label: String::new(),
        file_system: "NTFS".to_owned(),
        space: Some(VolumeSpace {
            capacity: 100_000_000_000,
            free: 50_000_000_000,
            free_to_user: 50_000_000_000,
        }),
        system: name == "C:",
    }
}

/// The names of the drive tabs, then of the «+» menu's drives.
fn shown_drives(window: &MainWindow) -> (Vec<String>, Vec<String>) {
    let api = window.global::<DrivesApi>();
    let names = |drives: slint::ModelRc<diskdome_ui::generated::Drive>| {
        drives.iter().map(|drive| drive.name.to_string()).collect()
    };
    (names(api.get_tabs()), names(api.get_picker_drives()))
}

/// A click on the one check box named `label`.
fn tick(headless: &mut Headless, window: &MainWindow, label: &str) {
    only(window, label, AccessibleRole::Checkbox).invoke_accessible_default_action();
    headless.settle();
}

/// A click on the one switch named `label`.
fn flip(headless: &mut Headless, window: &MainWindow, label: &str) {
    only(window, label, AccessibleRole::Switch).invoke_accessible_default_action();
    headless.settle();
}

/// The Tree's «Columns…» entry named `label`.
fn column(window: &MainWindow, label: &str) -> MenuEntry {
    window
        .global::<ExploreApi>()
        .get_columns_menu()
        .iter()
        .find(|entry| entry.label == label)
        .expect("the Tree lists the column")
}

/// § 6.10, § 2.2: the status bar's unit opens Settings at General, its mode at Scan.
#[test]
fn the_status_bars_unit_and_mode_open_their_sections() {
    let (mut headless, window, _walks) = open_main();
    let api = window.global::<SettingsApi>();
    press_button(&mut headless, &window, "Units: GB");
    headless.wait(PAST_BASE);
    assert!(api.get_shown());
    assert_eq!(api.get_section(), SettingsSection::General);
    headless.key(Key::Escape);
    headless.wait(PAST_BASE);
    press_button(&mut headless, &window, "Folder by folder");
    headless.wait(PAST_BASE);
    assert!(api.get_shown());
    assert_eq!(api.get_section(), SettingsSection::Scan);
}

/// § 2.1: the toolbar's Settings runs its command, which opens Settings at General.
#[test]
fn the_toolbars_settings_opens_general() {
    let (mut headless, window, _walks) = open_main();
    open_at(&mut headless, &window, SettingsSection::Scan);
    headless.key(Key::Escape);
    headless.wait(PAST_BASE);
    press_button(&mut headless, &window, "Settings");
    headless.wait(PAST_BASE);
    let api = window.global::<SettingsApi>();
    assert!(api.get_shown());
    assert_eq!(api.get_section(), SettingsSection::General);
}

/// § 6.7: under the open cards, «You can change it in Settings.» opens Settings › Scan.
#[test]
fn the_scan_mode_lines_link_opens_scan() {
    let (mut headless, window, _walks) = open_main();
    press_button(&mut headless, &window, "Change the scan mode");
    press_button(&mut headless, &window, "You can change it in Settings.");
    headless.wait(PAST_BASE);
    let api = window.global::<SettingsApi>();
    assert!(api.get_shown());
    assert_eq!(api.get_section(), SettingsSection::Scan);
}

/// § 6.10: a mode chosen in Settings › Scan is the next scan's and is kept; Start's cards mark it too.
#[test]
fn the_scan_mode_chosen_is_kept() {
    let (mut headless, window, _walks) = open_main();
    let scan = window.global::<ScanApi>();
    scan.set_index_offered(true);
    open_at(&mut headless, &window, SettingsSection::Scan);
    choose(&mut headless, &window, "Drive's index, asks each time");
    assert_eq!(scan.get_mode(), ScanMode::Index);
    assert_eq!(settings::current(&window).scan_mode, SavedScanMode::Index);
    choose(&mut headless, &window, "Folder by folder");
    assert_eq!(scan.get_mode(), ScanMode::Folders);
    assert_eq!(settings::current(&window).scan_mode, SavedScanMode::Folders);
}

/// § 6.10: the three switches of General and Scan are kept.
#[test]
fn the_switches_are_kept() {
    let (mut headless, window, _walks) = open_main();
    open_at(&mut headless, &window, SettingsSection::General);
    flip(
        &mut headless,
        &window,
        "Tell me when a scan ends and DiskDome is not in front",
    );
    assert!(!settings::current(&window).notify_scan_end);
    open_at(&mut headless, &window, SettingsSection::Scan);
    flip(&mut headless, &window, "Live updates");
    flip(
        &mut headless,
        &window,
        "Rescan NTFS drives when you open DiskDome",
    );
    let kept = settings::current(&window);
    assert!(!kept.live_updates);
    assert!(!kept.rescan_at_launch);
}

/// § 6.10: a drive never scanned, unticked, leaves its tab at once and is kept hidden; ticked again, it comes back in
/// the letters' order.
#[test]
fn a_drive_unticked_leaves_its_tab_and_comes_back_ticked() {
    let (mut headless, window, _walks) = open_main();
    open_at(&mut headless, &window, SettingsSection::Scan);
    tick(&mut headless, &window, "D:");
    assert_eq!(
        settings::current(&window).hidden_drives,
        vec!["D:".to_owned()]
    );
    assert_eq!(shown_drives(&window).0, ["C:"]);
    tick(&mut headless, &window, "D:");
    assert!(settings::current(&window).hidden_drives.is_empty());
    assert_eq!(shown_drives(&window).0, ["C:", "D:"]);
}

/// § 6.10: a scanned drive unticked keeps its tab and its scan until the next launch.
#[test]
fn a_scanned_drive_unticked_keeps_its_tab() {
    let (mut headless, window, _walks) = open_main();
    scan_to_the_end(&mut headless, &window, 0);
    open_at(&mut headless, &window, SettingsSection::Scan);
    tick(&mut headless, &window, "C:");
    assert_eq!(
        settings::current(&window).hidden_drives,
        vec!["C:".to_owned()]
    );
    assert_eq!(shown_drives(&window).0, ["C:", "D:"]);
}

/// § 6.10: a network drive is listed too; unticked it leaves the «+» menu, ticked it comes back.
#[test]
fn a_network_drive_is_listed_and_leaves_the_menu() {
    let (mut headless, window, _walks) = open_main();
    main_window::show_volumes(
        &window,
        &[
            volume("C:", VolumeKind::Fixed),
            volume("Z:", VolumeKind::Network),
        ],
    );
    open_at(&mut headless, &window, SettingsSection::Scan);
    tick(&mut headless, &window, "Z:");
    assert!(shown_drives(&window).1.is_empty(), "Z: leaves the «+» menu");
    tick(&mut headless, &window, "Z:");
    assert_eq!(shown_drives(&window).1, ["Z:"]);
}

/// § 6.10, § 6.16: at launch a hidden drive has no tab, and the recommended drive is one shown.
#[test]
fn a_hidden_drive_is_left_out_at_launch_and_never_recommended() {
    let (mut headless, window, _walks) = open_main();
    settings::update(&window, |s| s.hidden_drives = vec!["C:".into()]);
    main_window::show_volumes(
        &window,
        &[
            volume("C:", VolumeKind::Fixed),
            volume("D:", VolumeKind::Fixed),
        ],
    );
    assert_eq!(shown_drives(&window).0, ["D:"]);
    assert_eq!(window.global::<DrivesApi>().get_recommended(), "D:");
    // The dialog fills its drives when it opens.
    open_at(&mut headless, &window, SettingsSection::Scan);
    assert_eq!(
        window.global::<SettingsApi>().get_drives().row_count(),
        2,
        "Settings lists the hidden drive too"
    );
}

/// § 6.10: «Restore» puts the Tree's columns, the scan mode and the hidden drives back.
#[test]
fn restore_puts_columns_mode_and_drives_back() {
    let (mut headless, window, _walks) = open_main();
    let scan = window.global::<ScanApi>();
    scan.set_index_offered(true);
    let size = column(&window, "Size");
    window
        .global::<ExploreApi>()
        .invoke_column_toggled(size.id.clone());
    assert!(!column(&window, "Size").checked);
    open_at(&mut headless, &window, SettingsSection::Scan);
    choose(&mut headless, &window, "Drive's index, asks each time");
    choose(&mut headless, &window, "Folder by folder");
    tick(&mut headless, &window, "D:");
    press_button(&mut headless, &window, "Restore the defaults…");
    press_button(&mut headless, &window, "Restore");
    assert!(column(&window, "Size").checked, "the column is back");
    assert_eq!(scan.get_mode(), ScanMode::Index, "the recommended mode");
    assert_eq!(
        settings::current(&window).scan_mode,
        SavedScanMode::Recommended
    );
    assert_eq!(shown_drives(&window).0, ["C:", "D:"]);
}
