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

mod support;

use diskdome_ui::generated::{KitOperationsData, KitSearch, KitWindow};
use diskdome_ui::{kit, table_cells};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{named, press_button};
use dome_ui_headless::waits::{PAST_BASE, PAST_FAST};
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::platform::{Key, PointerEventButton};
use slint::{ComponentHandle, Model};
use support::kit::{LOOKS, on_kit_thread, show_sections, wear};

/// The Kit at its preferred size (`docs/slint.md` › Sizes and density: `window-w` × `window-h`), and the smallest
/// window (`window-min-w` × `window-min-h`).
const WIDE: (u32, u32) = (1280, 800);
const NARROW: (u32, u32) = (960, 600);
/// The ViewSwitch's height in Explore's bar (`crates/ui/ui/components/view-switch.slint`) and its three equal segments.
const SWITCH_H: f32 = 22.0;
const SEGMENTS: f32 = 3.0;
/// The status bar's height (`docs/slint.md` › Sizes and density).
const STATUSBAR: f32 = 24.0;
/// «Advance» steps an operation by a quarter of its total: the move (1.2 of 4.2 GB) ends on the third.
const STEPS_TO_END_THE_MOVE: usize = 3;

/// The prefix of this test's shots (`Headless::save_shot`).
const SHOTS: &str = "kit-views";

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
    headless.settle();
}

#[test]
fn the_kit_views_and_operations_answer_a_users_gestures() {
    on_kit_thread(views);
}

fn views() {
    let mut headless = Headless::install(WIDE.0, WIDE.1).expect("headless platform");
    let kit = kit::open().expect("the Kit compiles");
    // The components' words and figures are checked in English whatever the PC's language is (a language is chosen
    // once a component exists); the figures' separators are read again after it.
    slint::select_bundled_translation("en").expect("English is the source");
    table_cells::follow_language(&kit);
    kit.show().expect("the Kit shows off screen");
    headless.settle();

    // The layouts: «Both» first; a click on the last segment; Ctrl+Alt+1 from the bar; the arrow.
    show_sections(&mut headless, &kit, "ViewSwitch · live");
    assert_eq!(kit.get_views_current(), "both");
    let at = kit.get_views_switch_at();
    let segment = kit.get_views_switch_width() / SEGMENTS;
    headless.click(at.x + segment * (SEGMENTS - 0.5), at.y + SWITCH_H / 2.0);
    headless.settle();
    assert_eq!(kit.get_views_current(), "map", "a click chooses");
    headless.chord(&[Key::Control, Key::Alt], "1");
    headless.settle();
    assert_eq!(kit.get_views_current(), "table", "Ctrl+Alt+1 chooses");
    headless.press_key(Key::RightArrow);
    headless.settle();
    assert_eq!(kit.get_views_current(), "both", "the arrow chooses");
    headless.save_shot(SHOTS, "switch-1280");

    // The queue starts with a move and a delete; a scan joins it.
    show_sections(&mut headless, &kit, "ActionProgress · live");
    assert_eq!(running(&kit), 2);
    assert!(kit.get_views_item_width() > 0.0, "the item shows");
    press_button(&mut headless, &kit, "Start a scan");
    assert_eq!(running(&kit), 3);
    assert_eq!(
        named(&kit, "3 operations", AccessibleRole::Button).len(),
        2,
        "the live and the narrow bars' items say how many"
    );

    // The popup: a click opens it, Esc closes it, Enter on the item opens it again.
    click_item(&mut headless, &kit);
    assert!(kit.get_views_popup_open(), "a click opens");
    headless.wait(PAST_BASE);
    headless.save_shot(SHOTS, "popup-1280");
    headless.press_key(Key::Escape);
    headless.settle();
    assert!(!kit.get_views_popup_open(), "Esc closes");
    // It fades out (`Motion.fast`), then gives the focus back to the item.
    headless.wait(PAST_FAST);
    headless.settle();
    headless.press_key(Key::Return);
    headless.settle();
    assert!(kit.get_views_popup_open(), "Enter on the item opens");

    // «Stop» on the scan (the last row): it reads «Stopping…» until the next step ends it.
    let stops: Vec<ElementHandle> = named(&kit, "Stop", AccessibleRole::Button);
    assert_eq!(stops.len(), 3, "one «Stop» per operation");
    stops[2].mock_single_click(PointerEventButton::Left);
    headless.settle();
    assert_eq!(went(&kit), "stop 10: «Advance» ends it");
    assert_eq!(
        ElementHandle::find_by_accessible_label(&kit, "Stopping…").count(),
        1
    );
    headless.press_key(Key::Escape);
    // Until it has faded out (`Motion.fast`) the popup takes every click in the window (`docs/slint.md` › Slint 1.19
    // traps).
    headless.wait(PAST_FAST);
    headless.settle();

    // «Advance»: the stopped scan leaves with its notice; on the third step the move ends with its own.
    press_button(&mut headless, &kit, "Advance");
    assert_eq!(running(&kit), 2, "the stopped scan left");
    headless.wait(PAST_BASE);
    assert_eq!(kit.get_views_notice(), "Stopped. What was done stays done.");
    for _ in 1..STEPS_TO_END_THE_MOVE {
        press_button(&mut headless, &kit, "Advance");
    }
    headless.wait(PAST_BASE);
    assert_eq!(running(&kit), 1, "the move ended");
    assert_eq!(kit.get_views_notice(), "3 items moved to D:\\Archive");

    // «Fail one»: the delete leaves with a failure that stays until closed.
    press_button(&mut headless, &kit, "Fail one");
    headless.wait(PAST_BASE);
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
    headless.save_shot(SHOTS, "failed-1280");

    // «Finish one» with nothing running raises nothing; «Stop all» marks every one stopping.
    press_button(&mut headless, &kit, "Finish one");
    assert_eq!(running(&kit), 0);
    press_button(&mut headless, &kit, "Start a move");
    press_button(&mut headless, &kit, "Start a delete");
    press_button(&mut headless, &kit, "Stop all");
    click_item(&mut headless, &kit);
    assert_eq!(
        ElementHandle::find_by_accessible_label(&kit, "Stopping…").count(),
        2,
        "both stopping"
    );
    headless.press_key(Key::Escape);
    headless.wait(PAST_FAST);
    headless.settle();
    press_button(&mut headless, &kit, "Advance");
    assert_eq!(running(&kit), 0, "both stopped");

    // The smallest window: the popup still opens and its «Stop» answers.
    press_button(&mut headless, &kit, "Start a move");
    press_button(&mut headless, &kit, "Start a scan");
    headless.resize(NARROW.0, NARROW.1);
    headless.settle();
    assert!(
        kit.get_views_item_at().y + STATUSBAR <= NARROW.1 as f32,
        "the live status bar is in the window"
    );
    click_item(&mut headless, &kit);
    assert!(kit.get_views_popup_open());
    headless.wait(PAST_BASE);
    headless.save_shot(SHOTS, "popup-960");
    let stops: Vec<ElementHandle> = named(&kit, "Stop", AccessibleRole::Button);
    stops[0].mock_single_click(PointerEventButton::Left);
    headless.settle();
    assert!(went(&kit).starts_with("stop "), "«Stop» answers at 960");
    headless.press_key(Key::Escape);
    headless.settle();
    headless.resize(WIDE.0, WIDE.1);
    headless.settle();

    // For a look: both sections, the popup open, in both themes and densities, at both sizes.
    if std::env::var_os("DISKDOME_KIT_SHOTS").is_some() {
        let query = kit.global::<KitSearch>();
        query.set_regex(true);
        query.set_query("ViewSwitch|ActionProgress".into());
        for (mode, compact, name) in LOOKS {
            wear(&kit, mode, compact);
            for (width, height) in [WIDE, NARROW] {
                headless.resize(width, height);
                headless.wait(PAST_BASE);
                headless.save_shot(SHOTS, &format!("all-{name}-{width}"));
            }
        }
        query.set_query("ActionProgress · live".into());
        query.set_regex(false);
        for (mode, compact, name) in LOOKS {
            wear(&kit, mode, compact);
            for (width, height) in [WIDE, NARROW] {
                headless.resize(width, height);
                headless.wait(PAST_BASE);
                click_item(&mut headless, &kit);
                headless.wait(PAST_BASE);
                headless.save_shot(SHOTS, &format!("popup-{name}-{width}"));
                headless.press_key(Key::Escape);
                headless.settle();
            }
        }
    }
}
