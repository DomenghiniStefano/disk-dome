//! The main window off screen (`crates/ui/ui/app.slint`, `src/main_window.rs`, `docs/screens.md` § 2.1, § 2.2), fed a
//! fake PC through the same functions as the real one: the local drives become tabs and the network drive waits in the
//! «+» menu; the recommended drive's tab is current, with one call to action whose hero asks Rust to scan that drive,
//! and every other drive in a row of its own; Start shows every drive as a card with one primary button; the section
//! bar shows only once a drive is scanned; a network drive opened from «+» gets a closable tab and goes back when it
//! closes; Tab goes from the title bar's tabs to «+», to the toolbar's «⋯» (the app menu, every entry there) and into
//! the content; the content fills the room between the bars at both window extremes, in both themes and densities, and
//! nothing is cut at the bottom.
//!
//! `DISKDOME_KIT_SHOTS=<folder>` also saves Start and the call to action at 960 × 600 and 1920 × 1080, dark and light,
//! normal and compact, for a look.

#![cfg(feature = "kit")]

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use diskdome_platform::VolumeSpace;
use diskdome_platform::volumes::{Volume, VolumeKind};
use diskdome_ui::generated::{
    Drive, DriveScanState, DrivesApi, MainWindow, Size, Theme, ThemeMode,
};
use diskdome_ui::main_window;
use dome_ui_headless::Headless;
use i_slint_backend_testing::{AccessibleRole, ElementHandle, ElementQuery};
use slint::platform::Key;
use slint::{ComponentHandle, Model};

/// The window's smallest and a large size (§ 2.1: 1280 × 800 at first, never under 960 × 600).
const SMALL: (u32, u32) = (960, 600);
const LARGE: (u32, u32) = (1920, 1080);
/// Past a menu's rise and the colours' fades.
const OPENED: Duration = Duration::from_millis(300);
/// Into a button from its start, past its rounded corner and before its icon or text: its fill.
const FILL_DX: f32 = 2.0;

/// `table_cells::GIB` as a volume's `u64` bytes.
const GIB: u64 = diskdome_ui::table_cells::GIB as u64;

/// A content screen as the test finds it: its tab, its title (the empty state's accessible name), the label of its
/// lowest control, and the name of its shots.
struct Screen {
    current: i32,
    title: &'static str,
    last: &'static str,
    shot: &'static str,
}

/// Start ends with the scan mode's «Change», the call with «Scan a folder…».
const START: Screen = Screen {
    current: 0,
    title: "What do you want to analyze?",
    last: "Change",
    shot: "start",
};
const CALL_ON_C: Screen = Screen {
    current: 1,
    title: "Find out what takes up space on C:",
    last: "Scan a folder…",
    shot: "call",
};
/// The same in Italian, longer.
const START_IT: Screen = Screen {
    current: 0,
    title: "Cosa vuoi analizzare?",
    last: "Cambia",
    shot: "start-it",
};
const CALL_ON_C_IT: Screen = Screen {
    current: 1,
    title: "Scopri cosa occupa spazio su C:",
    last: "Analizza una cartella…",
    shot: "call-it",
};

fn volume(
    kind: VolumeKind,
    name: &str,
    label: &str,
    file_system: &str,
    used: u64,
    total: u64,
) -> Volume {
    Volume {
        kind,
        name: name.to_owned(),
        label: label.to_owned(),
        file_system: file_system.to_owned(),
        space: Some(VolumeSpace {
            capacity: total * GIB,
            free: (total - used) * GIB,
            free_to_user: (total - used) * GIB,
        }),
        system: name == "C:",
    }
}

/// A PC with the system drive half full, a data drive, a USB stick and a network drive.
fn this_pc() -> Vec<Volume> {
    vec![
        volume(VolumeKind::Fixed, "C:", "Windows", "NTFS", 476, 953),
        volume(VolumeKind::Fixed, "D:", "Dati", "NTFS", 1210, 1863),
        volume(VolumeKind::Removable, "E:", "USB", "exFAT", 12, 58),
        volume(VolumeKind::Network, "Z:", "foto", "NTFS", 2900, 3725),
    ]
}

fn save_shot(headless: &Headless, name: &str) {
    let Some(folder) = std::env::var_os("DISKDOME_KIT_SHOTS") else {
        return;
    };
    let path = PathBuf::from(folder).join(format!("main-window-{name}.bmp"));
    std::fs::write(&path, headless.bmp()).expect("the shots folder is writable");
}

/// Two turns of the loop: a change handler is seen in the next one.
fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}

fn named(window: &MainWindow, label: &str, role: AccessibleRole) -> Vec<ElementHandle> {
    ElementQuery::from_root(window)
        .match_accessible_role(role)
        .match_accessible_label(label)
        .find_all()
}

/// The menu button named `label`: a `MenuButton`'s root and its inner button both carry the name, and only the root
/// says it opens a menu.
fn menu_button(window: &MainWindow, label: &str) -> ElementHandle {
    ElementQuery::from_root(window)
        .match_accessible_role(AccessibleRole::Button)
        .match_accessible_label(label)
        .match_predicate(|button| button.accessible_expandable() == Some(true))
        .find_first()
        .unwrap_or_else(|| panic!("a menu button «{label}»"))
}

/// Where the keyboard focus is, told by what a key does there.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stop {
    /// → chooses the next tab.
    Tabs,
    /// ↓ opens «+».
    Picker,
    /// ↓ opens the app menu, which holds every entry of § 6.19, each disabled.
    AppMenu,
    /// Space on Start's first card asks to scan.
    Content,
    Unknown,
}

/// More Tabs than the stops before the content: a `MenuButton` may take two (its key scope and its button).
const TAB_LIMIT: usize = 8;

/// The app menu's entries (§ 6.19) that exist before their cards.
const APP_MENU: [&str; 7] = [
    "Export…",
    "Command palette",
    "Keyboard shortcuts",
    "Settings",
    "Help",
    "Report a problem",
    "About DiskDome",
];

/// Which stop holds the focus on Start, leaving the window as it was (Start current, menus closed).
fn probe(headless: &mut Headless, window: &MainWindow, scans: &RefCell<Vec<String>>) -> Stop {
    let api = window.global::<DrivesApi>();
    headless.press_key(Key::RightArrow);
    settle(headless);
    if api.get_current_index() != 0 {
        headless.press_key(Key::LeftArrow);
        headless.wait(OPENED);
        return Stop::Tabs;
    }
    headless.press_key(Key::DownArrow);
    headless.wait(OPENED);
    let picker = menu_button(window, "Open a drive or folder").accessible_expanded() == Some(true);
    let app_menu = menu_button(window, "More").accessible_expanded() == Some(true);
    if app_menu {
        for entry in APP_MENU {
            let rows = named(window, entry, AccessibleRole::ListItem);
            assert_eq!(rows.len(), 1, "the app menu holds «{entry}»");
            assert_eq!(
                rows[0].accessible_enabled(),
                Some(false),
                "«{entry}» waits for its card"
            );
        }
    }
    if picker || app_menu {
        headless.press_key(Key::Escape);
        headless.wait(OPENED);
        return if picker { Stop::Picker } else { Stop::AppMenu };
    }
    let asked = scans.borrow().len();
    headless.press_key(Key::Space);
    settle(headless);
    if scans.borrow().len() > asked {
        Stop::Content
    } else {
        Stop::Unknown
    }
}

fn one(window: &MainWindow, label: &str, role: AccessibleRole) -> ElementHandle {
    let found = named(window, label, role);
    assert_eq!(found.len(), 1, "one {role:?} «{label}»");
    found.into_iter().next().expect("one element")
}

fn centre(element: &ElementHandle) -> (f32, f32) {
    let at = element.absolute_position();
    let size = element.size();
    (at.x + size.width / 2.0, at.y + size.height / 2.0)
}

fn rgba(colour: slint::Color) -> [u8; 4] {
    [colour.red(), colour.green(), colour.blue(), colour.alpha()]
}

/// A button filled with the accent, at rest or under the pointer: the screen's primary one.
fn is_primary(headless: &Headless, window: &MainWindow, button: &ElementHandle) -> bool {
    let at = button.absolute_position();
    let size = button.size();
    let fill = headless.pixel(
        (at.x + FILL_DX) as usize,
        (at.y + size.height / 2.0) as usize,
    );
    let theme = window.global::<Theme>();
    [
        theme.get_accent(),
        theme.get_accent_hover(),
        theme.get_accent_pressed(),
    ]
    .into_iter()
    .any(|accent| fill == rgba(accent))
}

/// The screen takes the whole room between the toolbar and the status bar, and its lowest control is not cut at the
/// bottom.
fn check_fills(window: &MainWindow, screen: &Screen, (width, height): (u32, u32), shot: &str) {
    let size = window.global::<Size>();
    let content = one(window, screen.title, AccessibleRole::Groupbox);
    let top = content.absolute_position().y;
    let bottom = top + content.size().height;
    assert_eq!(
        top,
        size.get_titlebar() + size.get_toolbar(),
        "{shot}: the content starts under the toolbar"
    );
    assert_eq!(
        bottom,
        height as f32 - size.get_statusbar(),
        "{shot}: the content reaches the status bar"
    );
    assert_eq!(
        content.size().width,
        width as f32,
        "{shot}: the content is as wide as the window"
    );
    let last = one(window, screen.last, AccessibleRole::Button);
    assert!(
        last.absolute_position().y + last.size().height <= bottom,
        "{shot}: «{}» is not cut",
        screen.last
    );
}

/// The screen at both extremes, in both themes and densities: it fills the room and nothing is cut.
fn check_every_look(headless: &mut Headless, window: &MainWindow, screens: &[Screen]) {
    for (mode, compact, look) in [
        (ThemeMode::Dark, false, "dark-normal"),
        (ThemeMode::Light, false, "light-normal"),
        (ThemeMode::Dark, true, "dark-compact"),
        (ThemeMode::Light, true, "light-compact"),
    ] {
        window.global::<Theme>().set_mode(mode);
        window.global::<Size>().set_compact(compact);
        for extreme in [SMALL, LARGE] {
            headless.resize(extreme.0, extreme.1);
            // The same size as before draws nothing new into the new buffer.
            headless.request_redraw();
            for screen in screens {
                window
                    .global::<DrivesApi>()
                    .set_current_index(screen.current);
                headless.wait(OPENED);
                let shot = format!("{}-{look}-{}x{}", screen.shot, extreme.0, extreme.1);
                check_fills(window, screen, extreme, &shot);
                save_shot(headless, &shot);
            }
        }
    }
}

#[test]
fn the_main_window_shows_this_pcs_drives() {
    let mut headless = Headless::install(SMALL.0, SMALL.1).expect("the headless platform");
    let window = MainWindow::new().expect("the main window");
    slint::select_bundled_translation("en").expect("English is the source");
    main_window::install(&window);
    let scans: Rc<RefCell<Vec<String>>> = Rc::default();
    let heard = scans.clone();
    let api = window.global::<DrivesApi>();
    // The real answer only logs: the test listens in its place.
    api.on_scan_requested(move |drive| heard.borrow_mut().push(drive.name.to_string()));
    main_window::show_volumes(&window, &this_pc());
    window.show().expect("shown");
    headless.wait(OPENED);

    // The local drives are tabs, the network drive waits in «+», and C:, the system drive, is current.
    let names = |model: slint::ModelRc<Drive>| -> Vec<String> {
        model.iter().map(|drive| drive.name.to_string()).collect()
    };
    assert_eq!(names(api.get_tabs()), ["C:", "D:", "E:"]);
    assert_eq!(names(api.get_picker_drives()), ["Z:"]);
    assert_eq!(api.get_recommended(), "C:");
    assert_eq!(api.get_current_index(), 1, "C:'s tab");

    // C: not scanned yet: one call to action, its hero the only primary button, asking to scan C:.
    let hero = one(&window, "Scan C:", AccessibleRole::Button);
    assert!(is_primary(&headless, &window, &hero), "the hero is primary");
    for other in ["Scan D:", "Scan E:", "Scan Z:"] {
        assert!(
            !is_primary(
                &headless,
                &window,
                &one(&window, other, AccessibleRole::Button)
            ),
            "{other} is not primary"
        );
    }
    assert!(
        named(&window, "Sections", AccessibleRole::TabList).is_empty(),
        "no section bar before a scan"
    );
    let (x, y) = centre(&hero);
    headless.click(x, y);
    settle(&mut headless);
    let (x, y) = centre(&one(&window, "Scan Z:", AccessibleRole::Button));
    headless.click(x, y);
    settle(&mut headless);
    assert_eq!(
        *scans.borrow(),
        ["C:", "Z:"],
        "each «Scan» asks for its own drive"
    );
    check_fills(&window, &CALL_ON_C, SMALL, "call");

    // A scanned drive shows the section bar.
    let c = api.get_tabs().row_data(0).expect("C:");
    api.get_tabs().set_row_data(
        0,
        Drive {
            state: DriveScanState::Scanned,
            ..c.clone()
        },
    );
    settle(&mut headless);
    assert!(
        !named(&window, "Sections", AccessibleRole::TabList).is_empty(),
        "the section bar once scanned"
    );
    api.get_tabs().set_row_data(0, c);
    settle(&mut headless);

    // Start: every drive as a card, the recommended one's action the only primary button.
    api.set_current_index(0);
    headless.wait(OPENED);
    for card in ["Windows (C:)", "Dati (D:)", "USB (E:)", "foto (Z:)"] {
        assert_eq!(
            named(&window, card, AccessibleRole::Groupbox).len(),
            1,
            "{card}'s card"
        );
    }
    let actions = named(&window, "Scan", AccessibleRole::Button);
    assert_eq!(actions.len(), 4, "one «Scan» per card");
    let primary: Vec<bool> = actions
        .iter()
        .map(|action| is_primary(&headless, &window, action))
        .collect();
    assert_eq!(
        primary,
        [true, false, false, false],
        "only C:'s card holds the primary button"
    );
    let (x, y) = centre(&actions[1]);
    headless.click(x, y);
    settle(&mut headless);
    assert_eq!(
        scans.borrow().last().map(String::as_str),
        Some("D:"),
        "a card asks for its drive"
    );
    check_fills(&window, &START, SMALL, "start");

    // A network drive opened from «+» gets a closable tab and is current; closed, it goes back to «+».
    api.invoke_drive_chosen(0);
    settle(&mut headless);
    assert_eq!(names(api.get_tabs()), ["C:", "D:", "E:", "Z:"]);
    assert!(
        api.get_tabs().row_data(3).expect("Z:").closable,
        "a network tab closes"
    );
    assert_eq!(api.get_picker_drives().row_count(), 0, "«+» holds no drive");
    assert_eq!(api.get_current_index(), 4);
    api.invoke_close_requested(4);
    settle(&mut headless);
    assert_eq!(names(api.get_tabs()), ["C:", "D:", "E:"]);
    assert_eq!(names(api.get_picker_drives()), ["Z:"]);
    assert!(!api.get_picker_drives().row_data(0).expect("Z:").closable);
    assert_eq!(api.get_current_index(), 3, "the tab before it");
    api.invoke_close_requested(1);
    assert_eq!(
        names(api.get_tabs()),
        ["C:", "D:", "E:"],
        "a drive's tab never closes"
    );

    // Tab order from Start: the title bar's tabs, «+», the toolbar's «⋯» (the app menu, every entry there and waiting
    // for its card), then the content, C:'s card first.
    api.set_current_index(0);
    headless.wait(OPENED);
    let mut order = Vec::new();
    for _ in 0..TAB_LIMIT {
        headless.press_key(Key::Tab);
        settle(&mut headless);
        let stop = probe(&mut headless, &window, &scans);
        if order.last() != Some(&stop) {
            order.push(stop);
        }
        if stop == Stop::Content {
            break;
        }
    }
    assert_eq!(
        order,
        [Stop::Tabs, Stop::Picker, Stop::AppMenu, Stop::Content]
    );
    assert_eq!(
        scans.borrow().last().map(String::as_str),
        Some("C:"),
        "the content starts at C:'s card"
    );

    // Both extremes, both themes, both densities, in English and in Italian, whose words are longer.
    check_every_look(&mut headless, &window, &[START, CALL_ON_C]);
    slint::select_bundled_translation("it").expect("Italian is bundled");
    check_every_look(&mut headless, &window, &[START_IT, CALL_ON_C_IT]);
    assert_eq!(
        named(&window, "Analizza C:", AccessibleRole::Button).len(),
        1,
        "the hero in Italian"
    );
    slint::select_bundled_translation("en").expect("English is the source");
}
