//! The Kit's «Drives» sections driven off screen as the owner drives them in the real Kit window (`docs/slint.md` › The
//! Kit, `crates/ui/ui/components/drive-tabs.slint`, `crates/ui/ui/components/drive-picker.slint`,
//! `crates/ui/ui/components/drive-card.slint`), inside the Kit's scrolling page, over the fake PC of
//! `src/kit_drives.rs`: the Kit's search brings the live tabs up; a click and the arrows choose; Ctrl+W leaves a
//! drive's tab and closes a network path's, Ctrl+Shift+T brings it back; the USB drive is removed and plugged in again,
//! coming back with its tab, and removed while its tab is current; Ctrl+T opens the «+» menu and Enter opens its drive
//! in a tab; the scans advance to the end; the window narrows to 960 × 600 without the bar leaving it; a drive card's
//! action answers; a first scan has no earlier scan, a new one keeps it.
//!
//! `DISKDOME_KIT_SHOTS=<folder>` also saves the Kit's drives sections at both sizes, for a look.

#![cfg(feature = "kit")]

use std::path::PathBuf;
use std::time::Duration;

use diskdome_ui::generated::{
    Drive, DriveProblem, DriveScanState, KitDrivesData, KitSearch, KitWindow, Size, Theme,
    ThemeMode,
};
use diskdome_ui::kit;
use dome_ui_headless::Headless;
use slint::platform::Key;
use slint::{ComponentHandle, Model, SharedString};

/// The Kit at its preferred size (`docs/slint.md` › Sizes and density: `window-w` × `window-h`), and the smallest
/// window (`window-min-w` × `window-min-h`).
const WIDE: (u32, u32) = (1280, 800);
const NARROW: (u32, u32) = (960, 600);
/// `docs/slint.md` › Sizes and density at normal density: a control; the title bar (§ 2.1).
const CONTROL: f32 = 28.0;
const BAR: f32 = 32.0;
/// A point inside the Kit's search field, inside a tab past its padding, and inside a button.
const INSIDE_X: f32 = 12.0;
/// Inside a card: `card-pad` (10), then half its `control` action from its bottom.
const CARD_PAD: f32 = 10.0;
/// Past a menu's rise (`Motion.base`), with room for a busy machine.
const OPENED: Duration = Duration::from_millis(300);
/// The stack the Kit is built on, as in `tests/kit_headless.rs`.
const KIT_STACK: usize = 8 << 20;

fn save_shot(headless: &Headless, name: &str) {
    let Some(folder) = std::env::var_os("DISKDOME_KIT_SHOTS") else {
        return;
    };
    let path = PathBuf::from(folder).join(format!("kit-drives-{name}.bmp"));
    std::fs::write(&path, headless.bmp()).expect("the shots folder is writable");
}

/// Two turns of the loop: a timer or a change handler is seen in the next one.
fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}

fn search(headless: &mut Headless, kit: &KitWindow, query: &str) {
    headless.click(
        kit.get_search_at().x + INSIDE_X,
        kit.get_search_at().y + CONTROL / 2.0,
    );
    headless.frame();
    headless.press_text_with(Key::Control, "a");
    for c in query.chars() {
        headless.type_text(&c.to_string());
        headless.frame();
    }
    settle(headless);
    assert_eq!(kit.global::<KitSearch>().get_query(), query);
}

fn key(headless: &mut Headless, key: Key) {
    headless.press_key(key);
    settle(headless);
}

fn ctrl(headless: &mut Headless, text: &str) {
    headless.press_text_with(Key::Control, text);
    settle(headless);
}

/// The live tabs' names, Start left out.
fn names(kit: &KitWindow) -> Vec<String> {
    let data = kit.global::<KitDrivesData>();
    data.get_tabs()
        .iter()
        .map(|tab| tab.name.to_string())
        .collect()
}

fn went(kit: &KitWindow) -> String {
    kit.global::<KitDrivesData>().get_went().to_string()
}

fn current(kit: &KitWindow) -> i32 {
    kit.global::<KitDrivesData>().get_current_index()
}

fn click_button(headless: &mut Headless, at: slint::LogicalPosition) {
    headless.click(at.x + INSIDE_X, at.y + CONTROL / 2.0);
    settle(headless);
}

/// A click on the live bar's current tab: the focus goes to the bar.
fn focus_bar(headless: &mut Headless, kit: &KitWindow) {
    let at = kit.get_drives_at();
    headless.click(
        at.x + kit.get_drives_current_x() + INSIDE_X,
        at.y + BAR / 2.0,
    );
    settle(headless);
}

/// One test: the headless platform is installed once per thread.
#[test]
fn the_kit_drives_answer_a_users_gestures() {
    std::thread::Builder::new()
        .name("kit".into())
        .stack_size(KIT_STACK)
        .spawn(drives)
        .expect("the Kit's thread starts")
        .join()
        .expect("the Kit's checks pass");
}

fn drives() {
    let mut headless = Headless::install(WIDE.0, WIDE.1).expect("headless platform");
    let kit = kit::open().expect("the Kit compiles");
    kit.show().expect("the Kit shows off screen");
    settle(&mut headless);

    // The search brings the two DriveTabs sections up, the live one first.
    search(&mut headless, &kit, "DriveTabs");
    let at = kit.get_drives_at();
    assert!(
        at.y + BAR < WIDE.1 as f32,
        "the live tabs are in the window"
    );
    save_shot(&headless, "tabs-1280");
    assert_eq!(names(&kit), ["C:", "D:", "F:", "emu-dome", "musica"]);
    assert_eq!(current(&kit), 1);
    let rescanned = kit
        .global::<KitDrivesData>()
        .get_tabs()
        .row_data(1)
        .expect("D:'s tab");
    assert!(
        rescanned.has_scan,
        "D: is being scanned again: it keeps its bar"
    );
    let scanning: Vec<bool> = kit
        .global::<KitDrivesData>()
        .get_state_tabs()
        .iter()
        .filter(|tab| tab.state == DriveScanState::Scanning)
        .map(|tab| tab.has_scan)
        .collect();
    assert_eq!(
        scanning,
        [true, false],
        "the states show a new scan and a first one"
    );

    // A click on Start chooses it, and the arrows walk from there, going round.
    headless.click(at.x + INSIDE_X, at.y + BAR / 2.0);
    settle(&mut headless);
    assert_eq!((current(&kit), went(&kit).as_str()), (0, "Selected Start"));
    key(&mut headless, Key::RightArrow);
    key(&mut headless, Key::RightArrow);
    assert_eq!(current(&kit), 2);
    key(&mut headless, Key::LeftArrow);
    key(&mut headless, Key::LeftArrow);
    key(&mut headless, Key::LeftArrow);
    assert_eq!(current(&kit), 5, "← from Start goes round to the last tab");

    // Ctrl+W closes the network path's tab; the one before takes its place; Ctrl+Shift+T brings it back.
    ctrl(&mut headless, "w");
    assert_eq!(names(&kit), ["C:", "D:", "F:", "emu-dome"]);
    assert_eq!((current(&kit), went(&kit).as_str()), (4, "Closed musica"));
    headless.chord(&[Key::Control, Key::Shift], "T");
    settle(&mut headless);
    assert_eq!(names(&kit), ["C:", "D:", "F:", "emu-dome", "musica"]);
    assert_eq!(current(&kit), 5, "the tab reopened is the current one");
    // Back to as many tabs as before, each measured again into the new places: the last one is laid out last.
    assert!(
        kit.get_drives_current_x() > kit.get_drives_width() / 2.0,
        "the tabs are laid out again after a close and a reopen"
    );

    // Ctrl+W on a drive's tab closes nothing.
    key(&mut headless, Key::Home);
    key(&mut headless, Key::RightArrow);
    ctrl(&mut headless, "w");
    assert_eq!(names(&kit).len(), 5, "a drive's tab never closes");

    // The USB drive removed while its tab is not the current one: the tab goes. Plugged in again: its tab is back after
    // the drives', and the current tab is still the current one.
    click_button(&mut headless, kit.get_drives_usb_at());
    assert_eq!(names(&kit), ["C:", "D:", "emu-dome", "musica"]);
    assert_eq!(current(&kit), 1, "the current tab stays where it was");
    focus_bar(&mut headless, &kit);
    key(&mut headless, Key::End);
    assert_eq!(current(&kit), 4);
    click_button(&mut headless, kit.get_drives_usb_at());
    assert_eq!(names(&kit), ["C:", "D:", "F:", "emu-dome", "musica"]);
    assert_eq!(current(&kit), 5, "musica is still the current tab");
    let picker: Vec<SharedString> = kit
        .global::<KitDrivesData>()
        .get_picker_drives()
        .iter()
        .map(|drive| drive.name)
        .collect();
    assert_eq!(picker, ["E:", "Z:"], "a plugged drive does not wait in «+»");

    // Plugged in with D: current, the tab just before its place: D: is still the current one.
    click_button(&mut headless, kit.get_drives_usb_at());
    focus_bar(&mut headless, &kit);
    key(&mut headless, Key::Home);
    key(&mut headless, Key::RightArrow);
    key(&mut headless, Key::RightArrow);
    click_button(&mut headless, kit.get_drives_usb_at());
    assert_eq!(names(&kit), ["C:", "D:", "F:", "emu-dome", "musica"]);
    assert_eq!(current(&kit), 2, "a tab before the new one does not shift");

    // Ctrl+T opens the «+» menu on its first item; Enter opens E: in a tab, the current one.
    focus_bar(&mut headless, &kit);
    ctrl(&mut headless, "t");
    headless.wait(OPENED);
    save_shot(&headless, "picker-1280");
    key(&mut headless, Key::Return);
    headless.wait(OPENED);
    assert_eq!(names(&kit), ["C:", "D:", "F:", "emu-dome", "musica", "E:"]);
    assert_eq!(current(&kit), 6);

    // Removed while it is the current tab: it stays, says it is gone, and closes.
    focus_bar(&mut headless, &kit);
    key(&mut headless, Key::Home);
    for _ in 0..3 {
        key(&mut headless, Key::RightArrow);
    }
    assert_eq!(current(&kit), 3);
    click_button(&mut headless, kit.get_drives_usb_at());
    let usb = kit
        .global::<KitDrivesData>()
        .get_tabs()
        .row_data(2)
        .expect("the USB tab stays");
    assert_eq!((usb.problem, usb.closable), (DriveProblem::Gone, true));
    save_shot(&headless, "usb-gone-1280");
    focus_bar(&mut headless, &kit);
    ctrl(&mut headless, "w");
    assert_eq!(names(&kit), ["C:", "D:", "emu-dome", "musica", "E:"]);

    // D:'s scan, at 35 %, ends after three steps.
    for _ in 0..3 {
        click_button(&mut headless, kit.get_drives_advance_at());
    }
    let d = kit
        .global::<KitDrivesData>()
        .get_tabs()
        .row_data(1)
        .expect("D:'s tab");
    assert_eq!(d.state, DriveScanState::Scanned);

    // The smallest window: the bar stays in it, the page does not scroll sideways.
    headless.resize(NARROW.0, NARROW.1);
    settle(&mut headless);
    assert!(
        kit.get_drives_at().x + kit.get_drives_width() <= NARROW.0 as f32,
        "the live bar fits the smallest window"
    );
    assert_eq!(kit.get_page_x(), 0.0);
    save_shot(&headless, "tabs-960");
    headless.resize(WIDE.0, WIDE.1);
    settle(&mut headless);

    // A card's action: C: is not scanned, its «Scan» starts the scan.
    search(&mut headless, &kit, "DriveCard");
    let card = kit.get_drives_card_at();
    let height = kit.get_drives_card_height();
    assert!(
        card.y + height < WIDE.1 as f32,
        "the first card is in the window"
    );
    headless.click(
        card.x + CARD_PAD + INSIDE_X,
        card.y + height - CARD_PAD - CONTROL / 2.0,
    );
    settle(&mut headless);
    assert_eq!(went(&kit), "Scan Windows (C:)");
    let c = kit
        .global::<KitDrivesData>()
        .get_cards()
        .row_data(0)
        .expect("C:'s card");
    assert_eq!(c.state, DriveScanState::Scanning);
    save_shot(&headless, "cards-1280");

    // A first scan has no earlier one, however far it gets; a drive scanned before keeps it, scanned again.
    let data = kit.global::<KitDrivesData>();
    let first_card = || data.get_cards().row_data(0).expect("C:'s card");
    data.invoke_scans_advanced();
    assert!(first_card().progress > c.progress, "C:'s scan moved on");
    assert!(!first_card().has_scan, "still its first scan");
    for state in [DriveScanState::Released, DriveScanState::Stopped] {
        data.get_cards().set_row_data(
            0,
            Drive {
                state,
                has_scan: false,
                ..c.clone()
            },
        );
        data.invoke_card_scan_requested(0);
        assert_eq!(first_card().state, DriveScanState::Scanning);
        assert!(first_card().has_scan, "{state:?}, scanned again");
    }

    // For a look: every drives section in both themes and densities, at both sizes.
    if std::env::var_os("DISKDOME_KIT_SHOTS").is_some() {
        // The drive sections only (the treemap's title says «drive» too), then each theme and density once its colours
        // have faded in.
        let query = kit.global::<KitSearch>();
        query.set_regex(true);
        query.set_query("Drive(Tabs|Picker|Card)".into());
        for (mode, compact, name) in [
            (ThemeMode::Dark, false, "dark-normal"),
            (ThemeMode::Light, true, "light-compact"),
            (ThemeMode::Light, false, "light-normal"),
            (ThemeMode::Dark, true, "dark-compact"),
        ] {
            kit.global::<Theme>().set_mode(mode);
            kit.global::<Size>().set_compact(compact);
            for (width, height) in [WIDE, NARROW] {
                headless.resize(width, height);
                headless.wait(OPENED);
                save_shot(&headless, &format!("all-{name}-{width}"));
            }
        }
    }
}
