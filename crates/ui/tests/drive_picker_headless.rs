//! The DrivePicker off screen (`crates/ui/ui/components/drive-picker.slint`), on its test window
//! `KitDrivePickerHarness`: the «+» is a small square ghost button; a click opens the menu under it, where a drive's
//! row carries its usage bar (`bar-fill`, `warning` above 90 %); a click on a row, the arrows past the separators and
//! the section title, End and the type-ahead each choose what they reach and say it with the right event; Esc closes
//! without a choice.

#![cfg(feature = "kit")]

use std::time::Duration;

use diskdome_ui::generated::{Drive, DriveKind, KitDrivePickerHarness, Theme};
use diskdome_ui::{design_system, drives};
use dome_ui_headless::Headless;
use slint::platform::Key;
use slint::{ComponentHandle, ModelRc, VecModel};

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// Where the harness puts the «+» (x = y = `space-32`); a small icon-only button is square, `control-sm` (24 at normal
/// density, `docs/slint.md` › Sizes and density).
const INSET: f32 = 32.0;
const BUTTON: f32 = 24.0;
/// The menu opens `popup-gap` (4) under the button; inside its 1 px edge and `menu-pad` (4) the rows are `menu-item`
/// (24) tall (`crates/dome-ui/ui/components/menu/menu-list.slint`).
const FIRST_ROW_TOP: f32 = INSET + BUTTON + 4.0 + 1.0 + 4.0;
const ROW: f32 = 24.0;
/// The menu is at least `drive-picker-w` (232) wide from the button's left edge: its rows are searched across it.
const MENU_WIDTH: usize = 232;
/// Past the menu's rise (`Motion.base`), with a margin.
const OPENED: Duration = Duration::from_millis(300);
/// Past a closed menu's exit fade (`Motion.fast`, 90 ms), with a margin: its popup is gone and a choice made in it has
/// arrived.
const MENU_FADE: Duration = Duration::from_millis(150);

/// `DISKDOME_KIT_SHOTS=<folder>` saves the open menu, for a look.
fn save_shot(headless: &Headless, name: &str) {
    let Some(folder) = std::env::var_os("DISKDOME_KIT_SHOTS") else {
        return;
    };
    let path = std::path::PathBuf::from(folder).join(format!("drive-picker-{name}.bmp"));
    std::fs::write(&path, headless.bmp()).expect("the shots folder is writable");
}

fn row_centre(row: usize) -> f32 {
    FIRST_ROW_TOP + row as f32 * ROW + ROW / 2.0
}

/// Whether a colour is drawn somewhere along a row's middle line.
fn row_has(headless: &Headless, row: usize, colour: slint::Color) -> bool {
    let want = [colour.red(), colour.green(), colour.blue(), colour.alpha()];
    let y = row_centre(row) as usize;
    (INSET as usize..INSET as usize + MENU_WIDTH).any(|x| headless.pixel(x, y) == want)
}

fn drive(kind: DriveKind, name: &str, label: &str, used: f32, total: f32) -> Drive {
    Drive {
        kind,
        name: name.into(),
        label: label.into(),
        file_system: "NTFS".into(),
        used,
        total,
        ..Default::default()
    }
}

/// One test: the headless platform is installed once per thread.
#[test]
fn picker_lists_drives_with_their_bars_and_says_each_choice() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitDrivePickerHarness::new().expect("the harness compiles");
    // The words are checked in English whatever the PC's language is; the selection belongs to this test's thread.
    slint::select_bundled_translation("en").expect("English is the source");
    design_system::install(&harness);
    drives::install(&harness);
    // Z: 82 % full, Y: 95 % full (above the 90 % of `crates/dome-ui/ui/components/usage-bar/usage-bar.slint`), and one
    // recent folder.
    harness.set_drives(ModelRc::new(VecModel::from(vec![
        drive(DriveKind::Network, "Z:", "Photos", 82.0, 100.0),
        drive(DriveKind::Removable, "Y:", "Backup", 95.0, 100.0),
    ])));
    harness.set_recent(ModelRc::new(VecModel::from(vec![Drive {
        path: "D:\\Projects\\emu-dome".into(),
        ..drive(DriveKind::Folder, "emu-dome", "", 0.0, 0.0)
    }])));
    harness.show().expect("the harness shows off screen");
    headless.frame();

    assert_eq!(
        harness.get_picker_width(),
        BUTTON,
        "the «+» is a small square button"
    );

    // A click opens the menu under it: the rows are Z:, Y:, a separator (9 px), «Recent», emu-dome, a separator,
    // «Choose a folder…», «Network path…».
    let button = INSET + BUTTON / 2.0;
    headless.click(button, button);
    headless.wait(OPENED);
    save_shot(&headless, "open");
    assert!(harness.get_open(), "a click opens the menu");
    let theme = harness.global::<Theme>();
    assert!(
        row_has(&headless, 0, theme.get_bar_fill()),
        "a drive's row has its usage bar"
    );
    assert!(
        row_has(&headless, 1, theme.get_warning()),
        "a drive over 90 % full warns"
    );
    assert!(
        !row_has(&headless, 0, theme.get_warning()),
        "a drive under 90 % does not"
    );

    // A click on the second row chooses that drive and closes the menu.
    headless.click(INSET + 40.0, row_centre(1));
    headless.frame();
    assert!(!harness.get_open(), "a choice closes the menu");
    // The choice arrives once the menu has faded out.
    headless.wait(MENU_FADE);
    assert_eq!(harness.get_chosen(), "drive 1");

    // From the keyboard (Ctrl+T in the tabs): on the first item; ↓ ↓ skip the separator and the section title.
    harness.invoke_open_from_keyboard();
    headless.wait(OPENED);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Return);
    headless.wait(MENU_FADE);
    assert_eq!(
        harness.get_chosen(),
        "recent 0",
        "↓ walks over the menu's items only"
    );

    // End reaches «Network path…».
    harness.invoke_open_from_keyboard();
    headless.wait(OPENED);
    headless.press_key(Key::End);
    headless.press_key(Key::Return);
    headless.wait(MENU_FADE);
    assert_eq!(harness.get_chosen(), "network");

    // The type-ahead reaches «Choose a folder…».
    harness.invoke_open_from_keyboard();
    headless.wait(OPENED);
    headless.type_text("c");
    headless.press_key(Key::Return);
    headless.wait(MENU_FADE);
    assert_eq!(harness.get_chosen(), "folder");

    // Esc closes it without a choice.
    harness.invoke_open_from_keyboard();
    headless.wait(OPENED);
    assert!(harness.get_open());
    headless.press_key(Key::Escape);
    headless.wait(OPENED);
    assert!(!harness.get_open(), "Esc closes the menu");
    assert_eq!(harness.get_chosen(), "folder", "and chooses nothing");
}
