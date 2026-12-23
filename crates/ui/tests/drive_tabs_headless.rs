//! The DriveTabs off screen (`docs/design-system.md` § 5.27), on the test window `KitDriveTabsHarness`: the current
//! tab takes `bg` and the others the bar's ground, a hovered one `control-pressed`; a drive's usage bar turns
//! `ink-faint` while its live updates are paused; a click, ← → Home End (going round) choose; the current tab's
//! tooltip shows at once from the keyboard and Esc puts it away; Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+PgDn / PgUp work from
//! the window's content; Ctrl+W, Ctrl+F4, the `x` and a middle click ask to close a folder or network tab and never a
//! drive's; Ctrl+Shift+T asks to reopen and Ctrl+T opens the «+» menu; a narrow bar shows the «⋯» menu and slides to
//! keep the current tab whole.

#![cfg(feature = "kit")]

use std::time::Duration;

use diskdome_ui::generated::{Drive, DriveKind, DriveScanState, KitDriveTabsHarness, Theme};
use diskdome_ui::{design_system, drives};
use dome_ui_headless::Headless;
use slint::platform::Key;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// The harness's title bar: at y = `space-32`, `titlebar` (32) tall (§ 2.1).
const INSET: f32 = 32.0;
const BAR: f32 = 32.0;
/// A point in a tab under its rounded top corners (`radius-button`, 4) and above its text.
const GROUND_DX: f32 = 6.0;
const GROUND_Y: f32 = INSET + 5.0;
/// A tab's middle line, where its usage bar is.
const MIDDLE_Y: f32 = INSET + BAR / 2.0;
/// A tab's end: `tab-pad-x` (10), or `space-4` (4) before a closable tab's 16 px `x` (§ 5.27).
const PAD_X: f32 = 10.0;
const CLOSE_PAD: f32 = 4.0;
const CLOSE: f32 = 16.0;
/// The usage bar is 24 wide (§ 5.27).
const USAGE_W: f32 = 24.0;
/// The «+» and the «⋯» are small square buttons, `control-sm` (24), each `space-2` after what precedes it.
const BUTTON_ROOM: f32 = 24.0 + 2.0;
/// A narrow bar: the tabs cannot all fit even at their narrowest.
const NARROW: f32 = 300.0;
/// Past `Motion.fast` (90 ms), the hover's fade.
const AFTER_FADE: Duration = Duration::from_millis(150);
/// Past a menu's rise.
const OPENED: Duration = Duration::from_millis(300);

/// Two turns of the loop: a change handler is seen in the next one.
fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}

fn rgba(colour: slint::Color) -> [u8; 4] {
    [colour.red(), colour.green(), colour.blue(), colour.alpha()]
}

fn drive(name: &str, label: &str, state: DriveScanState, used: f32) -> Drive {
    Drive {
        kind: DriveKind::Fixed,
        name: name.into(),
        label: label.into(),
        file_system: "NTFS".into(),
        fast: true,
        used,
        total: 100.0,
        used_text: format!("{used} GB").into(),
        total_text: "100 GB".into(),
        state,
        ..Default::default()
    }
}

/// Start (0), C: (1), D: paused (2), E: scanning (3), a folder (4), a network path (5).
fn tabs() -> Vec<Drive> {
    vec![
        drive("C:", "Windows", DriveScanState::Scanned, 50.0),
        drive("D:", "Data", DriveScanState::LivePaused, 50.0),
        Drive {
            kind: DriveKind::Removable,
            progress: 0.42,
            progress_text: "42.0%".into(),
            ..drive("E:", "USB", DriveScanState::Scanning, 10.0)
        },
        Drive {
            kind: DriveKind::Folder,
            path: "D:\\Projects\\emu-dome".into(),
            closable: true,
            used_text: "12.3 GB".into(),
            total_text: "".into(),
            ..drive("emu-dome", "", DriveScanState::Scanned, 0.0)
        },
        Drive {
            kind: DriveKind::Network,
            path: "\\\\nas\\foto".into(),
            closable: true,
            ..drive("foto", "", DriveScanState::NotScanned, 0.0)
        },
    ]
}

/// One test: the headless platform is installed once per thread.
#[test]
fn drive_tabs_choose_close_and_overflow() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitDriveTabsHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    drives::install(&harness);
    harness.set_tabs(ModelRc::new(VecModel::from(tabs())));
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);
    let theme = harness.global::<Theme>();
    let ground = |headless: &Headless, x: f32| headless.pixel(x as usize, GROUND_Y as usize);

    // C: is current: it takes `bg`; Start, before it, keeps the bar's ground.
    assert_eq!(harness.get_current_index(), 1);
    let c_x = harness.get_current_x();
    assert!(c_x > 0.0, "Start comes first");
    assert_eq!(
        ground(&headless, c_x + GROUND_DX),
        rgba(theme.get_bg()),
        "the current tab joins the toolbar"
    );
    assert_eq!(
        ground(&headless, GROUND_DX),
        rgba(theme.get_frame()),
        "a tab at rest has no fill"
    );

    // A hovered tab takes `control-pressed`.
    headless.hover(GROUND_DX, MIDDLE_Y);
    headless.wait(AFTER_FADE);
    assert_eq!(
        ground(&headless, GROUND_DX),
        rgba(theme.get_control_pressed()),
        "hover"
    );

    // C:'s bar: its first half `bar-fill`; D:'s, paused, `ink-faint`.
    let bar_start = |x: f32, width: f32| x + width - PAD_X - USAGE_W;
    let c_bar = bar_start(c_x, harness.get_current_width());
    assert_eq!(
        headless.pixel((c_bar + 3.0) as usize, MIDDLE_Y as usize),
        rgba(theme.get_bar_fill())
    );

    // A click chooses Start and gives the bar the focus.
    headless.click(GROUND_DX, MIDDLE_Y);
    settle(&mut headless);
    assert_eq!(harness.get_current_index(), 0);
    assert_eq!(harness.get_said(), "selected 0");
    assert!(harness.get_tabs_focused());

    // ← → Home End, going round.
    headless.press_key(Key::LeftArrow);
    assert_eq!(
        harness.get_current_index(),
        5,
        "← from the first goes round to the last"
    );
    headless.press_key(Key::RightArrow);
    assert_eq!(
        harness.get_current_index(),
        0,
        "→ from the last goes round to Start"
    );
    headless.press_key(Key::End);
    assert_eq!(harness.get_current_index(), 5);
    headless.press_key(Key::Home);
    assert_eq!(harness.get_current_index(), 0);
    headless.press_key(Key::RightArrow);
    headless.press_key(Key::RightArrow);
    assert_eq!(harness.get_current_index(), 2);
    settle(&mut headless);
    let d_bar = bar_start(harness.get_current_x(), harness.get_current_width());
    assert_eq!(
        headless.pixel((d_bar + 3.0) as usize, MIDDLE_Y as usize),
        rgba(theme.get_ink_faint()),
        "live updates paused: the bar is faint"
    );

    // From the keyboard the current tab says its tooltip at once; Esc puts it away.
    assert_eq!(
        harness.get_tooltip_index(),
        2,
        "the tooltip shows on keyboard focus"
    );
    headless.press_key(Key::Escape);
    settle(&mut headless);
    assert_eq!(harness.get_tooltip_index(), -1, "Esc puts it away");

    // The window's keys, from its content.
    harness.invoke_focus_content();
    headless.press_key_with(Key::Control, Key::Tab);
    assert_eq!(harness.get_current_index(), 3, "Ctrl+Tab: the next tab");
    headless.chord(&[Key::Control, Key::Shift], &SharedString::from(Key::Tab));
    assert_eq!(
        harness.get_current_index(),
        2,
        "Ctrl+Shift+Tab: the previous one"
    );
    headless.press_key_with(Key::Control, Key::PageDown);
    headless.press_key_with(Key::Control, Key::PageDown);
    assert_eq!(harness.get_current_index(), 4, "Ctrl+PgDn");
    headless.press_key_with(Key::Control, Key::PageUp);
    assert_eq!(harness.get_current_index(), 3, "Ctrl+PgUp");

    // Ctrl+W on a drive's tab asks nothing; on the folder's it asks to close it, as Ctrl+F4 does.
    headless.press_text_with(Key::Control, "w");
    assert_eq!(
        harness.get_said(),
        "selected 3",
        "a drive's tab never closes"
    );
    headless.press_key_with(Key::Control, Key::Tab);
    headless.press_text_with(Key::Control, "w");
    assert_eq!(harness.get_said(), "close 4");
    headless.press_key_with(Key::Control, Key::Tab);
    headless.press_key_with(Key::Control, Key::F4);
    assert_eq!(harness.get_said(), "close 5", "Ctrl+F4 closes too");

    // Ctrl+Shift+T asks to reopen; Ctrl+T opens the «+» menu, Esc closes it.
    headless.chord(&[Key::Control, Key::Shift], "T");
    assert_eq!(harness.get_said(), "reopen");
    headless.press_text_with(Key::Control, "t");
    headless.wait(OPENED);
    assert!(harness.get_picker_open(), "Ctrl+T opens the «+» menu");
    headless.press_key(Key::Escape);
    headless.wait(OPENED);
    assert!(!harness.get_picker_open());

    // The pointer: the network path's `x`, then a middle click on the folder's tab; a drive's tab ignores both.
    settle(&mut headless);
    let close_x = harness.get_current_x() + harness.get_current_width() - CLOSE_PAD - CLOSE / 2.0;
    headless.click(close_x, MIDDLE_Y);
    assert_eq!(
        harness.get_said(),
        "close 5",
        "the `x` asks to close its tab"
    );
    harness.set_current_index(4);
    settle(&mut headless);
    headless.middle_click(harness.get_current_x() + PAD_X + 4.0, MIDDLE_Y);
    assert_eq!(harness.get_said(), "close 4", "a middle click closes a tab");
    headless.click(c_x + PAD_X, MIDDLE_Y);
    headless.middle_click(c_x + PAD_X, MIDDLE_Y);
    assert_eq!(
        harness.get_said(),
        "selected 1",
        "a drive's tab does not close"
    );

    // Narrow: the «⋯» shows, and the last tab chosen slides whole into view.
    harness.set_bar_width(NARROW);
    settle(&mut headless);
    assert!(
        harness.get_overflowing(),
        "the tabs do not fit: the «⋯» menu shows"
    );
    harness.invoke_focus_content();
    headless.press_key_with(Key::Control, Key::PageUp);
    headless.press_key_with(Key::Control, Key::PageUp);
    settle(&mut headless);
    assert_eq!(harness.get_current_index(), 5);
    let strip = harness.get_tabs_width() - 2.0 * BUTTON_ROOM;
    assert!(harness.get_tabs_width() <= NARROW);
    assert!(
        harness.get_current_x() >= 0.0,
        "the current tab's start is in view"
    );
    assert!(
        harness.get_current_x() + harness.get_current_width() <= strip + 0.5,
        "its end is in view, before the «⋯» and the «+»"
    );
}
