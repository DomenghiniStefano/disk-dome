//! The Settings dialog off screen (`crates/ui/ui/screens/settings-dialog.slint`, `src/settings_dialog.rs`,
//! `docs/screens.md` § 6.10) in the main window over a fake C: and D: (`support/scan.rs`, which saves no setting):
//! Ctrl+, opens it at General and Esc closes it, it opens at the section asked, ↓ in the side column opens the next
//! section and a screen reader hears its name, a theme, the units and the density apply at once, a map style is chosen
//! from tiles drawn by the treemap's renderer, and «Restore the defaults…» asks in the bar, then keeps the saved
//! filters and the recent searches.

#![cfg(feature = "kit")]

mod support;

use diskdome_treemap::MapStyle;
use diskdome_ui::generated::{MainWindow, SettingsApi, SettingsSection, Size, Theme, ThemeMode};
use diskdome_ui::settings::{self, SavedFilter, ThemeChoice, Units};
use diskdome_ui::settings_dialog;
use diskdome_ui::table_cells::size_text;
use dome_ui_headless::Headless;
use dome_ui_headless::access::{delegated_focus, named, only, press_button};
use dome_ui_headless::waits::PAST_BASE;
use i_slint_backend_testing::AccessibleRole;
use slint::platform::Key;
use slint::{ComponentHandle, Model};
use support::scan::open_main;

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

/// § 6.10: the status bar's mode, the scan mode line and the map's options open Settings at their section.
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
        named(&window, "GiB", AccessibleRole::Button).len(),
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
