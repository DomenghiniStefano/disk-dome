//! The Kit's written filters driven off screen as the owner drives them in the real Kit window (`docs/slint.md` › The
//! Kit, `crates/dome-ui/ui/components/search-field/search-field.slint`: suggestions and chips), inside the Kit's
//! scrolling page: the Kit's search brings the section up; a double click and a drag select the typed text without
//! moving the page; typing suggests the keys, then a key's values; a chosen value, Space or Enter after a complete
//! filter make chips; an unknown key is the field's error; Enter searches with the chips and the text; a wheel burst
//! over the open list leaves the page; a click on a chip puts it back in the text; Backspace takes the last chip; Esc
//! closes the list, then empties the field. The busy switch turns the ring, the reduced-motion switch stills it. Every
//! gesture is a sequence of events with a frame between them.
//!
//! `DISKDOME_KIT_SHOTS=<folder>` also saves the keys, the values, the chips with the error, the busy ring, and the
//! section in the light theme, and in the dark one at the preferred size and at the smallest window.

#![cfg(feature = "kit")]

use std::path::PathBuf;
use std::time::Duration;

use diskdome_ui::generated::{KitSearch, KitSearchFiltersData, KitWindow, Theme, ThemeMode};
use diskdome_ui::kit;
use dome_ui_headless::Headless;
use slint::platform::Key;
use slint::{ComponentHandle, Model};

/// The Kit at its preferred size (`docs/slint.md` › Sizes and density: `window-w` × `window-h`).
const WIDTH: u32 = 1280;
const HEIGHT: u32 = 800;
/// The smallest window (`docs/slint.md` › Sizes and density: `window-w-min` × `window-h-min`).
const MIN_WIDTH: u32 = 960;
const MIN_HEIGHT: u32 = 600;
/// `docs/slint.md` › Sizes and density at normal density: a control.
const CONTROL: f32 = 28.0;
/// Over the Kit's search field's text, and over the filters field's first word or first chip: past the icon's slot
/// (`field-pad-x` 6, `ring` 16, `space-4`), a few pixels in.
const INSIDE_X: f32 = 40.0;
/// Inside a switch's track, from its start.
const SWITCH_IN: f32 = 8.0;
/// The ring in the icon's slot: `field-pad-x` 6 from the field's start, `ring` 16 wide, centred in the box.
const RING_X: usize = 6;
const RING: usize = 16;
/// A quarter of a turn of the ring (`Motion.spin`, 1 s): its arc has clearly moved.
const QUARTER_TURN: Duration = Duration::from_millis(250);
/// One notch of a mouse wheel (Slint's winit backend: 60 px), and how many a quick turn sends.
const NOTCH: f32 = 60.0;
const BURST: u32 = 5;
/// The steps of a drag.
const DRAG_STEPS: u32 = 6;
/// Past the popup's fade-in (`Motion.base`), with room for a busy machine.
const FADE: Duration = Duration::from_millis(300);
/// Past a closed list's exit fade (`Motion.fast`, 90 ms), with a margin: its popup is gone.
const MENU_FADE: Duration = Duration::from_millis(150);
/// The stack the Kit is built on, as in `tests/kit_headless.rs`: a debug build of the whole Kit outgrows a test
/// thread's 2 MB.
const KIT_STACK: usize = 8 << 20;

fn save_shot(headless: &Headless, name: &str) {
    let Some(folder) = std::env::var_os("DISKDOME_KIT_SHOTS") else {
        return;
    };
    let path = PathBuf::from(folder).join(format!("kit-search-filters-{name}.bmp"));
    std::fs::write(&path, headless.bmp()).expect("the shots folder is writable");
}

/// Two turns of the loop: a timer or a change handler is seen in the next one.
fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}

/// Types text key after key, a frame after each, as a user types.
fn type_keys(headless: &mut Headless, text: &str) {
    for c in text.chars() {
        headless.type_text(&c.to_string());
        headless.frame();
    }
}

fn key(headless: &mut Headless, key: Key) {
    headless.press_key(key);
    settle(headless);
}

fn text(kit: &KitWindow) -> String {
    kit.global::<KitSearchFiltersData>().get_text().to_string()
}

fn chips(kit: &KitWindow) -> Vec<String> {
    kit.global::<KitSearchFiltersData>()
        .get_chips()
        .iter()
        .map(|chip| chip.text.to_string())
        .collect()
}

fn searched(kit: &KitWindow) -> String {
    kit.global::<KitSearchFiltersData>()
        .get_searched()
        .to_string()
}

/// The pixels of the live field's icon slot, where the busy ring turns.
fn ring_pixels(headless: &Headless, kit: &KitWindow) -> Vec<[u8; 4]> {
    let at = kit.get_filters_at();
    let left = at.x as usize + RING_X;
    let top = (at.y + (CONTROL - RING as f32) / 2.0) as usize;
    (top..top + RING)
        .flat_map(|y| (left..left + RING).map(move |x| (x, y)))
        .map(|(x, y)| headless.pixel(x, y))
        .collect()
}

/// One test: the headless platform is installed once per thread.
#[test]
fn the_kit_written_filters_answer_a_users_gestures() {
    std::thread::Builder::new()
        .name("kit".into())
        .stack_size(KIT_STACK)
        .spawn(filters)
        .expect("the Kit's thread starts")
        .join()
        .expect("the Kit's checks pass");
}

fn filters() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let kit = kit::open().expect("the Kit compiles");
    kit.show().expect("the Kit shows off screen");
    settle(&mut headless);

    // The Kit's search brings the section up: a click in the search field, Ctrl+A, the name typed.
    headless.click(
        kit.get_search_at().x + INSIDE_X,
        kit.get_search_at().y + CONTROL / 2.0,
    );
    headless.frame();
    headless.press_text_with(Key::Control, "a");
    type_keys(&mut headless, "written filters");
    settle(&mut headless);
    assert_eq!(kit.global::<KitSearch>().get_query(), "written filters");
    let at = kit.get_filters_at();
    assert!(
        at.y + CONTROL < HEIGHT as f32,
        "the live field is in the window"
    );
    let word = (at.x + INSIDE_X, at.y + CONTROL / 2.0);
    let page = kit.get_page_y();

    // A typo, then a double click on it selects the word: typing replaces it. No key starts with it: no list.
    headless.click(word.0, word.1);
    headless.frame();
    type_keys(&mut headless, "holidya");
    assert!(!kit.get_filters_open(), "no key starts with the word");
    headless.double_click(word.0, word.1);
    settle(&mut headless);
    type_keys(&mut headless, "trip");
    assert_eq!(text(&kit), "trip", "the double click selected the word");

    // A drag over the text from its end to its start selects it all, and the page stays. «t» suggested «type:» and «tr»
    // nothing: that list fades out first (`Motion.fast`), and until then its popup takes the press.
    headless.wait(MENU_FADE);
    headless.drag((word.0 + INSIDE_X, word.1), (at.x, word.1), DRAG_STEPS);
    settle(&mut headless);
    assert_eq!(kit.get_page_y(), page, "the drag leaves the page");
    type_keys(&mut headless, "holiday");
    assert_eq!(text(&kit), "holiday", "the drag selected the text");

    // A key's first letters suggest it; choosing it writes it and suggests its values.
    type_keys(&mut headless, " e");
    headless.wait(FADE);
    assert!(
        kit.get_filters_open(),
        "typing a key's start opens the list"
    );
    save_shot(&headless, "keys");
    key(&mut headless, Key::DownArrow);
    key(&mut headless, Key::Return);
    assert_eq!(text(&kit), "holiday ext:", "the key is written");
    headless.wait(FADE);
    assert!(kit.get_filters_open(), "its values are suggested");
    save_shot(&headless, "values");

    // A quick turn of the wheel over the open list leaves the page and the list.
    headless.wheel_burst(word.0, at.y + CONTROL * 2.0, -NOTCH, BURST);
    assert_eq!(kit.get_page_y(), page, "the page stays");
    assert!(kit.get_filters_open(), "the wheel leaves the list open");

    // «mp» narrows the values to mp4; choosing it makes a chip and leaves the rest of the text.
    type_keys(&mut headless, "mp");
    key(&mut headless, Key::DownArrow);
    key(&mut headless, Key::Return);
    assert_eq!(chips(&kit), ["ext:mp4"]);
    assert_eq!(text(&kit), "holiday");

    // A whole filter typed, then Space: a chip, and nothing typed.
    type_keys(&mut headless, " size:>1GB ");
    assert_eq!(chips(&kit), ["ext:mp4", "size:>1GB"]);
    assert_eq!(text(&kit), "holiday");

    // An unknown key is the field's error as soon as its `:` is typed.
    type_keys(&mut headless, " sise:");
    assert!(
        kit.get_filters_error()
            .contains("\"sise:\" is not a filter"),
        "the error says why: {}",
        kit.get_filters_error()
    );
    headless.wait(FADE);
    save_shot(&headless, "error");
    for _ in 0.." sise:".len() {
        key(&mut headless, Key::Backspace);
    }
    assert_eq!(kit.get_filters_error(), "", "fixed, the error goes");

    // Enter after a complete filter makes its chip and searches with the chips and the text.
    type_keys(&mut headless, " type:video");
    key(&mut headless, Key::Escape);
    assert!(!kit.get_filters_open(), "Esc closes the list first");
    assert_eq!(text(&kit), "holiday type:video", "and keeps the text");
    key(&mut headless, Key::Return);
    assert_eq!(chips(&kit), ["ext:mp4", "size:>1GB", "type:video"]);
    assert_eq!(
        searched(&kit),
        "ext:mp4 · size:>1GB · type:video · \"holiday\""
    );

    // A click on the first chip puts it back at the text's end, the caret after it: typing goes on there. The list
    // closed by Esc fades out first (`Motion.fast`): until then its popup takes the click.
    headless.wait(MENU_FADE);
    headless.click(word.0, word.1);
    settle(&mut headless);
    assert_eq!(chips(&kit), ["size:>1GB", "type:video"]);
    assert_eq!(text(&kit), "holiday ext:mp4");
    key(&mut headless, Key::Backspace);
    type_keys(&mut headless, "3");
    assert_eq!(text(&kit), "holiday ext:mp3", "the caret was at the end");

    // Backspace in an empty text takes the last chip.
    for _ in 0.."holiday ext:mp3".len() {
        key(&mut headless, Key::Backspace);
    }
    assert_eq!(text(&kit), "");
    key(&mut headless, Key::Backspace);
    assert_eq!(chips(&kit), ["size:>1GB"]);

    // Esc empties the field, chips and all, and searches for nothing.
    key(&mut headless, Key::Escape);
    assert!(chips(&kit).is_empty(), "Esc dropped the chips");
    headless.wait(FADE);
    assert_eq!(searched(&kit), "");

    // The busy switch: a ring in the icon's place, turning; the reduced-motion switch stills it.
    let busy = kit.get_filters_busy_at();
    let icon = ring_pixels(&headless, &kit);
    headless.click(busy.x + SWITCH_IN, busy.y + SWITCH_IN);
    settle(&mut headless);
    assert!(kit.global::<KitSearchFiltersData>().get_busy());
    let turning = ring_pixels(&headless, &kit);
    assert_ne!(turning, icon, "the ring takes the icon's place");
    headless.wait(QUARTER_TURN);
    assert_ne!(ring_pixels(&headless, &kit), turning, "the ring turns");
    save_shot(&headless, "busy");
    let reduced = kit.get_filters_reduced_at();
    headless.click(reduced.x + SWITCH_IN, reduced.y + SWITCH_IN);
    settle(&mut headless);
    headless.request_redraw();
    settle(&mut headless);
    let still = ring_pixels(&headless, &kit);
    headless.wait(QUARTER_TURN);
    assert_eq!(
        ring_pixels(&headless, &kit),
        still,
        "reduced motion: the ring stays"
    );
    assert_ne!(still, icon, "and is still a ring");

    // The section in the light theme, for a look.
    kit.global::<Theme>().set_mode(ThemeMode::Light);
    headless.wait(FADE);
    save_shot(&headless, "light");

    // Dark, at the preferred size and at the smallest window (`docs/slint.md` › Sizes and density): the rows wrap,
    // nothing runs past the edge.
    kit.global::<Theme>().set_mode(ThemeMode::Dark);
    headless.wait(FADE);
    save_shot(&headless, "wide");
    headless.resize(MIN_WIDTH, MIN_HEIGHT);
    headless.wait(FADE);
    save_shot(&headless, "min");
}
