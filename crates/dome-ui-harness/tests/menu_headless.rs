//! The Menu off screen (`crates/dome-ui/ui/components/menu/menu.slint`, `docs/slint.md` › Layers and collisions), on
//! its test window `KitMenuHarness`: opening and choosing with the pointer and the keyboard, the type-ahead, submenus
//! three levels deep, disabled items, the keys going round and paging, the focus coming back to the button, the
//! context menu (a long touch too, never a held mouse), a submenu opening only once the pointer rests on its row, a
//! sibling row taking over from an open submenu once the pointer rests on it but not on a diagonal move past it, the
//! rows' and the button's sizes, a long label cut, the shortcut in a MenuButton's tooltip, a menu matching its
//! button's width, PgUp and PgDn on a menu longer than a page, the exit fade, a choice arriving after it (so a dialog
//! it opens keeps the focus), a row's tooltip over the menu, and where popups go near the window's edges
//! (`Placement`); a MenuButton passing the chosen item's index; and what a screen reader hears: one expandable
//! MenuButton, the rows as list items, a disabled one with its reason, a radio row checked; a disabled MenuButton
//! ignores a screen reader's press and says why in its tooltip; a disabled context area asks for nothing from the
//! keys; a press outside every level closes a menu with a submenu open, one on the top level only the submenu;
//! `closed` comes after the choice, and the focus it moves stays; a searchable menu highlights the first of entries
//! given after the text, and closes at the first Esc without `escape-clears`.
//!
//! `DISKDOME_KIT_SHOTS=<folder>` also saves the menus open near both corners, for a look.

use crate::generated::{
    KitMenuHarness, KitMenuProbe, MenuEntry, Placement, PopupAlign, PopupAnchor, PopupSide,
    Viewport,
};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{bubble, description, only};
use dome_ui_headless::waits::{
    INTO_EXIT_FADE, PAST_BASE, PAST_TOOLTIP_DELAY, SHORT_OF_TYPEAHEAD_RESET,
};
use i_slint_backend_testing::AccessibleRole;
use slint::platform::Key;
use slint::{ComponentHandle, Model, ModelRc, VecModel};

dome_ui_harness::test_window!("kit-menu-harness");

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// How many moves take the pointer from a menu's button onto a row.
const MOVES: u32 = 4;
/// `Size.menu-item` at normal density.
const ROW: f32 = 24.0;
/// From the button's bottom edge to the first row's top: `popup-gap` 4, the frame's 1 px edge, `menu-pad` 4.
const FIRST_ROW: f32 = 9.0;
/// A point inside the menu's rows, away from the frame's edge.
const ROW_X: f32 = 40.0;
/// The same window size `DomeWindow` tells the popups.
const MARGIN: f32 = 8.0;
const GAP: f32 = 4.0;
/// A part of the menu's fade (`Motion.base`, 140 ms, in `PopupSurface`): the menu shows, not yet at its final colour.
const INTO_FADE: std::time::Duration = std::time::Duration::from_millis(30);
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
/// Under a button, inside its tooltip's bubble: `popup-gap` 4 below the button, then the bubble's edge and padding.
const UNDER_BUTTON: f32 = 4.0 + 6.0;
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
/// Away from every level of the corner menu, its submenus included.
const OUTSIDE: (f32, f32) = (WIDTH as f32 * 0.75, HEIGHT as f32 / 2.0);

/// The prefix of this test's shots (`Headless::save_shot`).
const SHOTS: &str = "menu";

/// Lets a closing menu finish its exit fade (`Motion.fast`): until then its popup is still shown and takes the
/// pointer, as a click in the window would reach it.
fn faded_out(headless: &mut Headless) {
    headless.advance(PAST_BASE);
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
fn colour_at(headless: &Headless, x: f32, y: f32) -> [u8; 3] {
    let [r, g, b, _] = headless.pixel(x as usize, y as usize);
    [r, g, b]
}

fn open() -> (Headless, KitMenuHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitMenuHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.frame();
    (headless, harness)
}

/// The middle of the corner menu's row `index`, counted from its first one, above the separator.
fn corner_row(harness: &KitMenuHarness, index: f32) -> f32 {
    harness.get_button_height() + FIRST_ROW + ROW * index + ROW / 2.0
}

/// Leaves the keyboard focus on the corner button, its menu closed: a click opens it and Esc closes it.
fn focus_button(headless: &mut Headless, harness: &KitMenuHarness) {
    headless.click(ROW_X, harness.get_button_height() / 2.0);
    headless.frame();
    headless.press_key(Key::Escape);
    faded_out(headless);
}

#[test]
fn an_empty_menu_keeps_one_row_for_its_text() {
    let (_headless, harness) = open();

    // A row, the frame's 1 px edges and its 4 px padding.
    assert_eq!(harness.get_empty_height(), ROW + 2.0 * (1.0 + 4.0));
}

/// The fade in of `docs/slint.md` › Motion: the first frame is not yet the menu's final colour, the frame after the
/// fade is.
#[test]
fn a_click_opens_the_menu_and_it_fades_in() {
    let (mut headless, harness) = open();
    let button = harness.get_button_height();

    let inside = (ROW_X, corner_row(&harness, 2.0));
    let before = colour_at(&headless, inside.0, inside.1);
    headless.click(ROW_X, button / 2.0);
    // A part of the fade passes first: at its very start the menu is not drawn at all.
    headless.advance(INTO_FADE);
    headless.frame();
    let first = colour_at(&headless, inside.0, inside.1);
    headless.advance(PAST_BASE);
    headless.frame();
    let last = colour_at(&headless, inside.0, inside.1);
    assert!(
        first != last && first != before,
        "the menu fades in: {before:?} → {first:?} → {last:?}"
    );
    assert!(harness.get_corner_open(), "a click opens the menu");
    headless.save_shot(SHOTS, "corner");
}

#[test]
fn a_click_on_an_item_chooses_it_and_closes_the_menu() {
    let (mut headless, harness) = open();
    headless.click(ROW_X, harness.get_button_height() / 2.0);
    headless.advance(PAST_BASE);
    headless.frame();

    headless.click(ROW_X, corner_row(&harness, 1.0));
    assert!(!harness.get_corner_open(), "choosing closes the menu");
    // The choice, then `closed`, arrive once the menu has faded out.
    faded_out(&mut headless);
    assert_eq!(chosen(&harness), "cut");
    assert_eq!(harness.global::<KitMenuProbe>().get_closed(), 1);
}

#[test]
fn a_disabled_item_keeps_the_menu_open_until_esc() {
    let (mut headless, harness) = open();

    headless.click(ROW_X, harness.get_button_height() / 2.0);
    headless.frame();
    headless.click(ROW_X, corner_row(&harness, 4.0) + FIRST_ROW);
    assert!(
        harness.get_corner_open(),
        "a disabled item keeps the menu open"
    );
    headless.press_key(Key::Escape);
    assert!(!harness.get_corner_open(), "Esc closes the menu");
}

#[test]
fn down_on_the_button_opens_on_the_first_item_and_enter_chooses() {
    let (mut headless, harness) = open();
    // Esc gave the focus back to the button.
    focus_button(&mut headless, &harness);

    headless.press_key(Key::DownArrow);
    assert!(harness.get_corner_open(), "↓ on the button opens the menu");
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Return);
    faded_out(&mut headless);
    assert_eq!(chosen(&harness), "paste", "↓ twice from Copy reaches Paste");
}

/// The last item, Delete, is disabled, so Enter does nothing there; ↑ goes to Sort, ↑ again skips the separator to
/// Paste.
#[test]
fn up_on_the_button_opens_on_the_last_item_and_skips_the_separator() {
    let (mut headless, harness) = open();
    focus_button(&mut headless, &harness);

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
}

#[test]
fn a_typed_letter_moves_to_the_next_item_starting_with_it_and_goes_round() {
    let (mut headless, harness) = open();
    focus_button(&mut headless, &harness);

    // ↓ opens on Copy; «c» moves to the next item starting with c, Cut.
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
}

/// Letters each closer than `typeahead-reset` to the last make one search, however long it lasts: «c» Cut, «co» Copy,
/// «cop» stays on Copy. Were the reset counted from the first letter, «p» alone would reach Paste.
#[test]
fn letters_closer_than_the_typeahead_reset_make_one_search() {
    let (mut headless, harness) = open();
    focus_button(&mut headless, &harness);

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
}

/// → opens a submenu on its first item, ← closes only it.
#[test]
fn left_closes_the_submenu_only_and_gives_the_focus_back_to_the_top_level() {
    let (mut headless, harness) = open();
    focus_button(&mut headless, &harness);

    headless.press_key(Key::DownArrow);
    headless.type_text("s");
    headless.press_key(Key::RightArrow);
    headless.frame();
    headless.save_shot(SHOTS, "submenu");
    headless.press_key(Key::LeftArrow);
    assert!(harness.get_corner_open(), "← closes the submenu only");
    // The focus is back on the top level: Esc closes the whole menu. Were ← to do nothing, the focus would still be
    // in the submenu and this Esc would close that level only.
    headless.press_key(Key::Escape);
    assert!(
        !harness.get_corner_open(),
        "after ← the focus is on the top level, so Esc closes the menu"
    );
}

#[test]
fn enter_in_a_submenu_chooses_and_closes_the_whole_menu() {
    let (mut headless, harness) = open();
    focus_button(&mut headless, &harness);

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
}

#[test]
fn tab_closes_the_menu() {
    let (mut headless, harness) = open();
    focus_button(&mut headless, &harness);

    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Tab);
    assert!(!harness.get_corner_open(), "Tab closes the menu");
}

/// The far corner: the menu opens above the button and inside the window.
#[test]
fn a_button_in_the_far_corner_opens_its_menu() {
    let (mut headless, harness) = open();

    let far = (
        harness.get_far_x() + 4.0,
        harness.get_far_y() + harness.get_button_height() / 2.0,
    );
    headless.click(far.0, far.1);
    headless.frame();
    assert!(harness.get_far_open());
    headless.save_shot(SHOTS, "far-corner");
}

#[test]
fn a_right_click_opens_the_context_menu() {
    let (mut headless, harness) = open();

    // At the pointer.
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
}

#[test]
fn the_menu_key_opens_the_context_menu_and_esc_closes_it() {
    let (headless, harness) = open();

    // With the focus inside the area.
    harness.invoke_focus_area();
    headless.press_key(Key::Menu);
    assert!(
        harness.get_area_open(),
        "the Menu key opens the context menu"
    );
    headless.press_key(Key::Escape);
    assert!(!harness.get_area_open());
}

/// A disabled area asks for no menu from the keys either, though Slint hands the focused child's Menu key up to it.
#[test]
fn the_menu_key_in_a_disabled_area_asks_for_nothing() {
    let (headless, harness) = open();
    harness.invoke_focus_off_area();
    headless.press_key(Key::Menu);
    assert_eq!(
        harness.get_off_area_requests(),
        0,
        "a disabled area opens no menu"
    );
}

#[test]
fn shift_f10_opens_the_context_menu() {
    let (mut headless, harness) = open();

    harness.invoke_focus_area();
    headless.press_key_with(Key::Shift, Key::F10);
    assert!(harness.get_area_open(), "Shift+F10 opens the context menu");
    headless.press_key(Key::Escape);
}

/// With `passes-outside-click` (a select's list), a press outside closes the menu and also reaches what it falls on:
/// the button pressed there opens its own menu (without it, it only closes:
/// `a_press_outside_fades_the_menu_out_and_does_only_that`).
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
    let (mut headless, harness) = open();
    let button = harness.get_button_height();
    // Copy, Cut, Paste, a separator, Sort (its submenu's first row level with it), Delete.
    let paste_row = button + FIRST_ROW + ROW * 2.0 + ROW / 2.0;
    let sort_row = button + FIRST_ROW + ROW * 3.0 + SEPARATOR + ROW / 2.0;
    let in_submenu = (ROW_X + MENU_MIN + 2.0 * FRAME + ROW_X, sort_row);
    headless.click(ROW_X, button / 2.0);
    headless.wait(PAST_BASE);
    let ground = colour_at(&headless, in_submenu.0, in_submenu.1);

    headless.hover(ROW_X, sort_row);
    headless.wait(SUBMENU_STEP);
    headless.hover(ROW_X, paste_row);
    headless.wait(SUBMENU_STEP);
    headless.hover(ROW_X, sort_row);
    headless.wait(SHORT_OF_SUBMENU);
    assert_eq!(
        colour_at(&headless, in_submenu.0, in_submenu.1),
        ground,
        "back on its row, the submenu waits the whole delay again"
    );
    headless.wait(AFTER_SUBMENU);
    assert_ne!(
        colour_at(&headless, in_submenu.0, in_submenu.1),
        ground,
        "then it opens"
    );
    headless.press_key(Key::Escape);
    headless.press_key(Key::Escape);
    faded_out(&mut headless);
}

/// The corner menu's Paste and Sort rows, and a point of Sort's submenu level with Sort, the window's own colour
/// there taken before the menu opens; the menu then opened and Sort's submenu opened by the pointer resting on Sort.
fn sort_submenu_open(
    headless: &mut Headless,
    harness: &KitMenuHarness,
) -> (f32, f32, (f32, f32), [u8; 3]) {
    let button = harness.get_button_height();
    // Copy, Cut, Paste, a separator, Sort (its submenu's first row level with it), Delete.
    let paste_row = button + FIRST_ROW + ROW * 2.0 + ROW / 2.0;
    let sort_row = button + FIRST_ROW + ROW * 3.0 + SEPARATOR + ROW / 2.0;
    let in_submenu = (ROW_X + MENU_MIN + 2.0 * FRAME + ROW_X, sort_row);
    let ground = colour_at(headless, in_submenu.0, in_submenu.1);
    headless.click(ROW_X, button / 2.0);
    headless.wait(PAST_BASE);
    headless.sweep((ROW_X, button / 2.0), (ROW_X, sort_row), MOVES);
    headless.wait(SHORT_OF_SUBMENU);
    headless.wait(AFTER_SUBMENU);
    assert_ne!(
        colour_at(headless, in_submenu.0, in_submenu.1),
        ground,
        "resting on Sort opens its submenu"
    );
    (paste_row, sort_row, in_submenu, ground)
}

/// While a submenu is open, the pointer resting on another row of the level under it switches to that row, as Windows'
/// menus: the submenu closes and the row is highlighted, so Enter chooses it.
#[test]
fn hovering_a_sibling_while_a_submenu_is_open_switches_to_it() {
    let (mut headless, harness) = open();
    let (paste_row, sort_row, in_submenu, ground) = sort_submenu_open(&mut headless, &harness);

    headless.sweep((ROW_X, sort_row), (ROW_X, paste_row), MOVES);
    headless.wait(SHORT_OF_SUBMENU);
    headless.wait(AFTER_SUBMENU);
    assert_eq!(
        colour_at(&headless, in_submenu.0, in_submenu.1),
        ground,
        "resting on Paste closes Sort's submenu"
    );
    assert!(harness.get_corner_open(), "the menu itself stays open");
    headless.press_key(Key::Return);
    faded_out(&mut headless);
    assert_eq!(chosen(&harness), "paste", "Paste took the highlight");
}

/// A diagonal move from Sort toward its submenu crosses Delete on the way: shorter than `submenu-delay` there, it keeps
/// the submenu open.
#[test]
fn a_diagonal_move_across_a_sibling_keeps_the_submenu() {
    let (mut headless, harness) = open();
    let (_, sort_row, in_submenu, ground) = sort_submenu_open(&mut headless, &harness);

    // To the submenu's second row: halfway there the pointer is over Delete.
    let diagonal_steps = 6;
    headless.sweep(
        (ROW_X, sort_row),
        (in_submenu.0, sort_row + ROW),
        diagonal_steps,
    );
    headless.wait(SHORT_OF_SUBMENU);
    headless.wait(AFTER_SUBMENU);
    assert_ne!(
        colour_at(&headless, in_submenu.0, in_submenu.1),
        ground,
        "the submenu stays open"
    );
    assert!(harness.get_corner_open());
    headless.press_key(Key::Escape);
    headless.press_key(Key::Escape);
    faded_out(&mut headless);
}

#[test]
fn up_on_the_first_item_goes_round_to_the_last() {
    let (mut headless, harness) = open();

    // A click opens the menu and Esc closes it: the focus is on its button.
    headless.click(ROW_X, harness.get_button_height() / 2.0);
    headless.press_key(Key::Escape);
    assert!(!harness.get_corner_open());

    // ↓ opens on Copy; ↑ goes round to Delete, then Sort, then past the separator to Paste.
    headless.press_key(Key::DownArrow);
    for _ in 0..3 {
        headless.press_key(Key::UpArrow);
    }
    headless.press_key(Key::Return);
    faded_out(&mut headless);
    assert_eq!(chosen(&harness), "paste", "↑ on the first item goes round");
}

#[test]
fn space_chooses_the_highlighted_item() {
    let (mut headless, harness) = open();
    focus_button(&mut headless, &harness);

    // ↓ opens on Copy, ↓ is Cut.
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Space);
    assert!(!harness.get_corner_open());
    faded_out(&mut headless);
    assert_eq!(chosen(&harness), "cut", "Space chooses");
}

/// ↑ opens on Delete, the last item; PgUp goes a page up, stopping on the first item, Copy.
#[test]
fn pgup_stops_on_the_first_item() {
    let (mut headless, harness) = open();
    focus_button(&mut headless, &harness);

    headless.press_key(Key::UpArrow);
    headless.press_key(Key::PageUp);
    headless.press_key(Key::Return);
    faded_out(&mut headless);
    assert_eq!(chosen(&harness), "copy", "PgUp");
}

/// PgDn from Copy stops on the last item, Delete; ↑ ↑ from there is Paste.
#[test]
fn pgdn_stops_on_the_last_item() {
    let (mut headless, harness) = open();
    focus_button(&mut headless, &harness);

    headless.press_key(Key::DownArrow);
    headless.press_key(Key::PageDown);
    headless.press_key(Key::UpArrow);
    headless.press_key(Key::UpArrow);
    headless.press_key(Key::Return);
    faded_out(&mut headless);
    assert_eq!(chosen(&harness), "paste", "PgDn");
}

#[test]
fn esc_closes_one_level_at_a_time() {
    let (mut headless, harness) = open();
    focus_button(&mut headless, &harness);

    headless.press_key(Key::DownArrow);
    headless.type_text("s");
    headless.press_key(Key::RightArrow);
    headless.press_key(Key::Escape);
    assert!(harness.get_corner_open(), "Esc closes the submenu only");
    headless.press_key(Key::Escape);
    assert!(
        !harness.get_corner_open(),
        "Esc on the top level closes the menu"
    );
}

/// Sort's last item, More, opens the same list again, where ↓ is By name. Without the third level, ↓ would go round
/// Sort's own list to By size.
#[test]
fn a_choice_in_the_third_level_closes_every_level() {
    let (mut headless, harness) = open();
    focus_button(&mut headless, &harness);

    headless.press_key(Key::DownArrow);
    headless.type_text("s");
    headless.press_key(Key::RightArrow);
    headless.press_key(Key::End);
    headless.press_key(Key::RightArrow);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Return);
    assert!(
        !harness.get_corner_open(),
        "choosing there closes every level"
    );
    faded_out(&mut headless);
    assert_eq!(chosen(&harness), "by-name", "chosen in the third level");
}

#[test]
fn shift_tab_closes_the_menu() {
    let (mut headless, harness) = open();
    focus_button(&mut headless, &harness);

    headless.press_key(Key::DownArrow);
    assert!(harness.get_corner_open());
    headless.press_key(Key::Backtab);
    assert!(!harness.get_corner_open(), "Shift+Tab closes the menu");
}

/// With `keep-open-on-check`, choosing a radio item leaves the menu open: a click opens it, ↓ is By size.
#[test]
fn a_radio_item_leaves_a_keep_open_on_check_menu_open() {
    let (mut headless, harness) = open();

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

/// As tall as its button, so the menu opens `popup-gap` under what the user sees.
#[test]
fn a_menu_button_is_as_tall_as_a_control() {
    let (_headless, harness) = open();

    assert_eq!(harness.get_button_height(), CONTROL);
}

/// The long label stops the list at `menu-max`. The rows: the long item, one separator (the leading, the repeated and
/// the trailing ones take no room), the section title and the last item.
#[test]
fn a_list_stops_at_menu_max_and_gives_stray_separators_no_room() {
    let (_headless, harness) = open();

    assert_eq!(harness.get_kinds_width(), MENU_MAX + 2.0 * FRAME);
    assert_eq!(
        harness.get_kinds_height(),
        3.0 * ROW + SEPARATOR + 2.0 * FRAME
    );
}

/// The long label is cut inside its row: its ink ends at the row's right padding, with the «…» reaching it, and never
/// runs on into the padding, which a label that could not shrink would.
#[test]
fn a_long_label_is_cut_inside_its_row() {
    let (headless, harness) = open();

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
}

/// A MenuButton's `tooltip-shortcut` gives its button a tooltip: its text fits, so only the shortcut makes the button
/// say something after a rest, in the bubble under it.
#[test]
fn a_tooltip_shortcut_shows_in_the_menu_buttons_tooltip() {
    let (mut headless, harness) = open();

    let under = (
        harness.get_hinted_x() + harness.get_hinted_width() / 2.0,
        harness.get_button_height() + UNDER_BUTTON,
    );
    let ground = colour_at(&headless, under.0, under.1);
    headless.hover(under.0, harness.get_button_height() / 2.0);
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.frame();
    assert_ne!(
        colour_at(&headless, under.0, under.1),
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
/// inside the button's width so both edges line up.
#[test]
fn a_menu_matching_its_anchor_is_exactly_as_wide_as_a_wide_button() {
    let (mut headless, harness) = open();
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
    headless.advance(PAST_BASE);
    headless.frame();
    assert!(harness.get_wide_open(), "a click opens the menu");
    let edge = colour_at(&headless, x, row_y);
    assert_eq!(
        colour_at(&headless, x + width - 1.0, row_y),
        edge,
        "the menu's right edge is the button's last column"
    );
    assert_ne!(
        colour_at(&headless, x + width, row_y),
        edge,
        "the menu ends with the button: the frame is not added to its width"
    );
}

/// Under a button narrower than `menu-min`, a menu matching its anchor still takes what its entries need and runs
/// past the button.
#[test]
fn a_menu_matching_a_narrow_button_keeps_the_lists_minimum() {
    let (mut headless, harness) = open();
    let (x, y, width) = (
        harness.get_matched_x(),
        harness.get_matched_y(),
        harness.get_matched_width(),
    );
    assert!(width < MENU_MIN, "the button is narrower than a menu");
    let row_y = y + CONTROL + FIRST_ROW + ROW / 2.0;
    let ground_at_edge = colour_at(&headless, x, row_y);
    let past_button = x + MENU_MIN;
    let before = colour_at(&headless, past_button, row_y);
    headless.click(x + width / 2.0, y + CONTROL / 2.0);
    headless.advance(PAST_BASE);
    headless.frame();
    assert!(harness.get_matched_open(), "a click opens the menu");
    let edge_open = colour_at(&headless, x, row_y);
    assert_ne!(
        edge_open, ground_at_edge,
        "the menu's left edge is on the button's"
    );
    assert_ne!(
        colour_at(&headless, past_button, row_y),
        before,
        "the menu runs past the narrow button to `menu-min`"
    );
    assert_eq!(
        colour_at(&headless, x + MENU_MIN + 2.0 * FRAME - 1.0, row_y),
        edge_open,
        "the menu is `menu-min` and its frame wide"
    );
}

/// PgUp and PgDn move by a page, the rows that show: in a menu of 30 items, one that does not hold them, a page is
/// neither one item nor the whole list.
#[test]
fn pgup_and_pgdn_move_a_page_in_a_menu_longer_than_one() {
    let (mut headless, harness) = open();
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

/// The menu harness, not shown, with an 800 × 600 window told to `Placement`.
fn placement_window() -> (Headless, KitMenuHarness) {
    let headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitMenuHarness::new().expect("the harness compiles");
    let viewport = harness.global::<Viewport>();
    viewport.set_width(800.0);
    viewport.set_height(600.0);
    (headless, harness)
}

/// A button at the window's bottom right, with no room below it.
fn bottom_right() -> PopupAnchor {
    anchor(720.0, 572.0, 80.0, 28.0)
}

#[test]
fn a_popup_takes_its_preferred_side_when_it_fits_there() {
    let (_headless, harness) = placement_window();
    let place = harness.global::<Placement>();

    // Room below.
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
}

#[test]
fn a_popup_with_no_room_below_flips_up() {
    let (_headless, harness) = placement_window();
    let place = harness.global::<Placement>();

    let bottom_right = bottom_right();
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
}

#[test]
fn a_popup_stays_inside_the_window_however_it_is_aligned() {
    let (_headless, harness) = placement_window();
    let place = harness.global::<Placement>();
    let bottom_right = bottom_right();
    let side = PopupSide::Top;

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
}

/// Taller than the room on either side (310 px below, 238 above): the side with more room, cut to it, so the list
/// scrolls.
#[test]
fn a_popup_taller_than_either_side_is_cut_to_the_roomier_one() {
    let (_headless, harness) = placement_window();
    let place = harness.global::<Placement>();

    let middle = anchor(100.0, 250.0, 80.0, 28.0);
    let side = place.invoke_side(middle.clone(), 200.0, 900.0, PopupSide::Bottom, GAP, MARGIN);
    assert_eq!(side, PopupSide::Bottom);
    assert_eq!(
        place.invoke_fitted_height(middle, 900.0, side, GAP, MARGIN),
        310.0
    );
}

#[test]
fn a_submenu_at_the_right_edge_opens_to_the_left() {
    let (_headless, harness) = placement_window();
    let place = harness.global::<Placement>();

    let item = anchor(600.0, 100.0, 200.0, 24.0);
    let side = place.invoke_side(item.clone(), 220.0, 100.0, PopupSide::Right, -4.0, MARGIN);
    assert_eq!(side, PopupSide::Left);
    assert_eq!(
        place.invoke_x(item, 220.0, side, PopupAlign::Start, -4.0, MARGIN),
        384.0
    );
}

// The exit fade: a menu fades out over `Motion.fast` before its popup closes, whatever closes it (Esc, a choice, a
// click outside, a submenu's ←). For the user it is closed at once: `is-open`, `closed` and the focus have left it, a
// click in it does nothing, and ↓ on the button reopens it afresh. Under reduced motion it closes at once.

/// Opens the corner menu with a click and lets it fade in.
fn open_by_click(headless: &mut Headless, harness: &KitMenuHarness) {
    headless.click(ROW_X, harness.get_button_height() / 2.0);
    headless.advance(PAST_BASE);
    headless.frame();
}

/// The colour at `at` part of the way through an exit fade.
fn mid_exit(headless: &mut Headless, at: (f32, f32)) -> [u8; 3] {
    headless.advance(INTO_EXIT_FADE);
    headless.frame();
    colour_at(headless, at.0, at.1)
}

/// Inside Paste's row of the corner menu, which nothing highlights in these tests.
fn in_paste_row(harness: &KitMenuHarness) -> (f32, f32) {
    (ROW_X, corner_row(harness, 2.0))
}

#[test]
fn esc_closes_the_menu_at_once_and_it_fades_out() {
    let (mut headless, harness) = open();
    let inside = in_paste_row(&harness);
    let ground = colour_at(&headless, inside.0, inside.1);
    open_by_click(&mut headless, &harness);
    let menu = colour_at(&headless, inside.0, inside.1);
    assert_ne!(menu, ground, "the menu is drawn");

    // Closed for the user at once, still drawn, fading, in the next frame.
    headless.press_key(Key::Escape);
    assert!(!harness.get_corner_open(), "Esc closes the menu at once");
    let fading = mid_exit(&mut headless, inside);
    assert!(
        fading != menu && fading != ground,
        "the menu fades out: {menu:?} → {fading:?} → {ground:?}"
    );
    assert_eq!(
        harness.global::<KitMenuProbe>().get_closed(),
        0,
        "`closed` waits for the popup to close"
    );
    faded_out(&mut headless);
    assert_eq!(harness.global::<KitMenuProbe>().get_closed(), 1);
}

/// The focus comes back to the button at once: ↓ during the fade reopens the menu afresh, fully drawn after its fade
/// in.
#[test]
fn down_during_the_exit_fade_reopens_the_menu_whole() {
    let (mut headless, harness) = open();
    let inside = in_paste_row(&harness);
    open_by_click(&mut headless, &harness);
    let menu = colour_at(&headless, inside.0, inside.1);
    headless.press_key(Key::Escape);
    let _ = mid_exit(&mut headless, inside);

    headless.press_key(Key::DownArrow);
    assert!(
        harness.get_corner_open(),
        "↓ during the fade reopens the menu"
    );
    headless.advance(PAST_BASE);
    headless.frame();
    assert_eq!(
        colour_at(&headless, inside.0, inside.1),
        menu,
        "the reopened menu is whole"
    );
}

#[test]
fn a_fading_menu_takes_no_click_and_is_gone_after_the_fade() {
    let (mut headless, harness) = open();
    let inside = in_paste_row(&harness);
    let ground = colour_at(&headless, inside.0, inside.1);
    open_by_click(&mut headless, &harness);

    headless.press_key(Key::Escape);
    let _ = mid_exit(&mut headless, inside);
    headless.click(inside.0, inside.1);
    assert_eq!(
        chosen(&harness),
        "",
        "a click in a fading menu does nothing"
    );
    faded_out(&mut headless);
    assert_eq!(
        colour_at(&headless, inside.0, inside.1),
        ground,
        "the popup closes at the end of the fade"
    );
}

#[test]
fn a_chosen_menu_fades_out_before_the_choice_arrives() {
    let (mut headless, harness) = open();
    let button = harness.get_button_height();
    let inside = in_paste_row(&harness);
    let ground = colour_at(&headless, inside.0, inside.1);
    open_by_click(&mut headless, &harness);
    let menu = colour_at(&headless, inside.0, inside.1);

    headless.click(ROW_X, button + FIRST_ROW + ROW / 2.0 + ROW);
    assert!(
        !harness.get_corner_open(),
        "choosing closes the menu at once"
    );
    let fading = mid_exit(&mut headless, inside);
    assert!(
        fading != menu && fading != ground,
        "a chosen menu fades out"
    );
    assert_eq!(chosen(&harness), "", "the choice waits for the fade");
    faded_out(&mut headless);
    assert_eq!(chosen(&harness), "cut", "the choice arrives after the fade");
}

/// And does only that: the button pressed there does not open its own menu.
#[test]
fn a_press_outside_fades_the_menu_out_and_does_only_that() {
    let (mut headless, harness) = open();
    let inside = in_paste_row(&harness);
    let ground = colour_at(&headless, inside.0, inside.1);
    open_by_click(&mut headless, &harness);
    let menu = colour_at(&headless, inside.0, inside.1);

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
    let fading = mid_exit(&mut headless, inside);
    assert!(
        fading != menu && fading != ground,
        "a menu closed by a press outside fades out"
    );
}

/// With a submenu open, a press outside every level closes them all at once, as Windows' menus and Radix's: no second
/// click for the top level.
#[test]
fn a_press_outside_with_a_submenu_open_closes_every_level() {
    let (mut headless, harness) = open();
    let _ = sort_submenu_open(&mut headless, &harness);
    headless.click(OUTSIDE.0, OUTSIDE.1);
    assert!(
        !harness.get_corner_open(),
        "the top level closes with its submenu"
    );
}

/// With a submenu open, a press on the top level closes the submenu only: the top level stays, its rows taking the next
/// click.
#[test]
fn a_press_on_the_top_level_closes_only_its_submenu() {
    let (mut headless, harness) = open();
    let (paste_row, _, in_submenu, ground) = sort_submenu_open(&mut headless, &harness);
    headless.click(ROW_X, paste_row);
    faded_out(&mut headless);
    assert!(harness.get_corner_open(), "the top level stays open");
    assert_eq!(
        colour_at(&headless, in_submenu.0, in_submenu.1),
        ground,
        "the submenu has closed"
    );
}

/// `closed` comes once the popup has closed and given the focus back, after the choice: a control `closed` focuses
/// keeps the focus, and the choice is known by then.
#[test]
fn closed_follows_the_choice_and_the_focus_it_moves_stays() {
    let (mut headless, harness) = open();
    harness.global::<KitMenuProbe>().set_close_elsewhere(true);
    open_by_click(&mut headless, &harness);
    headless.click(ROW_X, corner_row(&harness, 1.0));
    faded_out(&mut headless);
    headless.settle();
    assert_eq!(
        harness.global::<KitMenuProbe>().get_order(),
        "activated;closed;",
        "the choice, then `closed`"
    );
    assert!(
        harness.get_elsewhere_focus(),
        "the focus `closed` moved is kept"
    );
}

/// The top level stays.
#[test]
fn a_submenu_closed_with_left_fades_out() {
    let (mut headless, harness) = open();
    let button = harness.get_button_height();
    let sort_row = button + FIRST_ROW + ROW * 4.0 + SEPARATOR + ROW / 2.0;
    let in_submenu = (ROW_X + MENU_MIN + 2.0 * FRAME + ROW_X, sort_row);
    let submenu_ground = colour_at(&headless, in_submenu.0, in_submenu.1);
    headless.click(ROW_X, button / 2.0);
    headless.press_key(Key::DownArrow);
    headless.type_text("s");
    headless.press_key(Key::RightArrow);
    headless.advance(PAST_BASE);
    headless.frame();
    let submenu = colour_at(&headless, in_submenu.0, in_submenu.1);
    assert_ne!(submenu, submenu_ground, "the submenu is drawn");
    headless.press_key(Key::LeftArrow);
    let fading = mid_exit(&mut headless, in_submenu);
    assert!(
        fading != submenu && fading != submenu_ground,
        "a submenu fades out: {submenu:?} → {fading:?} → {submenu_ground:?}"
    );
    assert!(harness.get_corner_open(), "← closes the submenu only");
    headless.press_key(Key::Escape);
    faded_out(&mut headless);
}

/// No fade: the popup is gone in the very next frame.
#[test]
fn under_reduced_motion_the_menu_opens_and_closes_at_once() {
    let (mut headless, harness) = open();
    let button = harness.get_button_height();
    let inside = in_paste_row(&harness);
    let ground = colour_at(&headless, inside.0, inside.1);
    // The colour of the open menu, seen once with motion.
    open_by_click(&mut headless, &harness);
    let menu = colour_at(&headless, inside.0, inside.1);
    headless.press_key(Key::Escape);
    faded_out(&mut headless);

    harness.set_reduced(true);
    headless.frame();
    headless.click(ROW_X, button / 2.0);
    headless.frame();
    assert_eq!(
        colour_at(&headless, inside.0, inside.1),
        menu,
        "under reduced motion the menu is whole at once"
    );
    headless.press_key(Key::Escape);
    headless.frame();
    assert_eq!(
        colour_at(&headless, inside.0, inside.1),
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
}

/// A choice that closes the menu runs once its fade has ended and its popup has closed, as Windows runs a menu's
/// command after its fade: Slint gives the focus back to what had it when a popup opened as that popup closes
/// (`window.rs`, close_popup_impl), so a dialog opened earlier would lose it to the button behind it.
#[test]
fn a_dialog_opened_by_a_choice_keeps_the_focus() {
    let (mut headless, harness) = open();
    let (x, y, button) = (
        harness.get_opener_x(),
        harness.get_opener_y(),
        harness.get_button_height(),
    );

    // The pointer chooses «Ask…»: the menu is closed at once, the dialog opens once it has faded out.
    headless.click(x + ROW_X, y + button / 2.0);
    headless.advance(PAST_BASE);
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

/// The top of row `index` in the menu whose rows have tooltips.
fn tipped_row_top(harness: &KitMenuHarness, index: f32) -> f32 {
    harness.get_tipped_y() + harness.get_button_height() + FIRST_ROW + ROW * index
}

/// A point on that row: 0 is the disabled «Gone», 1 a cut label, 2 one that fits.
fn tipped_row(harness: &KitMenuHarness, index: f32) -> (f32, f32) {
    (
        harness.get_tipped_x() + ROW_X,
        tipped_row_top(harness, index) + ROW / 2.0,
    )
}

/// The pointer moves from the menu's button onto that row as a hand does, in several moves: a list that opens
/// under the pointer reads its first sight as a pointer at rest and highlights nothing until it moves again
/// (`menu-list.slint`).
fn move_onto_tipped_row(headless: &mut Headless, harness: &KitMenuHarness, index: f32) {
    let button = (
        harness.get_tipped_x() + ROW_X,
        harness.get_tipped_y() + harness.get_button_height() / 2.0,
    );
    headless.sweep(button, tipped_row(harness, index), MOVES);
}

/// Opens that menu with a click on its button and lets it fade in.
fn open_tipped(headless: &mut Headless, harness: &KitMenuHarness) {
    headless.click(
        harness.get_tipped_x() + ROW_X,
        harness.get_tipped_y() + harness.get_button_height() / 2.0,
    );
    headless.advance(PAST_BASE);
    headless.frame();
}

/// Why the disabled row is disabled, and the whole text of the cut label.
fn tipped_texts(harness: &KitMenuHarness) -> (String, String) {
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
    (reason, cut_label)
}

#[test]
fn a_disabled_rows_reason_shows_over_the_menu_after_the_delay() {
    let (mut headless, harness) = open();
    let x = harness.get_tipped_x();
    let (reason, _) = tipped_texts(&harness);
    open_tipped(&mut headless, &harness);
    assert!(harness.get_tipped_open(), "the menu is open");

    // Under the row, over the rows below, so drawn over the menu.
    let (gone_x, gone_y) = tipped_row(&harness, 0.0);
    headless.hover(gone_x, gone_y);
    headless.frame();
    let below = |headless: &Headless| {
        area(
            headless,
            x + FRAME..x + MENU_MIN - FRAME,
            tipped_row_top(&harness, 1.0)..tipped_row_top(&harness, 3.0),
        )
    };
    let menu_only = below(&headless);
    assert_eq!(bubble(&harness), None, "no tooltip before the delay");
    headless.wait(PAST_TOOLTIP_DELAY);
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
    headless.save_shot(SHOTS, "row-tooltip-reason");
}

#[test]
fn only_a_cut_label_says_its_whole_text_in_a_tooltip() {
    let (mut headless, harness) = open();
    let (_, cut_label) = tipped_texts(&harness);
    open_tipped(&mut headless, &harness);

    let (cut_x, cut_y) = tipped_row(&harness, 1.0);
    headless.hover(cut_x, cut_y);
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.frame();
    assert_eq!(
        bubble(&harness).as_deref(),
        Some(cut_label.as_str()),
        "the cut label says its whole text"
    );
    move_onto_tipped_row(&mut headless, &harness, 2.0);
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.frame();
    assert_eq!(bubble(&harness), None, "a label that fits has no tooltip");
}

/// As keyboard focus does.
#[test]
fn the_keys_highlight_shows_a_rows_tooltip_at_once() {
    let (mut headless, harness) = open();
    let (_, cut_label) = tipped_texts(&harness);
    open_tipped(&mut headless, &harness);
    // The pointer on the row under the cut label puts the highlight there, so ↑ reaches that label.
    move_onto_tipped_row(&mut headless, &harness, 2.0);
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.frame();

    headless.press_key(Key::UpArrow);
    headless.frame();
    assert_eq!(
        bubble(&harness).as_deref(),
        Some(cut_label.as_str()),
        "the highlight from the keys shows the tooltip at once"
    );
}

/// At once, while the menu still fades out.
#[test]
fn closing_the_menu_takes_its_rows_tooltip_away() {
    let (mut headless, harness) = open();
    open_tipped(&mut headless, &harness);
    // A tooltip up, from the keys' highlight on the cut label.
    move_onto_tipped_row(&mut headless, &harness, 2.0);
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.frame();
    headless.press_key(Key::UpArrow);
    headless.frame();

    headless.press_key(Key::Escape);
    headless.frame();
    assert_eq!(bubble(&harness), None, "the tooltip goes with its menu");
    faded_out(&mut headless);
}

/// Opened from the keys, the menu highlights «Gone»: its reason shows once the menu has risen into place, and stays.
#[test]
fn a_menu_opened_by_the_keys_shows_its_first_rows_reason() {
    let (mut headless, harness) = open();
    let (reason, _) = tipped_texts(&harness);
    // The focus on the button, from a menu opened and closed, the pointer left over a row that fits.
    open_tipped(&mut headless, &harness);
    move_onto_tipped_row(&mut headless, &harness, 2.0);
    headless.press_key(Key::Escape);
    faded_out(&mut headless);

    headless.press_key(Key::Return);
    headless.advance(PAST_BASE);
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
    let (headless, harness) = open();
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
    headless.wait(PAST_BASE);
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

/// A MenuButton passes on the chosen item's place, as `Menu.activated` does.
#[test]
fn a_menu_button_says_the_chosen_items_index() {
    let (mut headless, harness) = open();
    open_by_click(&mut headless, &harness);
    headless.click(ROW_X, corner_row(&harness, 2.0));
    faded_out(&mut headless);
    assert_eq!(chosen(&harness), "paste");
    assert_eq!(harness.global::<KitMenuProbe>().get_chosen_index(), 2);
}

/// Narrator meets one button, expandable, expanded while its menu is open: not a button inside a button.
#[test]
fn a_menu_button_is_one_expandable_button() {
    let (mut headless, harness) = open();
    let corner = || only(&harness, "Corner", AccessibleRole::Button);
    assert_eq!(corner().accessible_expandable(), Some(true));
    assert_eq!(corner().accessible_expanded(), Some(false));
    open_by_click(&mut headless, &harness);
    assert_eq!(
        corner().accessible_expanded(),
        Some(true),
        "its menu is open"
    );
}

/// Each row is a list item named by its label; a disabled one says why, as its description.
#[test]
fn the_rows_are_list_items_a_disabled_one_says_why() {
    let (mut headless, harness) = open();
    open_by_click(&mut headless, &harness);
    let copy = only(&harness, "Copy", AccessibleRole::ListItem);
    assert_eq!(copy.accessible_enabled(), Some(true));
    let delete = only(&harness, "Delete", AccessibleRole::ListItem);
    assert_eq!(delete.accessible_enabled(), Some(false));
    assert_eq!(
        description(&harness, "Delete", AccessibleRole::ListItem),
        "Nothing selected"
    );
}

/// A radio item is checkable, checked on the chosen one.
#[test]
fn a_radio_row_says_whether_it_is_checked() {
    let (mut headless, harness) = open();
    headless.click(
        harness.get_hinted_x() + ROW_X,
        harness.get_button_height() / 2.0,
    );
    headless.advance(PAST_BASE);
    headless.frame();
    assert!(harness.get_hinted_open());
    let row = |label: &str| only(&harness, label, AccessibleRole::ListItem);
    assert_eq!(row("By size").accessible_checkable(), Some(true));
    assert_eq!(row("By size").accessible_checked(), Some(true));
    assert_eq!(row("By name").accessible_checked(), Some(false));
}

/// A disabled MenuButton says why on hover (§ 6.13): its tooltip is its `Button`'s.
#[test]
fn a_disabled_menu_button_says_why_in_its_tooltip() {
    let (mut headless, harness) = open();
    headless.hover(harness.get_off_x(), harness.get_off_y());
    headless.wait(PAST_TOOLTIP_DELAY);
    assert_eq!(bubble(&harness).as_deref(), Some("Locked while scanning"));
}

/// A disabled MenuButton ignores a screen reader's press: neither its default action nor expand opens the menu.
#[test]
fn a_disabled_menu_buttons_actions_leave_the_menu_closed() {
    let (mut headless, harness) = open();
    let off = only(&harness, "Off", AccessibleRole::Button);

    off.invoke_accessible_default_action();
    headless.settle();
    headless.wait(PAST_BASE);
    assert!(!harness.get_off_open(), "the default action opens nothing");

    off.invoke_accessible_expand_action();
    headless.settle();
    headless.wait(PAST_BASE);
    assert!(!harness.get_off_open(), "expand opens nothing");
}

/// Items `ids` as a searchable menu's entries.
fn late_entries(ids: &[&str]) -> ModelRc<MenuEntry> {
    ModelRc::new(VecModel::from(
        ids.iter()
            .map(|id| MenuEntry {
                id: (*id).into(),
                label: (*id).into(),
                ..MenuEntry::default()
            })
            .collect::<Vec<_>>(),
    ))
}

/// A searchable menu whose owner answers after the text (a palette's files, found on a worker): opened with nothing to
/// highlight, its entries come later and Enter chooses the first.
#[test]
fn entries_given_after_the_text_get_their_first_item_highlighted() {
    let (mut headless, harness) = open();
    harness.invoke_open_late();
    headless.advance(PAST_BASE);
    headless.frame();
    assert!(harness.get_late_open());
    harness.set_late_entries(late_entries(&["first", "second"]));
    headless.frame();
    headless.press_key(Key::Return);
    faded_out(&mut headless);
    assert_eq!(chosen(&harness), "first");
}

/// Without `escape-clears` (a command palette) Esc closes the menu at once, its text not cleared first.
#[test]
fn esc_closes_a_menu_that_does_not_clear_first_whatever_its_text() {
    let (mut headless, harness) = open();
    harness.set_late_escape_clears(false);
    harness.set_late_entries(late_entries(&["first"]));
    harness.invoke_open_late();
    headless.advance(PAST_BASE);
    headless.frame();
    headless.type_keys("fi");
    headless.press_key(Key::Escape);
    headless.frame();
    assert!(!harness.get_late_open(), "one Esc closes it");
}
