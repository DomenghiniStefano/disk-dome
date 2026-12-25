//! The Kit's «Views and operations» sections driven off screen as the owner drives them in the real Kit window
//! (`docs/slint.md` › The Kit, `crates/ui/ui/components/view-switch.slint`,
//! `crates/ui/ui/components/action-progress.slint`), inside the Kit's scrolling page, over the fake queue of
//! `src/kit_operations.rs`: the Kit's search brings each live section up; a click, Ctrl+Alt+1 and the arrows choose a
//! layout; the queue's buttons start, advance, finish, fail and stop operations; the item opens its popup by click and
//! keyboard, Esc closes it, «Stop» marks one stopping; each that ends raises its notice above the status bar; the item
//! leaves with the last one; at 960 × 600 the popup still opens and answers.
//!
//! `DISKDOME_KIT_SHOTS=<folder>` also saves the sections, the popup open, in both themes and densities at both sizes.

#![cfg(feature = "kit")]

use std::path::PathBuf;
use std::time::Duration;

use diskdome_ui::generated::{KitOperationsData, KitSearch, KitWindow, Size, Theme, ThemeMode};
use diskdome_ui::{kit, table_cells};
use dome_ui_headless::Headless;
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::platform::{Key, PointerEventButton};
use slint::{ComponentHandle, Model};

/// The Kit at its preferred size (`docs/slint.md` › Sizes and density: `window-w` × `window-h`), and the smallest
/// window (`window-min-w` × `window-min-h`).
const WIDE: (u32, u32) = (1280, 800);
const NARROW: (u32, u32) = (960, 600);
/// `docs/slint.md` › Sizes and density at normal density: a control; a point inside the Kit's search field past its
/// padding.
const CONTROL: f32 = 28.0;
const INSIDE_X: f32 = 12.0;
/// The ViewSwitch's height in Explore's bar (`crates/ui/ui/components/view-switch.slint`) and its three equal segments.
const SWITCH_H: f32 = 22.0;
const SEGMENTS: f32 = 3.0;
/// The status bar's height (`docs/slint.md` › Sizes and density).
const STATUSBAR: f32 = 24.0;
/// Past a popup's or a notice's rise (`Motion.base`), with room for a busy machine.
const OPENED: Duration = Duration::from_millis(400);
/// «Advance» steps an operation by a quarter of its total: the move (1.2 of 4.2 GB) ends on the third.
const STEPS_TO_END_THE_MOVE: usize = 3;
/// The stack the Kit is built on, as in `tests/kit_headless.rs`.
const KIT_STACK: usize = 8 << 20;

fn save_shot(headless: &Headless, name: &str) {
    let Some(folder) = std::env::var_os("DISKDOME_KIT_SHOTS") else {
        return;
    };
    let path = PathBuf::from(folder).join(format!("kit-views-{name}.bmp"));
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

/// A click on the only button a screen reader finds named `label`, where the pointer would land.
fn press(headless: &mut Headless, kit: &KitWindow, label: &str) {
    let found: Vec<ElementHandle> = ElementHandle::find_by_accessible_label(kit, label)
        .filter(|element| element.accessible_role() == Some(AccessibleRole::Button))
        .collect();
    assert_eq!(found.len(), 1, "one button is named {label}");
    found[0].mock_single_click(PointerEventButton::Left);
    settle(headless);
}

fn went(kit: &KitWindow) -> String {
    kit.global::<KitOperationsData>().get_went().to_string()
}

fn running(kit: &KitWindow) -> usize {
    kit.global::<KitOperationsData>()
        .get_operations()
        .row_count()
}

fn click_item(headless: &mut Headless, kit: &KitWindow) {
    let at = kit.get_views_item_at();
    headless.click(
        at.x + kit.get_views_item_width() / 2.0,
        at.y + STATUSBAR / 2.0,
    );
    settle(headless);
}

/// One test: the headless platform is installed once per thread.
#[test]
fn the_kit_views_and_operations_answer_a_users_gestures() {
    std::thread::Builder::new()
        .name("kit".into())
        .stack_size(KIT_STACK)
        .spawn(views)
        .expect("the Kit's thread starts")
        .join()
        .expect("the Kit's checks pass");
}

fn views() {
    let mut headless = Headless::install(WIDE.0, WIDE.1).expect("headless platform");
    let kit = kit::open().expect("the Kit compiles");
    // The components' words and figures are checked in English whatever the PC's language is (a language is chosen
    // once a component exists); the figures' separators are read again after it.
    slint::select_bundled_translation("en").expect("English is the source");
    table_cells::follow_language(&kit);
    kit.show().expect("the Kit shows off screen");
    settle(&mut headless);

    // The layouts: «Both» first; a click on the last segment; Ctrl+Alt+1 from the bar; the arrow.
    search(&mut headless, &kit, "ViewSwitch · live");
    assert_eq!(kit.get_views_current(), "both");
    let at = kit.get_views_switch_at();
    let segment = kit.get_views_switch_width() / SEGMENTS;
    headless.click(at.x + segment * (SEGMENTS - 0.5), at.y + SWITCH_H / 2.0);
    settle(&mut headless);
    assert_eq!(kit.get_views_current(), "map", "a click chooses");
    headless.chord(&[Key::Control, Key::Alt], "1");
    settle(&mut headless);
    assert_eq!(kit.get_views_current(), "table", "Ctrl+Alt+1 chooses");
    headless.press_key(Key::RightArrow);
    settle(&mut headless);
    assert_eq!(kit.get_views_current(), "both", "the arrow chooses");
    save_shot(&headless, "switch-1280");

    // The queue starts with a move and a delete; a scan joins it.
    search(&mut headless, &kit, "ActionProgress · live");
    assert_eq!(running(&kit), 2);
    assert!(kit.get_views_item_width() > 0.0, "the item shows");
    press(&mut headless, &kit, "Start a scan");
    assert_eq!(running(&kit), 3);
    assert_eq!(
        ElementHandle::find_by_accessible_label(&kit, "3 operations")
            .filter(|element| element.accessible_role() == Some(AccessibleRole::Button))
            .count(),
        2,
        "the live and the narrow bars' items say how many"
    );

    // The popup: a click opens it, Esc closes it, Enter on the item opens it again.
    click_item(&mut headless, &kit);
    assert!(kit.get_views_popup_open(), "a click opens");
    headless.wait(OPENED);
    save_shot(&headless, "popup-1280");
    headless.press_key(Key::Escape);
    settle(&mut headless);
    assert!(!kit.get_views_popup_open(), "Esc closes");
    headless.press_key(Key::Return);
    settle(&mut headless);
    assert!(kit.get_views_popup_open(), "Enter on the item opens");

    // «Stop» on the scan (the last row): it reads «Stopping…» until the next step ends it.
    let stops: Vec<ElementHandle> = ElementHandle::find_by_accessible_label(&kit, "Stop")
        .filter(|element| element.accessible_role() == Some(AccessibleRole::Button))
        .collect();
    assert_eq!(stops.len(), 3, "one «Stop» per operation");
    stops[2].mock_single_click(PointerEventButton::Left);
    settle(&mut headless);
    assert_eq!(went(&kit), "stop 10: «Advance» ends it");
    assert_eq!(
        ElementHandle::find_by_accessible_label(&kit, "Stopping…").count(),
        1
    );
    headless.press_key(Key::Escape);
    settle(&mut headless);

    // «Advance»: the stopped scan leaves with its notice; on the third step the move ends with its own.
    press(&mut headless, &kit, "Advance");
    assert_eq!(running(&kit), 2, "the stopped scan left");
    headless.wait(OPENED);
    assert_eq!(kit.get_views_notice(), "Stopped. What was done stays done.");
    for _ in 1..STEPS_TO_END_THE_MOVE {
        press(&mut headless, &kit, "Advance");
    }
    headless.wait(OPENED);
    assert_eq!(running(&kit), 1, "the move ended");
    assert_eq!(kit.get_views_notice(), "3 items moved to D:\\Archive");

    // «Fail one»: the delete leaves with a failure that stays until closed.
    press(&mut headless, &kit, "Fail one");
    headless.wait(OPENED);
    assert_eq!(running(&kit), 0);
    assert_eq!(
        kit.get_views_item_width(),
        0.0,
        "the item leaves with the last one"
    );
    assert_eq!(
        kit.get_views_notice(),
        "Could not move 2 items: access denied."
    );
    save_shot(&headless, "failed-1280");

    // «Finish one» with nothing running raises nothing; «Stop all» marks every one stopping.
    press(&mut headless, &kit, "Finish one");
    assert_eq!(running(&kit), 0);
    press(&mut headless, &kit, "Start a move");
    press(&mut headless, &kit, "Start a delete");
    press(&mut headless, &kit, "Stop all");
    click_item(&mut headless, &kit);
    assert_eq!(
        ElementHandle::find_by_accessible_label(&kit, "Stopping…").count(),
        2,
        "both stopping"
    );
    headless.press_key(Key::Escape);
    settle(&mut headless);
    press(&mut headless, &kit, "Advance");
    assert_eq!(running(&kit), 0, "both stopped");

    // The smallest window: the popup still opens and its «Stop» answers.
    press(&mut headless, &kit, "Start a move");
    press(&mut headless, &kit, "Start a scan");
    headless.resize(NARROW.0, NARROW.1);
    settle(&mut headless);
    assert!(
        kit.get_views_item_at().y + STATUSBAR <= NARROW.1 as f32,
        "the live status bar is in the window"
    );
    click_item(&mut headless, &kit);
    assert!(kit.get_views_popup_open());
    headless.wait(OPENED);
    save_shot(&headless, "popup-960");
    let stops: Vec<ElementHandle> = ElementHandle::find_by_accessible_label(&kit, "Stop")
        .filter(|element| element.accessible_role() == Some(AccessibleRole::Button))
        .collect();
    stops[0].mock_single_click(PointerEventButton::Left);
    settle(&mut headless);
    assert!(went(&kit).starts_with("stop "), "«Stop» answers at 960");
    headless.press_key(Key::Escape);
    settle(&mut headless);
    headless.resize(WIDE.0, WIDE.1);
    settle(&mut headless);

    // For a look: both sections, the popup open, in both themes and densities, at both sizes.
    if std::env::var_os("DISKDOME_KIT_SHOTS").is_some() {
        let query = kit.global::<KitSearch>();
        query.set_regex(true);
        query.set_query("ViewSwitch|ActionProgress".into());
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
        query.set_query("ActionProgress · live".into());
        query.set_regex(false);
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
                click_item(&mut headless, &kit);
                headless.wait(OPENED);
                save_shot(&headless, &format!("popup-{name}-{width}"));
                headless.press_key(Key::Escape);
                settle(&mut headless);
            }
        }
    }
}
