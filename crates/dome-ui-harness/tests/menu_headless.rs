//! The Menu off screen (`crates/dome-ui/ui/components/menu/menu.slint`, `docs/slint.md` › Layers and collisions), on
//! its test window `KitMenuHarness`: opening and choosing with the pointer and the keyboard, the type-ahead, submenus
//! three levels deep, disabled items, the keys going round and paging, the focus coming back to the button, the
//! context menu (a long touch too, never a held mouse), a submenu opening only once the pointer rests on its row, the
//! rows' and the button's sizes, a long label cut, the shortcut in a MenuButton's tooltip, a menu matching its
//! button's width, PgUp and PgDn on a menu longer than a page, the exit fade, a choice arriving after it (so a dialog
//! it opens keeps the focus), a row's tooltip over the menu, and where popups go near the window's edges
//! (`Placement`).
//!
//! `DISKDOME_KIT_SHOTS=<folder>` also saves the menus open near both corners, for a look.

use std::path::PathBuf;

use dome_ui_harness::design_system;
use dome_ui_harness::generated::{
    KitMenuHarness, KitMenuProbe, Placement, PopupAlign, PopupAnchor, PopupSide, Viewport,
};
use dome_ui_headless::Headless;
use slint::platform::Key;
use slint::{ComponentHandle, Model};
use support::bubble;

mod support;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// `Size.menu-item` at normal density.
const ROW: f32 = 24.0;
/// From the button's bottom edge to the first row's top: `popup-gap` 4, the frame's 1 px edge, `menu-pad` 4.
const FIRST_ROW: f32 = 9.0;
/// A point inside the menu's rows, away from the frame's edge.
const ROW_X: f32 = 40.0;
/// The same window size `DomeWindow` tells the popups.
const MARGIN: f32 = 8.0;
const GAP: f32 = 4.0;
/// Longer than `Motion.base`, 140 ms, with a margin.
const FADE: std::time::Duration = std::time::Duration::from_millis(250);
/// A part of the menu's fade (`Motion.base`, 140 ms, in `PopupSurface`): the menu shows, not yet at its final colour.
const INTO_FADE: std::time::Duration = std::time::Duration::from_millis(30);
/// A part of the exit fade (`Motion.fast`, 90 ms): the menu still shows, fading.
const INTO_EXIT: std::time::Duration = std::time::Duration::from_millis(30);
/// A normal `secondary` button: `Size.control`.
const CONTROL: f32 = 28.0;
/// `Size.menu-min`: a list is never narrower.
const MENU_MIN: f32 = 200.0;
/// `Size.menu-max`: a long label stops the list there.
const MENU_MAX: f32 = 360.0;
/// Around the list: the frame's 1 px edge and `menu-pad` 4, on each side.
const FRAME: f32 = 1.0 + 4.0;
/// A separator row: 1 px `line` with `space-4` above and below.
const SEPARATOR: f32 = 1.0 + 2.0 * 4.0;
/// `Spacing.item-pad-x`: a row's text stops this far from the row's edge.
const ITEM_PAD_X: f32 = 8.0;
/// How far from its box's end a cut text's «…» may stop: less than two characters.
const ELLIPSIS_REACH: f32 = 20.0;
/// Past `Motion.tooltip-delay` (500 ms), with a margin for a busy CI machine.
const AFTER_TOOLTIP_DELAY: std::time::Duration = std::time::Duration::from_millis(700);
/// Under a button, inside its tooltip's bubble: `popup-gap` 4 below the button, then the bubble's edge and padding.
const UNDER_BUTTON: f32 = 4.0 + 6.0;
/// Short of `Motion.typeahead-reset` (1000 ms); two of them run past it.
const SHORT_OF_TYPEAHEAD_RESET: std::time::Duration = std::time::Duration::from_millis(700);
/// `Motion.submenu-delay` is 400 ms: a pointer step, two of which stay short of it; a wait short of it that, after two
/// steps, runs past it; a wait past it and the submenu's fade in.
const SUBMENU_STEP: std::time::Duration = std::time::Duration::from_millis(150);
const SHORT_OF_SUBMENU: std::time::Duration = std::time::Duration::from_millis(250);
const AFTER_SUBMENU: std::time::Duration = std::time::Duration::from_millis(400);
/// `Motion.long-press` is 500 ms: a wait short of it, and one that after it runs past it with a margin.
const SHORT_OF_LONG_PRESS: std::time::Duration = std::time::Duration::from_millis(300);
const PAST_LONG_PRESS: std::time::Duration = std::time::Duration::from_millis(300);
/// `Size.drag-start`, 4 px: a touch that moves this far is no long press; one under it still is.
const DRAG_START: f32 = 4.0;
const UNDER_DRAG_START: f32 = 3.0;

fn save_shot(headless: &Headless, name: &str) {
    let Some(folder) = std::env::var_os("DISKDOME_KIT_SHOTS") else {
        return;
    };
    let path = PathBuf::from(folder).join(format!("menu-{name}.bmp"));
    std::fs::write(&path, headless.bmp()).expect("the shots folder is writable");
}

/// Lets a closing menu finish its exit fade (`Motion.fast`): until then its popup is still shown and takes the
/// pointer, as a click in the window would reach it.
fn faded_out(headless: &mut Headless) {
    headless.advance(FADE);
    headless.frame();
}

fn chosen(harness: &KitMenuHarness) -> String {
    harness.global::<KitMenuProbe>().get_chosen().to_string()
}

fn anchor(x: f32, y: f32, width: f32, height: f32) -> PopupAnchor {
    PopupAnchor {
        x,
        y,
        width,
        height,
    }
}

/// A pixel as red, green, blue, without the alpha.
fn rgb(headless: &Headless, x: f32, y: f32) -> [u8; 3] {
    let [r, g, b, _] = headless.pixel(x as usize, y as usize);
    [r, g, b]
}

/// One test: the headless platform is installed once per thread.
#[test]
fn menu_works_by_pointer_and_keyboard() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitMenuHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.frame();
    let button = harness.get_button_height();
    let row = |index: f32| button + FIRST_ROW + ROW * index + ROW / 2.0;

    // An empty menu keeps one row for its text: a row, the frame's 1 px edges and its 4 px padding.
    assert_eq!(harness.get_empty_height(), ROW + 2.0 * (1.0 + 4.0));

    // Pointer: the button opens the menu, a click on an item chooses it and closes the menu. It fades in
    // (`docs/slint.md` › Motion): the first frame is not yet the menu's final colour, the frame after the fade is.
    let inside = (ROW_X, row(2.0));
    let before = rgb(&headless, inside.0, inside.1);
    headless.click(ROW_X, button / 2.0);
    // A part of the fade passes first: at its very start the menu is not drawn at all.
    headless.advance(INTO_FADE);
    headless.frame();
    let first = rgb(&headless, inside.0, inside.1);
    headless.advance(FADE);
    headless.frame();
    let last = rgb(&headless, inside.0, inside.1);
    assert!(
        first != last && first != before,
        "the menu fades in: {before:?} → {first:?} → {last:?}"
    );
    assert!(harness.get_corner_open(), "a click opens the menu");
    save_shot(&headless, "corner");
    headless.click(ROW_X, row(1.0));
    assert!(!harness.get_corner_open(), "choosing closes the menu");
    assert_eq!(harness.global::<KitMenuProbe>().get_closed(), 1);
    // The choice arrives once the menu has faded out.
    faded_out(&mut headless);
    assert_eq!(chosen(&harness), "cut");

    // A disabled item does nothing and the menu stays open; Esc closes it.
    headless.click(ROW_X, button / 2.0);
    headless.frame();
    headless.click(ROW_X, row(4.0) + FIRST_ROW);
    assert!(
        harness.get_corner_open(),
        "a disabled item keeps the menu open"
    );
    headless.press_key(Key::Escape);
    assert!(!harness.get_corner_open(), "Esc closes the menu");

    // Keyboard: the focus came back to the button, so ↓ opens on the first item and Enter chooses.
    headless.press_key(Key::DownArrow);
    assert!(harness.get_corner_open(), "↓ on the button opens the menu");
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Return);
    faded_out(&mut headless);
    assert_eq!(chosen(&harness), "paste", "↓ twice from Copy reaches Paste");

    // ↑ opens on the last item, Delete; it is disabled, so Enter does nothing. ↑ goes to Sort, ↑ again skips the
    // separator to Paste.
    headless.press_key(Key::UpArrow);
    assert!(harness.get_corner_open());
    headless.press_key(Key::Return);
    assert!(
        harness.get_corner_open(),
        "Enter on a disabled item does nothing"
    );
    headless.press_key(Key::UpArrow);
    headless.press_key(Key::UpArrow);
    headless.press_key(Key::Return);
    faded_out(&mut headless);
    assert_eq!(chosen(&harness), "paste", "↑ skips the separator");

    // Type-ahead. ↓ opens on Copy; «c» moves to the next item starting with c, Cut.
    headless.press_key(Key::DownArrow);
    headless.type_text("c");
    headless.press_key(Key::Return);
    faded_out(&mut headless);
    assert_eq!(chosen(&harness), "cut");
    // «c» again moves on once more and goes round: Cut, then Copy.
    headless.press_key(Key::DownArrow);
    headless.type_text("cc");
    headless.press_key(Key::Return);
    faded_out(&mut headless);
    assert_eq!(chosen(&harness), "copy");
    // Letters each closer than `typeahead-reset` to the last make one search, however long it lasts: «c» Cut, «co»
    // Copy, «cop» stays on Copy. Were the reset counted from the first letter, «p» alone would reach Paste.
    headless.press_key(Key::DownArrow);
    headless.type_text("c");
    headless.wait(SHORT_OF_TYPEAHEAD_RESET);
    headless.type_text("o");
    headless.wait(SHORT_OF_TYPEAHEAD_RESET);
    headless.type_text("p");
    headless.press_key(Key::Return);
    faded_out(&mut headless);
    assert_eq!(
        chosen(&harness),
        "copy",
        "the reset counts from the last letter"
    );

    // Submenu: → opens it on its first item, ← closes only it, Enter in it chooses and closes everything.
    headless.press_key(Key::DownArrow);
    headless.type_text("s");
    headless.press_key(Key::RightArrow);
    headless.frame();
    save_shot(&headless, "submenu");
    headless.press_key(Key::LeftArrow);
    assert!(harness.get_corner_open(), "← closes the submenu only");
    // The focus is back on the top level: Esc closes the whole menu. Were ← to do nothing, the focus would still be
    // in the submenu and this Esc would close that level only.
    headless.press_key(Key::Escape);
    assert!(
        !harness.get_corner_open(),
        "after ← the focus is on the top level, so Esc closes the menu"
    );
    headless.press_key(Key::DownArrow);
    headless.type_text("s");
    headless.press_key(Key::RightArrow);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Return);
    faded_out(&mut headless);
    assert_eq!(chosen(&harness), "by-name");
    assert!(
        !harness.get_corner_open(),
        "choosing in a submenu closes the menu"
    );

    // Tab closes the menu too.
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Tab);
    assert!(!harness.get_corner_open(), "Tab closes the menu");
    faded_out(&mut headless);

    // The far corner: the menu opens above the button and inside the window.
    let far = (
        harness.get_far_x() + 4.0,
        harness.get_far_y() + button / 2.0,
    );
    headless.click(far.0, far.1);
    headless.frame();
    assert!(harness.get_far_open());
    save_shot(&headless, "far-corner");
    headless.press_key(Key::Escape);
    faded_out(&mut headless);

    // The context menu: a right click opens it at the pointer.
    let area_y = harness.get_area_y() + ROW;
    headless.right_click(ROW_X, area_y);
    headless.frame();
    assert!(
        harness.get_area_open(),
        "a right click opens the context menu"
    );
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Return);
    faded_out(&mut headless);
    assert_eq!(chosen(&harness), "copy");

    // With the focus inside the area, the Menu key and Shift+F10 open it too.
    harness.invoke_focus_area();
    headless.press_key(Key::Menu);
    assert!(
        harness.get_area_open(),
        "the Menu key opens the context menu"
    );
    headless.press_key(Key::Escape);
    assert!(!harness.get_area_open());
    harness.invoke_focus_area();
    headless.press_key_with(Key::Shift, Key::F10);
    assert!(harness.get_area_open(), "Shift+F10 opens the context menu");
    headless.press_key(Key::Escape);
}

/// With `passes-outside-click` (a select's list), a press outside closes the menu and also reaches what it falls on:
/// the button pressed there opens its own menu (without it, it only closes: `a_menu_fades_out_before_it_closes`).
#[test]
fn a_press_outside_a_passing_menu_reaches_what_it_falls_on() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitMenuHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.set_area_passes(true);
    harness.show().expect("the harness shows off screen");
    headless.frame();
    headless.right_click(ROW_X, harness.get_area_y() + ROW);
    headless.frame();
    assert!(harness.get_area_open());
    let button = (ROW_X, harness.get_button_height() / 2.0);
    headless.press(button.0, button.1);
    headless.frame();
    headless.release(button.0, button.1);
    headless.frame();
    assert!(!harness.get_area_open(), "the press closes the menu");
    headless.frame();
    assert!(
        harness.get_corner_open(),
        "and reaches the button it fell on"
    );
}

/// A submenu opens `submenu-delay` after the pointer last came onto its row: the pointer leaving the row and coming back
/// within the delay starts the wait afresh.
#[test]
fn a_submenu_waits_for_the_pointer_to_rest_on_its_row() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitMenuHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.frame();
    let button = harness.get_button_height();
    // Copy, Cut, Paste, a separator, Sort (its submenu's first row level with it), Delete.
    let paste_row = button + FIRST_ROW + ROW * 2.0 + ROW / 2.0;
    let sort_row = button + FIRST_ROW + ROW * 3.0 + SEPARATOR + ROW / 2.0;
    let in_submenu = (ROW_X + MENU_MIN + 2.0 * FRAME + ROW_X, sort_row);
    headless.click(ROW_X, button / 2.0);
    headless.wait(FADE);
    let ground = rgb(&headless, in_submenu.0, in_submenu.1);

    headless.hover(ROW_X, sort_row);
    headless.wait(SUBMENU_STEP);
    headless.hover(ROW_X, paste_row);
    headless.wait(SUBMENU_STEP);
    headless.hover(ROW_X, sort_row);
    headless.wait(SHORT_OF_SUBMENU);
    assert_eq!(
        rgb(&headless, in_submenu.0, in_submenu.1),
        ground,
        "back on its row, the submenu waits the whole delay again"
    );
    headless.wait(AFTER_SUBMENU);
    assert_ne!(
        rgb(&headless, in_submenu.0, in_submenu.1),
        ground,
        "then it opens"
    );
    headless.press_key(Key::Escape);
    headless.press_key(Key::Escape);
    faded_out(&mut headless);
}

/// The keys of an open menu beyond the first test's: ↑ going round, Space, PgUp and PgDn, Esc in a submenu, a third
/// level, Shift+Tab; and `keep-open-on-check`.
#[test]
fn menu_keys_go_round_page_and_reach_the_third_level() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitMenuHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.frame();
    let open = |harness: &KitMenuHarness| harness.get_corner_open();

    // A click opens the menu and Esc closes it: the focus is on its button.
    headless.click(ROW_X, harness.get_button_height() / 2.0);
    headless.press_key(Key::Escape);
    assert!(!open(&harness));

    // ↓ opens on Copy; ↑ goes round to Delete, then Sort, then past the separator to Paste.
    headless.press_key(Key::DownArrow);
    for _ in 0..3 {
        headless.press_key(Key::UpArrow);
    }
    headless.press_key(Key::Return);
    faded_out(&mut headless);
    assert_eq!(chosen(&harness), "paste", "↑ on the first item goes round");

    // Space chooses: ↓ opens on Copy, ↓ is Cut.
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Space);
    assert!(!open(&harness));
    faded_out(&mut headless);
    assert_eq!(chosen(&harness), "cut", "Space chooses");

    // ↑ opens on Delete, the last item; PgUp goes a page up, stopping on the first item, Copy.
    headless.press_key(Key::UpArrow);
    headless.press_key(Key::PageUp);
    headless.press_key(Key::Return);
    faded_out(&mut headless);
    assert_eq!(chosen(&harness), "copy", "PgUp");

    // PgDn from Copy stops on the last item, Delete; ↑ ↑ from there is Paste.
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::PageDown);
    headless.press_key(Key::UpArrow);
    headless.press_key(Key::UpArrow);
    headless.press_key(Key::Return);
    faded_out(&mut headless);
    assert_eq!(chosen(&harness), "paste", "PgDn");

    // Esc in a submenu closes that level only; Esc again closes the menu.
    headless.press_key(Key::DownArrow);
    headless.type_text("s");
    headless.press_key(Key::RightArrow);
    headless.press_key(Key::Escape);
    assert!(open(&harness), "Esc closes the submenu only");
    headless.press_key(Key::Escape);
    assert!(!open(&harness), "Esc on the top level closes the menu");

    // A third level: Sort's last item, More, opens the same list again, where ↓ is By name. Without the third level,
    // ↓ would go round Sort's own list to By size.
    headless.press_key(Key::DownArrow);
    headless.type_text("s");
    headless.press_key(Key::RightArrow);
    headless.press_key(Key::End);
    headless.press_key(Key::RightArrow);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Return);
    assert!(!open(&harness), "choosing there closes every level");
    faded_out(&mut headless);
    assert_eq!(chosen(&harness), "by-name", "chosen in the third level");

    // Shift+Tab closes the menu.
    headless.press_key(Key::DownArrow);
    assert!(open(&harness));
    headless.press_key(Key::Backtab);
    assert!(!open(&harness), "Shift+Tab closes the menu");
    faded_out(&mut headless);

    // With `keep-open-on-check`, choosing a radio item leaves the menu open: a click opens it, ↓ is By size.
    headless.click(
        harness.get_hinted_x() + ROW_X,
        harness.get_button_height() / 2.0,
    );
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Return);
    // It stays open, so the choice arrives at once.
    assert_eq!(chosen(&harness), "by-size");
    assert!(
        harness.get_hinted_open(),
        "a radio item leaves the menu open"
    );
    headless.press_key(Key::Escape);
}

/// The sizes a menu takes: its button's height, a long label cut at the list's maximum width, and every kind of row.
/// And a MenuButton's `tooltip-shortcut` gives its button a tooltip.
#[test]
fn menu_rows_and_button_take_their_sizes() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitMenuHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.frame();

    // As tall as its button, so the menu opens `popup-gap` under what the user sees.
    assert_eq!(harness.get_button_height(), CONTROL);

    // The long label stops the list at `menu-max`. The rows: the long item, one separator (the leading, the repeated
    // and the trailing ones take no room), the section title and the last item.
    assert_eq!(harness.get_kinds_width(), MENU_MAX + 2.0 * FRAME);
    assert_eq!(
        harness.get_kinds_height(),
        3.0 * ROW + SEPARATOR + 2.0 * FRAME
    );

    // The long label is cut inside its row: its ink ends at the row's right padding, with the «…» reaching it, and
    // never runs on into the padding, which a label that could not shrink would.
    let row_left = harness.get_kinds_x() + FRAME;
    let row_right = row_left + MENU_MAX;
    let row_top = harness.get_kinds_y() + FRAME;
    // The ground is the padding of the short last row, away from any text.
    let last_row_middle = row_top + 2.0 * ROW + SEPARATOR + ROW / 2.0;
    let ground = headless.pixel(row_right as usize - 2, last_row_middle as usize);
    let long_rows = (row_top + 3.0) as usize..(row_top + ROW - 3.0) as usize;
    let (first_ink, last_ink) = headless
        .ink_columns(row_left as usize..row_right as usize, long_rows, ground)
        .expect("the long label is drawn");
    assert!(
        first_ink as f32 >= row_left + ITEM_PAD_X,
        "the label starts inside the row's padding"
    );
    assert!(
        last_ink as f32 <= row_right - ITEM_PAD_X,
        "the long label is cut before the row's right padding, ended at {last_ink} of {row_right}"
    );
    assert!(
        last_ink as f32 > row_right - ITEM_PAD_X - ELLIPSIS_REACH,
        "the cut label reaches the padding with its «…», ended at {last_ink}"
    );

    // Its text fits, so only its shortcut makes the button say something after a rest: the bubble under it.
    let under = (
        harness.get_hinted_x() + harness.get_hinted_width() / 2.0,
        harness.get_button_height() + UNDER_BUTTON,
    );
    let ground = rgb(&headless, under.0, under.1);
    headless.hover(under.0, harness.get_button_height() / 2.0);
    headless.wait(AFTER_TOOLTIP_DELAY);
    headless.frame();
    assert_ne!(
        rgb(&headless, under.0, under.1),
        ground,
        "the shortcut shows in the button's tooltip"
    );
    // The bubble is not an empty box: text is drawn in it, and the shortcut is all it has to say.
    let bubble = headless.pixel(under.0 as usize, under.1 as usize);
    let text_columns =
        (harness.get_hinted_x() + 12.0) as usize..(harness.get_hinted_x() + 28.0) as usize;
    let text_rows = (under.1 + 3.0) as usize..(under.1 + 12.0) as usize;
    assert!(
        headless
            .ink_columns(text_columns, text_rows, bubble)
            .is_some(),
        "the bubble shows the shortcut's text"
    );
}

/// `match-anchor-width`: a menu under a button wider than `menu-min` is exactly as wide as the button, its frame
/// inside the button's width so both edges line up; under a narrower button it still takes what its entries need.
#[test]
fn a_menu_matching_its_anchor_is_exactly_as_wide_as_the_button() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitMenuHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.frame();
    let (x, y, width) = (
        harness.get_wide_x(),
        harness.get_wide_y(),
        harness.get_wide_width(),
    );
    assert!(
        width > MENU_MIN + 2.0 * FRAME,
        "the button is wider than the menu's minimum"
    );

    // In the first row: the frame's 1 px edge is the menu's first and last column. The left edge sits on the
    // button's left edge (aligned on its start), so the right edge must sit on the button's last column, and the
    // column after it is outside the menu.
    let row_y = y + CONTROL + FIRST_ROW + ROW / 2.0;
    headless.click(x + width / 2.0, y + CONTROL / 2.0);
    headless.advance(FADE);
    headless.frame();
    assert!(harness.get_wide_open(), "a click opens the menu");
    let edge = rgb(&headless, x, row_y);
    assert_eq!(
        rgb(&headless, x + width - 1.0, row_y),
        edge,
        "the menu's right edge is the button's last column"
    );
    assert_ne!(
        rgb(&headless, x + width, row_y),
        edge,
        "the menu ends with the button: the frame is not added to its width"
    );
    headless.press_key(Key::Escape);
    headless.advance(FADE);
    headless.frame();

    // A button narrower than `menu-min`: its menu keeps the list's minimum and runs past the button.
    let (x, y, width) = (
        harness.get_matched_x(),
        harness.get_matched_y(),
        harness.get_matched_width(),
    );
    assert!(width < MENU_MIN, "the button is narrower than a menu");
    let row_y = y + CONTROL + FIRST_ROW + ROW / 2.0;
    let ground_at_edge = rgb(&headless, x, row_y);
    let past_button = x + MENU_MIN;
    let before = rgb(&headless, past_button, row_y);
    headless.click(x + width / 2.0, y + CONTROL / 2.0);
    headless.advance(FADE);
    headless.frame();
    assert!(harness.get_matched_open(), "a click opens the menu");
    let edge_open = rgb(&headless, x, row_y);
    assert_ne!(
        edge_open, ground_at_edge,
        "the menu's left edge is on the button's"
    );
    assert_ne!(
        rgb(&headless, past_button, row_y),
        before,
        "the menu runs past the narrow button to `menu-min`"
    );
    assert_eq!(
        rgb(&headless, x + MENU_MIN + 2.0 * FRAME - 1.0, row_y),
        edge_open,
        "the menu is `menu-min` and its frame wide"
    );
}

/// PgUp and PgDn move by a page, the rows that show: in a menu of 30 items, one that does not hold them, a page is
/// neither one item nor the whole list.
#[test]
fn pgup_and_pgdn_move_a_page_in_a_menu_longer_than_one() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitMenuHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.frame();
    let last = 29;
    // The item the keys reach, read from what was chosen: Enter chooses and closes.
    let index = |harness: &KitMenuHarness| -> usize {
        chosen(harness)
            .strip_prefix("item-")
            .and_then(|number| number.parse().ok())
            .expect("an item of the long menu was chosen")
    };

    // A click opens the menu with nothing highlighted, ↓ is the first item, PgDn goes a page down.
    headless.click(
        harness.get_paged_x() + ROW_X / 2.0,
        harness.get_button_height() / 2.0,
    );
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::PageDown);
    headless.press_key(Key::Return);
    faded_out(&mut headless);
    let page = index(&harness);
    assert!(
        page > 1 && page < last,
        "PgDn from the first item stops between it and the last, not on item {page}"
    );

    // ↑ opens on the last item; PgUp goes up by the same page.
    headless.press_key(Key::UpArrow);
    headless.press_key(Key::PageUp);
    headless.press_key(Key::Return);
    faded_out(&mut headless);
    assert_eq!(index(&harness), last - page, "PgUp goes up by a page");

    // A second PgDn would pass the end: it stops on the last item.
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::PageDown);
    headless.press_key(Key::PageDown);
    headless.press_key(Key::Return);
    faded_out(&mut headless);
    assert_eq!(index(&harness), last, "PgDn stops on the last item");
}

#[test]
fn popups_flip_and_stay_inside_the_window() {
    let _headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitMenuHarness::new().expect("the harness compiles");
    let viewport = harness.global::<Viewport>();
    viewport.set_width(800.0);
    viewport.set_height(600.0);
    let place = harness.global::<Placement>();

    // Room below: the preferred side.
    let top_left = anchor(10.0, 10.0, 80.0, 28.0);
    let side = place.invoke_side(
        top_left.clone(),
        200.0,
        300.0,
        PopupSide::Bottom,
        GAP,
        MARGIN,
    );
    assert_eq!(side, PopupSide::Bottom);
    assert_eq!(
        place.invoke_y(
            top_left.clone(),
            300.0,
            side,
            PopupAlign::Start,
            GAP,
            MARGIN
        ),
        42.0
    );

    // No room below a button at the bottom: it flips up.
    let bottom_right = anchor(720.0, 572.0, 80.0, 28.0);
    let side = place.invoke_side(
        bottom_right.clone(),
        200.0,
        300.0,
        PopupSide::Bottom,
        GAP,
        MARGIN,
    );
    assert_eq!(side, PopupSide::Top);
    assert_eq!(
        place.invoke_y(
            bottom_right.clone(),
            300.0,
            side,
            PopupAlign::Start,
            GAP,
            MARGIN
        ),
        268.0
    );
    // Lined up on the button's start edge it would leave the window: moved back to the margin.
    assert_eq!(
        place.invoke_x(
            bottom_right.clone(),
            200.0,
            side,
            PopupAlign::Start,
            GAP,
            MARGIN
        ),
        592.0
    );
    // Lined up on its end edge (600) it would touch the window's edge: also kept 8 px inside.
    assert_eq!(
        place.invoke_x(
            bottom_right.clone(),
            200.0,
            side,
            PopupAlign::End,
            GAP,
            MARGIN
        ),
        592.0
    );
    assert_eq!(
        place.invoke_x(bottom_right, 60.0, side, PopupAlign::Center, GAP, MARGIN),
        730.0
    );

    // Taller than the room on either side (310 px below, 238 above): the side with more room, cut to it, so the
    // list scrolls.
    let middle = anchor(100.0, 250.0, 80.0, 28.0);
    let side = place.invoke_side(middle.clone(), 200.0, 900.0, PopupSide::Bottom, GAP, MARGIN);
    assert_eq!(side, PopupSide::Bottom);
    assert_eq!(
        place.invoke_fitted_height(middle, 900.0, side, GAP, MARGIN),
        310.0
    );

    // A submenu at the right edge opens to the left.
    let item = anchor(600.0, 100.0, 200.0, 24.0);
    let side = place.invoke_side(item.clone(), 220.0, 100.0, PopupSide::Right, -4.0, MARGIN);
    assert_eq!(side, PopupSide::Left);
    assert_eq!(
        place.invoke_x(item, 220.0, side, PopupAlign::Start, -4.0, MARGIN),
        384.0
    );
}

/// The exit fade: a menu fades out over `Motion.fast` before its popup closes, whatever closes it (Esc, a choice, a
/// click outside, a submenu's ←). For the user it is closed at once: `is-open`, `closed` and the focus have left it,
/// a click in it does nothing, and ↓ on the button reopens it afresh. Under reduced motion it closes at once.
#[test]
fn a_menu_fades_out_before_it_closes() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitMenuHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.frame();
    let button = harness.get_button_height();
    // Inside Paste's row, which nothing highlights here.
    let inside = (ROW_X, button + FIRST_ROW + ROW * 2.0 + ROW / 2.0);
    let ground = rgb(&headless, inside.0, inside.1);
    let open_by_click = |headless: &mut Headless| {
        headless.click(ROW_X, button / 2.0);
        headless.advance(FADE);
        headless.frame();
    };
    let mid_exit = |headless: &mut Headless| {
        headless.advance(INTO_EXIT);
        headless.frame();
        rgb(headless, inside.0, inside.1)
    };
    open_by_click(&mut headless);
    let menu = rgb(&headless, inside.0, inside.1);
    assert_ne!(menu, ground, "the menu is drawn");

    // Esc: closed for the user at once, still drawn, fading, in the next frame.
    headless.press_key(Key::Escape);
    assert!(!harness.get_corner_open(), "Esc closes the menu at once");
    assert_eq!(harness.global::<KitMenuProbe>().get_closed(), 1);
    let fading = mid_exit(&mut headless);
    assert!(
        fading != menu && fading != ground,
        "the menu fades out: {menu:?} → {fading:?} → {ground:?}"
    );
    // The focus came back to the button at once: ↓ during the fade reopens the menu afresh, fully drawn after its
    // fade in.
    headless.press_key(Key::DownArrow);
    assert!(
        harness.get_corner_open(),
        "↓ during the fade reopens the menu"
    );
    headless.advance(FADE);
    headless.frame();
    assert_eq!(
        rgb(&headless, inside.0, inside.1),
        menu,
        "the reopened menu is whole"
    );

    // A click in a fading menu does nothing; once the fade ends, the popup is gone.
    headless.press_key(Key::Escape);
    let _ = mid_exit(&mut headless);
    headless.click(inside.0, inside.1);
    assert_eq!(
        chosen(&harness),
        "",
        "a click in a fading menu does nothing"
    );
    faded_out(&mut headless);
    assert_eq!(
        rgb(&headless, inside.0, inside.1),
        ground,
        "the popup closes at the end of the fade"
    );

    // A choice fades out too, and arrives once the fade has ended.
    open_by_click(&mut headless);
    headless.click(ROW_X, button + FIRST_ROW + ROW / 2.0 + ROW);
    assert!(
        !harness.get_corner_open(),
        "choosing closes the menu at once"
    );
    let fading = mid_exit(&mut headless);
    assert!(
        fading != menu && fading != ground,
        "a chosen menu fades out"
    );
    assert_eq!(chosen(&harness), "", "the choice waits for the fade");
    faded_out(&mut headless);
    assert_eq!(chosen(&harness), "cut", "the choice arrives after the fade");

    // A press outside fades it out, and does only that: the button pressed there does not open its own menu.
    open_by_click(&mut headless);
    headless.click(
        harness.get_hinted_x() + ROW_X,
        harness.get_button_height() / 2.0,
    );
    assert!(
        !harness.get_corner_open(),
        "a press outside closes the menu at once"
    );
    assert!(
        !harness.get_hinted_open(),
        "a press outside only closes the menu"
    );
    let fading = mid_exit(&mut headless);
    assert!(
        fading != menu && fading != ground,
        "a menu closed by a press outside fades out"
    );
    faded_out(&mut headless);

    // A submenu closed with ← fades out too, the top level staying.
    let sort_row = button + FIRST_ROW + ROW * 4.0 + SEPARATOR + ROW / 2.0;
    let in_submenu = (ROW_X + MENU_MIN + 2.0 * FRAME + ROW_X, sort_row);
    let submenu_ground = rgb(&headless, in_submenu.0, in_submenu.1);
    headless.click(ROW_X, button / 2.0);
    headless.press_key(Key::DownArrow);
    headless.type_text("s");
    headless.press_key(Key::RightArrow);
    headless.advance(FADE);
    headless.frame();
    let submenu = rgb(&headless, in_submenu.0, in_submenu.1);
    assert_ne!(submenu, submenu_ground, "the submenu is drawn");
    headless.press_key(Key::LeftArrow);
    headless.advance(INTO_EXIT);
    headless.frame();
    let fading = rgb(&headless, in_submenu.0, in_submenu.1);
    assert!(
        fading != submenu && fading != submenu_ground,
        "a submenu fades out: {submenu:?} → {fading:?} → {submenu_ground:?}"
    );
    assert!(harness.get_corner_open(), "← closes the submenu only");
    headless.press_key(Key::Escape);
    faded_out(&mut headless);

    // Reduced motion: no fade, the popup is gone in the very next frame.
    harness.set_reduced(true);
    headless.frame();
    headless.click(ROW_X, button / 2.0);
    headless.frame();
    assert_eq!(
        rgb(&headless, inside.0, inside.1),
        menu,
        "under reduced motion the menu is whole at once"
    );
    headless.press_key(Key::Escape);
    headless.frame();
    assert_eq!(
        rgb(&headless, inside.0, inside.1),
        ground,
        "under reduced motion the menu closes at once"
    );
    // Its popup is gone too: open, Esc, then at once a click on the button, which reaches it and opens the menu again.
    headless.click(ROW_X, button / 2.0);
    headless.press_key(Key::Escape);
    headless.click(ROW_X, button / 2.0);
    assert!(
        harness.get_corner_open(),
        "under reduced motion the next click reaches the window at once"
    );
    headless.press_key(Key::Escape);
    harness.set_reduced(false);
}

/// A choice that closes the menu runs once its fade has ended and its popup has closed, as Windows runs a menu's
/// command after its fade: Slint gives the focus back to what had it when a popup opened as that popup closes
/// (`window.rs`, close_popup_impl), so a dialog opened earlier would lose it to the button behind it.
#[test]
fn a_dialog_opened_by_a_choice_keeps_the_focus() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitMenuHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.frame();
    let (x, y, button) = (
        harness.get_opener_x(),
        harness.get_opener_y(),
        harness.get_button_height(),
    );

    // The pointer chooses «Ask…»: the menu is closed at once, the dialog opens once it has faded out.
    headless.click(x + ROW_X, y + button / 2.0);
    headless.advance(FADE);
    headless.frame();
    assert!(harness.get_opener_open(), "a click opens the menu");
    headless.click(x + ROW_X, y + button + FIRST_ROW + ROW / 2.0);
    assert!(
        !harness.get_opener_open(),
        "choosing closes the menu at once"
    );
    faded_out(&mut headless);
    headless.frame();
    assert!(harness.get_asking(), "the choice opened the dialog");

    // Enter reaches the dialog's default action, not the button behind it, which would open its menu again.
    headless.press_key(Key::Return);
    headless.frame();
    assert!(
        !harness.get_opener_open(),
        "Enter does not reach the button behind the dialog"
    );
    assert_eq!(
        harness.get_answers(),
        1,
        "Enter chooses the dialog's default action"
    );
    assert!(
        !harness.get_asking(),
        "the default action closes the dialog"
    );
    faded_out(&mut headless);

    // The keys choose «Ask…» (the dialog gave the focus back to the opener): Esc then reaches the dialog.
    headless.press_key(Key::DownArrow);
    assert!(harness.get_opener_open(), "↓ on the opener opens its menu");
    headless.press_key(Key::Return);
    faded_out(&mut headless);
    headless.frame();
    assert!(harness.get_asking(), "Enter in the menu opened the dialog");
    headless.press_key(Key::Escape);
    headless.frame();
    assert!(
        !harness.get_asking(),
        "Esc reaches the dialog and closes it"
    );
    faded_out(&mut headless);
}

/// Every pixel of a rectangle, to see whether anything was drawn over it.
fn area(
    headless: &Headless,
    columns: std::ops::Range<f32>,
    rows: std::ops::Range<f32>,
) -> Vec<[u8; 4]> {
    let mut pixels = Vec::new();
    for y in rows.start as usize..rows.end as usize {
        for x in columns.start as usize..columns.end as usize {
            pixels.push(headless.pixel(x, y));
        }
    }
    pixels
}

/// A menu row's tooltip, drawn over the menu: a disabled item says why after the delay, a cut label says its whole
/// text, a label that fits says nothing; the keys' highlight shows it at once, and closing the menu takes it away.
#[test]
fn a_menu_rows_tooltip_shows_over_the_menu() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitMenuHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.frame();
    let (x, y, button) = (
        harness.get_tipped_x(),
        harness.get_tipped_y(),
        harness.get_button_height(),
    );
    let row_top = |index: f32| y + button + FIRST_ROW + ROW * index;
    let row = |index: f32| (x + ROW_X, row_top(index) + ROW / 2.0);
    let entries = harness.global::<KitMenuProbe>().get_tipped();
    let cut_label = entries
        .row_data(1)
        .expect("the cut entry")
        .label
        .to_string();
    let reason = entries
        .row_data(0)
        .expect("the disabled entry")
        .reason
        .to_string();

    headless.click(x + ROW_X, y + button / 2.0);
    headless.advance(FADE);
    headless.frame();
    assert!(harness.get_tipped_open(), "the menu is open");

    // The disabled «Gone»: after the delay its reason shows under it, over the rows below, so drawn over the menu.
    let (gone_x, gone_y) = row(0.0);
    headless.hover(gone_x, gone_y);
    headless.frame();
    let below = |headless: &Headless| {
        area(
            headless,
            x + FRAME..x + MENU_MIN - FRAME,
            row_top(1.0)..row_top(3.0),
        )
    };
    let menu_only = below(&headless);
    assert_eq!(bubble(&harness), None, "no tooltip before the delay");
    headless.wait(AFTER_TOOLTIP_DELAY);
    headless.frame();
    assert_eq!(
        bubble(&harness).as_deref(),
        Some(reason.as_str()),
        "the disabled item says why"
    );
    assert_ne!(
        below(&headless),
        menu_only,
        "the reason's bubble is drawn over the menu, not under it"
    );
    save_shot(&headless, "row-tooltip-reason");

    // The cut label says its whole text; the label that fits says nothing.
    let (cut_x, cut_y) = row(1.0);
    headless.hover(cut_x, cut_y);
    headless.wait(AFTER_TOOLTIP_DELAY);
    headless.frame();
    assert_eq!(
        bubble(&harness).as_deref(),
        Some(cut_label.as_str()),
        "the cut label says its whole text"
    );
    let (fits_x, fits_y) = row(2.0);
    headless.hover(fits_x, fits_y);
    headless.wait(AFTER_TOOLTIP_DELAY);
    headless.frame();
    assert_eq!(bubble(&harness), None, "a label that fits has no tooltip");

    // The keys' highlight on the cut label shows its tooltip at once, as keyboard focus does.
    headless.press_key(Key::UpArrow);
    headless.frame();
    assert_eq!(
        bubble(&harness).as_deref(),
        Some(cut_label.as_str()),
        "the highlight from the keys shows the tooltip at once"
    );

    // Closing the menu takes its tooltip away at once, while the menu still fades out.
    headless.press_key(Key::Escape);
    headless.frame();
    assert_eq!(bubble(&harness), None, "the tooltip goes with its menu");
    faded_out(&mut headless);

    // Opened from the keys, the menu highlights «Gone»: its reason shows once the menu has risen into place, and stays.
    headless.press_key(Key::Return);
    headless.advance(FADE);
    headless.frame();
    assert!(
        harness.get_tipped_open(),
        "Enter on the button opens the menu"
    );
    assert_eq!(
        bubble(&harness).as_deref(),
        Some(reason.as_str()),
        "the first item's reason shows when the keys open the menu"
    );
    headless.press_key(Key::Escape);
    faded_out(&mut headless);
}

/// The headless window with the menu harness shown, and the point of the context menu's area a touch goes down on.
fn touch_harness() -> (Headless, KitMenuHarness, (f32, f32)) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitMenuHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.frame();
    let point = (ROW_X, harness.get_area_y() + ROW);
    (headless, harness, point)
}

/// A touch held on the context menu's area opens its menu after `long-press`, while the finger is still down, at the
/// point it went down; a finger trembling under `drag-start` is still held, and lifting it chooses nothing.
#[test]
fn a_long_touch_opens_the_context_menu_where_it_went_down() {
    let (mut headless, harness, (x, y)) = touch_harness();
    headless.touch_down(x, y);
    headless.frame();
    headless.touch_move(x + UNDER_DRAG_START, y + UNDER_DRAG_START);
    headless.frame();
    headless.wait(SHORT_OF_LONG_PRESS);
    assert!(!harness.get_area_open(), "not before `long-press`");
    headless.wait(PAST_LONG_PRESS);
    assert!(
        harness.get_area_open(),
        "a touch held `long-press` opens the context menu"
    );
    headless.touch_up(x + UNDER_DRAG_START, y + UNDER_DRAG_START);
    headless.wait(FADE);
    assert!(harness.get_area_open(), "lifting the finger leaves it open");
    assert_eq!(chosen(&harness), "", "and chooses nothing");

    // It opened where the finger went down: its first row is just under that point.
    headless.click(x + ROW_X, y + FIRST_ROW + ROW / 2.0);
    faded_out(&mut headless);
    assert_eq!(chosen(&harness), "copy");
}

/// A touch lifted before `long-press` is a tap: no menu, then or later.
#[test]
fn a_touch_lifted_before_the_long_press_opens_nothing() {
    let (mut headless, harness, (x, y)) = touch_harness();
    headless.touch_down(x, y);
    headless.frame();
    headless.wait(SHORT_OF_LONG_PRESS);
    headless.touch_up(x, y);
    headless.frame();
    headless.wait(PAST_LONG_PRESS);
    assert!(!harness.get_area_open(), "a tap opens no context menu");
}

/// A touch that moves `drag-start` away is a drag or a scroll: holding it there opens nothing.
#[test]
fn a_touch_that_moves_opens_nothing() {
    let (mut headless, harness, (x, y)) = touch_harness();
    headless.touch_down(x, y);
    headless.frame();
    headless.touch_move(x, y + DRAG_START);
    headless.frame();
    headless.wait(SHORT_OF_LONG_PRESS);
    headless.wait(PAST_LONG_PRESS);
    assert!(
        !harness.get_area_open(),
        "a touch that moved opens no context menu"
    );
    headless.touch_up(x, y + DRAG_START);
}

/// The long press is a touch's or a pen's: the mouse held down as long opens nothing, as on Windows.
#[test]
fn a_long_mouse_press_opens_nothing() {
    let (mut headless, harness, (x, y)) = touch_harness();
    headless.press(x, y);
    headless.frame();
    headless.wait(SHORT_OF_LONG_PRESS);
    headless.wait(PAST_LONG_PRESS);
    assert!(
        !harness.get_area_open(),
        "a held mouse button opens no context menu"
    );
    headless.release(x, y);
}
