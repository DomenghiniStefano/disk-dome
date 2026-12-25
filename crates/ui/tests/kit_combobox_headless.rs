//! The Kit's Combobox driven off screen as the owner drives it in the real Kit window (`docs/slint.md` › The Kit,
//! `crates/dome-ui/ui/components/combobox/combobox.slint`), inside the Kit's scrolling page: the Kit's search brings
//! the section up, a click opens the live combobox over its two hundred extensions, typing narrows it and Enter
//! chooses, typing on the closed combobox opens it, a wheel burst over the open list scrolls the list and never the
//! page, a click chooses the row under the pointer, Esc closes without choosing, and a search with no match chooses
//! nothing. Every gesture is a sequence of events with a frame between them.
//!
//! `DISKDOME_KIT_SHOTS=<folder>` also saves the Kit with the list open, narrowed and empty, for a look.

#![cfg(feature = "kit")]

mod support;

use diskdome_ui::generated::{KitComboboxData, KitWindow, Size};
use diskdome_ui::kit;
use dome_ui_headless::Headless;
use dome_ui_headless::waits::{PAST_BASE, PAST_FAST};
use slint::ComponentHandle;
use slint::platform::Key;
use support::kit::{on_kit_thread, show_sections};

/// The Kit at its preferred size (`docs/slint.md` › Sizes and density: `window-w` × `window-h`).
const WIDTH: u32 = 1280;
const HEIGHT: u32 = 800;
/// `docs/slint.md` › Sizes and density at normal density: a control and a menu row.
const CONTROL: f32 = 28.0;
const ROW: f32 = 24.0;
/// From the combobox's bottom edge to its search field's top: `popup-gap` 4, the frame's 1 px edge, `menu-pad` 4;
/// from the field's bottom to the first row: `menu-pad` 4.
const FIELD_TOP: f32 = 9.0;
const FIELD_GAP: f32 = 4.0;
/// A point inside the combobox, the Kit's search field and the list's rows, away from their edges.
const INSIDE_X: f32 = 40.0;
/// The list's row the pointer rests on for the wheel and the click.
const WHEEL_ROW: f32 = 4.0;
/// One notch of a mouse wheel (Slint's winit backend: 60 px), and how many a quick turn sends.
const NOTCH: f32 = 60.0;
const BURST: u32 = 5;

/// The prefix of this test's shots (`Headless::save_shot`).
const SHOTS: &str = "kit-combobox";

fn chosen(kit: &KitWindow) -> String {
    kit.global::<KitComboboxData>().get_chosen().to_string()
}

#[test]
fn the_kit_combobox_answers_a_users_gestures() {
    on_kit_thread(combobox);
}

fn combobox() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let kit = kit::open().expect("the Kit compiles");
    kit.show().expect("the Kit shows off screen");
    headless.settle();
    let size = kit.global::<Size>();
    assert_eq!(
        (size.get_window_w(), size.get_window_h()),
        (WIDTH as f32, HEIGHT as f32)
    );
    assert_eq!([size.get_control(), size.get_menu_item()], [CONTROL, ROW]);

    // The Kit's search brings the section up.
    show_sections(&mut headless, &kit, "Combobox");
    let at = kit.get_combobox_at();
    assert!(
        at.y + CONTROL < HEIGHT as f32,
        "the live combobox is in the window"
    );
    let button = (at.x + INSIDE_X, at.y + CONTROL / 2.0);

    // A click opens the list; «mp» narrows it to .mp4 and .mpg, and Enter chooses the first.
    headless.click(button.0, button.1);
    headless.wait(PAST_BASE);
    assert!(kit.get_combobox_open(), "a click opens the list");
    headless.save_shot(SHOTS, "open");
    headless.type_keys("mp");
    headless.wait(PAST_BASE);
    headless.save_shot(SHOTS, "filtered");
    headless.key(Key::Return);
    assert!(!kit.get_combobox_open(), "Enter chooses and closes");
    // The choice arrives once the list has faded out.
    headless.wait(PAST_FAST);
    assert_eq!(chosen(&kit), ".mp4");

    // The focus is back on the combobox: typing opens it with the letters, Enter chooses the match.
    headless.type_keys("p");
    assert!(kit.get_combobox_open(), "a letter opens the list");
    headless.type_keys("ng");
    headless.key(Key::Return);
    headless.wait(PAST_FAST);
    assert_eq!(chosen(&kit), ".png");

    // A hidden keyword: «document» is in no label, only in the Documents' extensions, the first of which is .csv.
    headless.type_keys("document");
    headless.key(Key::Return);
    headless.wait(PAST_FAST);
    assert_eq!(chosen(&kit), ".csv", "found by its category's name");

    // A quick turn of the wheel over the open list scrolls the list, not the Kit's page; a click then chooses the row
    // under the pointer, another extension. The list closed by Enter has faded out above: its popup is gone.
    headless.click(button.0, button.1);
    headless.wait(PAST_BASE);
    let page = kit.get_page_y();
    let row = at.y + CONTROL + FIELD_TOP + CONTROL + FIELD_GAP + ROW * WHEEL_ROW + ROW / 2.0;
    headless.wheel_burst(button.0, row, -NOTCH, BURST);
    assert_eq!(kit.get_page_y(), page, "the page stays");
    assert!(kit.get_combobox_open(), "the wheel leaves the list open");
    headless.save_shot(SHOTS, "wheeled");
    headless.click(button.0, row);
    headless.settle();
    assert!(!kit.get_combobox_open(), "a click chooses and closes");
    headless.wait(PAST_FAST);
    let picked = chosen(&kit);
    assert!(
        picked.starts_with('.') && picked != ".png",
        "the row under the pointer, not {picked}"
    );

    // Esc closes the list without choosing.
    headless.key(Key::DownArrow);
    assert!(kit.get_combobox_open(), "↓ opens the list");
    headless.key(Key::DownArrow);
    headless.key(Key::Escape);
    assert!(!kit.get_combobox_open(), "Esc closes the list");
    assert_eq!(chosen(&kit), picked);

    // Nothing matches: «No results», and Enter chooses nothing. The list closed by Esc fades out first: until then its
    // popup takes the click.
    headless.wait(PAST_FAST);
    headless.click(button.0, button.1);
    headless.wait(PAST_BASE);
    assert!(kit.get_combobox_open(), "a click opens it again");
    headless.type_keys("zzz");
    headless.wait(PAST_BASE);
    headless.save_shot(SHOTS, "empty");
    headless.key(Key::Return);
    assert!(kit.get_combobox_open(), "Enter with no match does nothing");
    headless.key(Key::Escape);
    assert_eq!(chosen(&kit), picked);
}
