//! The Select off screen (`crates/dome-ui/ui/components/select/select.slint`), on its test window `KitSelectHarness`:
//! its heights and widths (the icon and a long placeholder count in `longest`, `fill` takes its row, squeezed it keeps
//! the button's minimum), the placeholder in `ink-muted`, the text in the centre, the leading icon, opening by pointer
//! and keyboard on the chosen item or, with none, on the first or no item; choosing, disabled items, the arrows stopping at the ends or going
//! round, End, Home, PgDn, PgUp, the type-ahead and Space in the list, Esc and Tab closing it, Esc giving the focus
//! back, the type-ahead on the closed select (its reset counted from the last letter, one letter repeated walking its
//! items), Space within a type-ahead as a letter, open or closed, the closed select's arrows, Home and End choosing
//! without opening, Alt+↓, Alt+↑ and F4 opening, the item-aligned list over the select with the chosen row on it (its
//! text in line, kept inside the window at its edges, scrolled to the chosen row when taller; opened under a still
//! pointer it keeps the chosen row highlighted until the pointer moves), a disabled select, the
//! `popper` list never narrower than the select and opening above near the window's bottom, and Tab landing on the
//! select itself; in the open list F4, Alt+↓ and Alt+↑ closing it on the highlighted item; a click on another control
//! over the open list keeping the focus there; what a screen reader hears: the name (the label, else the placeholder),
//! the value (the shown text) and whether the list is expanded.
//!
//! `DISKDOME_KIT_SHOTS=<folder>` also saves the select open, the long list open on its chosen item, and the
//! item-aligned lists, for a look.

use std::ops::Range;

dome_ui_harness::test_window!("kit-select-harness");

use crate::generated::{KitSelectHarness, KitSelectProbe, Theme};
use dome_ui_headless::Headless;
use dome_ui_headless::access::only;
use dome_ui_headless::pixels::{near, rgba};
use dome_ui_headless::waits::{
    PAST_BASE, PAST_FAST, PAST_TYPEAHEAD_RESET, SHORT_OF_TYPEAHEAD_RESET,
};
use i_slint_backend_testing::AccessibleRole;
use slint::ComponentHandle;
use slint::platform::Key;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// `Size.control` at normal density: the select is a normal `secondary` button
/// (`crates/dome-ui/ui/components/button/button.slint`, `docs/slint.md` › Sizes and density).
const CONTROL: f32 = 28.0;
/// `Size.control-sm` and `Size.control-lg` at normal density: the small and large buttons' heights
/// (`crates/dome-ui/ui/components/button/button.slint`, `docs/slint.md` › Sizes and density).
const CONTROL_SM: f32 = 24.0;
const CONTROL_LG: f32 = 32.0;
/// `button-pad-x`, on a side with text only, and `button-pad-x-icon`, on a side with an icon (`docs/slint.md` ›
/// Spacing, `crates/dome-ui/ui/components/button/button.slint`).
const PAD_X: usize = 10;
const PAD_X_ICON: usize = 8;
/// `Size.icon` at normal density, and `label-gap` between an icon and the text
/// (`crates/dome-ui/ui/components/button/button.slint`).
const ICON: usize = 16;
const GAP: usize = 6;
/// Inside the button, in its start padding: its fill, away from any ink.
const GROUND_X: usize = 3;
/// The rows the text and the icons are read in: the button's height less its top and bottom few pixels.
const INK_INSET: f32 = 4.0;
/// How far the centre of the text's ink may sit from the centre of its room: glyphs' side bearings differ by a
/// pixel or so.
const CENTRE_TOLERANCE: f32 = 1.5;
/// `Size.menu-item` at normal density.
const ROW: f32 = 24.0;
/// From the select's bottom edge to the first row's top: `popup-gap` 4, the frame's 1 px edge, `menu-pad` 4.
const FIRST_ROW: f32 = 9.0;
/// A point inside the list's rows, away from the frame's edge.
const ROW_X: f32 = 40.0;
/// `button-min-w`: the narrowest a button with text goes (`crates/dome-ui/ui/components/button/button.slint`).
const BUTTON_MIN: f32 = 64.0;
/// `Size.menu-min`, the floor of a menu's width, which a select's list does not have.
const MENU_MIN: f32 = 200.0;
/// Just inside the list's frame, from an edge of the select.
const EDGE_IN: f32 = 2.0;
/// Above the select, inside the list that opens there: past `popup-gap` (4) and the frame's edge.
const ABOVE: f32 = 8.0;

// The harness's entries: 0 Size, 1 Name, 2 Last modified, 3 —, 4 Allocated (disabled), 5 Type.
const SIZE: i32 = 0;
const NAME: i32 = 1;
const LAST_MODIFIED: i32 = 2;
const TYPE: i32 = 5;

/// The prefix of this test's shots (`Headless::save_shot`).
const SHOTS: &str = "select";

/// The first and last inked column of the select at `top`, `height` tall, within `columns` of it.
fn ink(
    headless: &Headless,
    top: f32,
    height: f32,
    columns: Range<usize>,
) -> Option<(usize, usize)> {
    headless.ink_columns_in_box(
        columns,
        (top + INK_INSET) as usize..(top + height - INK_INSET) as usize,
        GROUND_X,
    )
}

fn selections(harness: &KitSelectHarness) -> i32 {
    harness.global::<KitSelectProbe>().get_selections()
}

/// The item-aligned list's frame: its edge and `menu-pad`, around the rows.
const INSET: f32 = 5.0;
/// A drawn separator: its 1 px line and `space-4` above and below.
const SEPARATOR: f32 = 9.0;
/// `popup-margin`: how far a list stays inside the window.
const MARGIN: f32 = 8.0;
/// The item-aligned list starts this far left of its select, so the texts line up: the rows' text is `INSET` + 30 in
/// from the list's edge (`item-pad-x` 8, the `icon` slot 16, `label-gap` 6), the select's `PAD_X` in from its own.
const SHIFT: f32 = INSET + 30.0 - PAD_X as f32;
/// A column inside the item-aligned rows' left padding (they start `INSET` in from the list, `item-pad-x` 8 wide),
/// left of the select: no text, no check, no scroll bar.
const PAD_COLUMN: f32 = SHIFT - INSET - 4.0;
/// Above Type (5) in the harness's entries: Size, Name, Last modified, the separator, Allocated.
const ABOVE_TYPE: f32 = 4.0 * ROW + SEPARATOR;

/// The rows the highlighted row covers in column `x`, from `y` inside it: the run of its fill around `y`.
fn highlight_band(headless: &Headless, x: f32, y: f32) -> Range<usize> {
    let (x, y) = (x as usize, y as usize);
    let fill = headless.pixel(x, y);
    let top = (0..=y)
        .rev()
        .find(|&row| headless.pixel(x, row) != fill)
        .map_or(0, |row| row + 1);
    let bottom = (y..HEIGHT as usize)
        .find(|&row| headless.pixel(x, row) != fill)
        .unwrap_or(HEIGHT as usize);
    top..bottom
}

/// The item-aligned select at (`x`, `y`) opened by a click, risen into place; the pointer stays where it clicked.
fn open_over(headless: &mut Headless, x: f32, y: f32) {
    headless.click(x + ROW_X, y + CONTROL / 2.0);
    headless.wait(PAST_BASE);
}

/// The middle of row `index` of `sort`'s list, under it, from the window's top.
fn row(index: f32) -> f32 {
    CONTROL + FIRST_ROW + ROW * index + ROW / 2.0
}

/// Where the text of a select that hugs «Size» starts: what the other texts are compared with.
fn plain_text_start(headless: &Headless, harness: &KitSelectHarness) -> usize {
    let plain_top = harness.get_hug_short_y();
    let (plain_start, _) =
        ink(headless, plain_top, CONTROL, 0..WIDTH as usize / 2).expect("the text is drawn");
    plain_start
}

/// «Name» chosen in `sort` by two clicks; the focus is back on it.
fn choose_name(headless: &mut Headless) {
    headless.click(ROW_X, CONTROL / 2.0);
    headless.frame();
    headless.click(ROW_X, row(1.0));
    headless.wait(PAST_FAST);
}

/// «Last modified» chosen after «Name», from the keyboard.
fn choose_last_modified(headless: &mut Headless) {
    choose_name(headless);
    headless.press_key_with(Key::Alt, Key::DownArrow);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Return);
    headless.wait(PAST_FAST);
}

/// «Type» chosen after «Last modified», going past the disabled item.
fn choose_type(headless: &mut Headless) {
    choose_last_modified(headless);
    headless.press_key(Key::Space);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Return);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Return);
    headless.wait(PAST_FAST);
}

/// `sort`'s list opened by a click, then by Enter: the first `choices` of End (Type), Home (Size), PgDn (Type) and PgUp
/// with Space (Size), one after the other. The state the list's key tests after them start from.
fn choose_in_list(headless: &mut Headless, choices: usize) {
    let keys = [
        (Key::End, Key::Return),
        (Key::Home, Key::Return),
        (Key::PageDown, Key::Return),
        (Key::PageUp, Key::Space),
    ];
    headless.click(ROW_X, CONTROL / 2.0);
    headless.frame();
    for (index, (movement, choosing)) in keys.into_iter().take(choices).enumerate() {
        if index > 0 {
            headless.press_key(Key::Return);
        }
        headless.press_key(movement);
        headless.press_key(choosing);
        headless.wait(PAST_FAST);
    }
}

/// `fresh`, nothing chosen, opened by a click and closed with Esc: the focus is on it.
fn focus_fresh(headless: &mut Headless, harness: &KitSelectHarness) {
    headless.click(
        harness.get_fresh_x() + ROW_X,
        harness.get_fresh_y() + CONTROL / 2.0,
    );
    headless.frame();
    headless.press_key(Key::Return);
    headless.press_key(Key::Escape);
}

#[test]
fn a_select_takes_the_buttons_heights() {
    let (_headless, harness) = start();

    // A normal button's height.
    assert_eq!(harness.get_sort_height(), CONTROL);

    // Sizes: the button's heights of the same name.
    assert_eq!(harness.get_small_height(), CONTROL_SM);
    assert_eq!(harness.get_large_height(), CONTROL_LG);
}

#[test]
fn the_longest_width_fits_the_longest_item() {
    let (_headless, harness) = start();

    // Width `longest`: as wide as a select that hugs its longest item, wider than one that hugs a short item.
    let longest = harness.get_sort_width();
    assert_eq!(longest, harness.get_hug_longest_width());
    assert!(harness.get_hug_short_width() < longest);
    assert_eq!(harness.get_current(), -1, "nothing chosen: the placeholder");
}

#[test]
fn the_text_starts_at_the_padding() {
    let (headless, harness) = start();

    // The text at the start: it begins at the padding (plus its first glyph's side bearing).
    let plain_start = plain_text_start(&headless, &harness);
    assert!(
        (PAD_X..PAD_X + 3).contains(&plain_start),
        "the text starts at the padding, not at {plain_start}"
    );
}

/// With nothing chosen the placeholder, the chevron with it, is drawn in `ink-muted`, never in `ink`: it reads as no
/// choice made (Windows' combo box, shadcn). Anti-aliasing only blends the ink toward the fill, so no pixel of a muted
/// text reaches `ink`.
#[test]
fn the_placeholder_is_drawn_in_muted_ink() {
    let (headless, harness) = start();
    let theme = harness.global::<Theme>();
    let (ink, muted) = (rgba(theme.get_ink()), rgba(theme.get_ink_muted()));
    assert_eq!(harness.get_current(), -1, "nothing chosen: the placeholder");

    let columns = PAD_X..harness.get_sort_width() as usize - PAD_X_ICON;
    let rows = INK_INSET as usize..(CONTROL - INK_INSET) as usize;
    let pixels = headless.pixels_in(columns, rows);
    assert!(
        pixels.iter().any(|&pixel| near(pixel, muted)),
        "the placeholder is inked in `ink-muted`"
    );
    assert!(
        !pixels.iter().any(|&pixel| near(pixel, ink)),
        "no pixel of it in `ink`"
    );
}

#[test]
fn the_leading_icon_sits_in_its_slot_and_moves_the_text() {
    let (headless, harness) = start();
    let plain_start = plain_text_start(&headless, &harness);

    // The leading icon: its ink sits in its slot after the tighter padding, and the same text moves by the icon and
    // the gap, less the padding the icon's side loses.
    let icon_top = harness.get_iconic_y();
    let (icon_start, icon_end) =
        ink(&headless, icon_top, CONTROL, 0..PAD_X_ICON + ICON).expect("the icon is drawn");
    assert!(
        icon_start >= PAD_X_ICON && icon_end < PAD_X_ICON + ICON,
        "the icon in its slot"
    );
    let text_after = PAD_X_ICON + ICON;
    let (icon_text_start, _) = ink(&headless, icon_top, CONTROL, text_after..WIDTH as usize / 2)
        .expect("the text is drawn after the icon");
    assert_eq!(
        icon_text_start,
        plain_start + ICON + GAP - (PAD_X - PAD_X_ICON),
        "the text follows the icon"
    );
}

#[test]
fn the_icon_counts_in_the_longest_width() {
    let (_headless, harness) = start();

    // The icon counts in the `longest` width: the same items, without it, are narrower by the icon and its gap, less
    // the padding the icon's side loses.
    assert_eq!(
        harness.get_iconic_width() - harness.get_centred_width(),
        (ICON + GAP - (PAD_X - PAD_X_ICON)) as f32,
        "the icon counts in the `longest` width"
    );
}

#[test]
fn a_placeholder_longer_than_every_item_gives_the_longest_width() {
    let (_headless, harness) = start();
    let longest = harness.get_sort_width();

    // A placeholder longer than every item gives the `longest` width.
    assert_eq!(
        harness.get_wordy_width(),
        harness.get_wordy_hug_width(),
        "the placeholder counts in the `longest` width"
    );
    assert!(harness.get_wordy_width() > longest);
}

#[test]
fn fill_takes_its_layouts_width() {
    let (_headless, harness) = start();

    assert_eq!(
        harness.get_filled_width(),
        harness.get_filled_room(),
        "`fill` takes its layout's width"
    );
}

#[test]
fn squeezed_a_select_gives_way_down_to_the_buttons_minimum() {
    let (_headless, harness) = start();

    assert_eq!(
        harness.get_squeezed_width(),
        BUTTON_MIN,
        "squeezed, it gives way down to the button's minimum"
    );
}

#[test]
fn the_centred_text_sits_in_the_centre_of_its_room() {
    let (headless, harness) = start();
    let plain_start = plain_text_start(&headless, &harness);

    // The text in the centre of its room, between the padding and the chevron with its gap.
    let centred_top = harness.get_centred_y();
    let room_end = harness.get_centred_width() as usize - PAD_X_ICON - ICON - GAP;
    let (first, last) =
        ink(&headless, centred_top, CONTROL, PAD_X..room_end).expect("the centred text is drawn");
    let ink_centre = (first + last) as f32 / 2.0;
    let room_centre = (PAD_X + room_end) as f32 / 2.0;
    assert!(
        (ink_centre - room_centre).abs() <= CENTRE_TOLERANCE,
        "the text's centre {ink_centre} is the room's {room_centre}"
    );
    assert!(first > plain_start, "centred, not at the start");
}

#[test]
fn a_click_opens_the_list_and_a_click_on_an_item_chooses_it() {
    let (mut headless, harness) = start();
    let longest = harness.get_sort_width();

    // Pointer: a click opens the list, a click on an item chooses it and closes the list.
    headless.click(ROW_X, CONTROL / 2.0);
    headless.frame();
    assert!(harness.get_sort_open(), "a click opens the list");
    headless.save_shot(SHOTS, "open");
    headless.click(ROW_X, row(1.0));
    // The choice arrives once the list has faded out.
    headless.wait(PAST_FAST);
    assert_eq!(harness.get_current(), NAME);
    assert_eq!(selections(&harness), 1);
    assert_eq!(harness.global::<KitSelectProbe>().get_last_selected(), NAME);
    assert!(!harness.get_sort_open(), "choosing closes the list");
    headless.frame();
    assert_eq!(harness.get_sort_width(), longest, "the width never jumps");
}

#[test]
fn alt_down_opens_the_list_on_the_chosen_item() {
    let (mut headless, harness) = start();
    // «Name» chosen by pointer, as in the test above.
    choose_name(&mut headless);

    // Keyboard: the focus came back to the select. Alt+↓ opens on the chosen item, Name, so ↓ then Enter is the next
    // one.
    headless.press_key_with(Key::Alt, Key::DownArrow);
    assert!(harness.get_sort_open(), "Alt+↓ opens the list");
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Return);
    headless.wait(PAST_FAST);
    assert_eq!(
        harness.get_current(),
        LAST_MODIFIED,
        "the list opens on the chosen item"
    );
    assert_eq!(selections(&harness), 2);
}

#[test]
fn space_opens_the_list() {
    let (mut headless, harness) = start();
    // «Last modified» chosen, as in the test above.
    choose_last_modified(&mut headless);

    // Space opens too, on Last modified.
    headless.press_key(Key::Space);
    assert!(harness.get_sort_open(), "Space opens the list");
}

#[test]
fn enter_on_a_disabled_item_does_nothing() {
    let (mut headless, harness) = start();
    choose_last_modified(&mut headless);
    // Space opens the list on Last modified, as in the test above.
    headless.press_key(Key::Space);

    // ↓ skips the separator to Allocated, disabled: Enter does nothing.
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Return);
    assert!(
        harness.get_sort_open(),
        "Enter on a disabled item does nothing"
    );
}

#[test]
fn the_arrows_in_the_list_stop_at_its_end() {
    let (mut headless, harness) = start();
    choose_last_modified(&mut headless);
    // On the disabled Allocated, Enter having done nothing, as in the test above.
    headless.press_key(Key::Space);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Return);

    // ↓ reaches Type, the last item, and ↓ again stays there (no wrap, as Radix).
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Return);
    headless.wait(PAST_FAST);
    assert_eq!(harness.get_current(), TYPE, "the arrows stop at the end");
    assert_eq!(selections(&harness), 3);
}

#[test]
fn enter_on_the_chosen_item_closes_the_list_without_selected() {
    let (mut headless, harness) = start();
    // «Type» chosen, as in the test above.
    choose_type(&mut headless);

    // Enter on the chosen item closes the list without a new `selected`.
    headless.press_key(Key::Return);
    assert!(harness.get_sort_open(), "Enter opens the list");
    headless.press_key(Key::Return);
    assert!(!harness.get_sort_open());
    headless.wait(PAST_FAST);
    assert_eq!(selections(&harness), 3, "choosing the same item again");
}

#[test]
fn esc_closes_the_list_without_choosing_and_gives_the_focus_back() {
    let (mut headless, harness) = start();
    // «Type» chosen and chosen again, as in the test above.
    choose_type(&mut headless);
    headless.press_key(Key::Return);
    headless.press_key(Key::Return);
    headless.wait(PAST_FAST);

    // Esc closes the list without choosing and gives the focus back: typing on the closed select chooses.
    headless.press_key_with(Key::Alt, Key::UpArrow);
    assert!(harness.get_sort_open(), "Alt+↑ opens the list");
    headless.press_key(Key::Escape);
    assert!(!harness.get_sort_open(), "Esc closes the list");
    assert_eq!(harness.get_current(), TYPE);
    headless.type_text("n");
    assert_eq!(harness.get_current(), NAME, "typing on the closed select");
    assert!(!harness.get_sort_open(), "typing does not open the list");
    assert_eq!(selections(&harness), 4);
}

#[test]
fn the_closed_typeahead_skips_a_disabled_item() {
    let (mut headless, harness) = start();
    // The focus on the closed select with «Name» chosen.
    choose_name(&mut headless);

    // The closed type-ahead skips a disabled item: «a» finds only Allocated, so nothing changes.
    headless.wait(PAST_TYPEAHEAD_RESET);
    headless.type_text("a");
    assert_eq!(
        harness.get_current(),
        NAME,
        "a disabled item is never chosen"
    );
}

#[test]
fn more_letters_narrow_the_closed_typeahead() {
    let (mut headless, harness) = start();
    // The focus on the closed select with «Name» chosen.
    choose_name(&mut headless);

    headless.wait(PAST_TYPEAHEAD_RESET);
    headless.type_text("la");
    assert_eq!(
        harness.get_current(),
        LAST_MODIFIED,
        "more letters narrow the search"
    );
}

#[test]
fn the_typeahead_reset_counts_from_the_last_letter() {
    let (mut headless, harness) = start();
    // The focus on the closed select with «Name» chosen.
    choose_name(&mut headless);

    // Letters each closer than `typeahead-reset` to the last make one search, however long it lasts: «s» Size, «si»
    // stays, «sin» matches nothing and changes nothing. Were the reset counted from the first letter, «n» alone would
    // choose Name.
    headless.wait(PAST_TYPEAHEAD_RESET);
    headless.type_text("s");
    headless.wait(SHORT_OF_TYPEAHEAD_RESET);
    headless.type_text("i");
    headless.wait(SHORT_OF_TYPEAHEAD_RESET);
    headless.type_text("n");
    assert_eq!(
        harness.get_current(),
        SIZE,
        "the reset counts from the last letter"
    );
}

#[test]
fn a_disabled_select_does_not_open() {
    let (mut headless, harness) = start();

    // A disabled select does not open.
    headless.click(ROW_X, harness.get_disabled_y() + CONTROL / 2.0);
    headless.frame();
    assert!(!harness.get_disabled_open(), "a disabled select stays shut");
}

/// A disabled select ignores a screen reader's press: neither its default action nor expand opens the list.
#[test]
fn a_disabled_selects_actions_leave_the_list_closed() {
    let (mut headless, harness) = start();
    let off = only(&harness, "Disabled", AccessibleRole::Combobox);

    off.invoke_accessible_default_action();
    headless.settle();
    headless.wait(PAST_BASE);
    assert!(
        !harness.get_disabled_open(),
        "the default action opens nothing"
    );

    off.invoke_accessible_expand_action();
    headless.settle();
    headless.wait(PAST_BASE);
    assert!(!harness.get_disabled_open(), "expand opens nothing");
}

#[test]
fn near_the_bottom_a_long_list_opens_above_the_select() {
    let (mut headless, harness) = start();

    // A long list near the bottom opens above, cut to the room, on its chosen item (looked at in the shot).
    let ground = headless.pixel(WIDTH as usize - 2, HEIGHT as usize / 2);
    headless.click(
        WIDTH as f32 / 2.0 + ROW_X,
        harness.get_long_y() + CONTROL / 2.0,
    );
    headless.wait(PAST_BASE);
    assert!(harness.get_long_open());
    assert_ne!(
        headless.pixel(
            (WIDTH as f32 / 2.0 + ROW_X) as usize,
            (harness.get_long_y() - ABOVE) as usize
        ),
        ground,
        "near the window's bottom the list opens above"
    );
    headless.save_shot(SHOTS, "long");
    headless.press_key(Key::Escape);
}

#[test]
fn a_letter_repeated_walks_the_items_starting_with_it() {
    let (mut headless, harness) = start();
    // The long list opened and closed, as in the test above: the focus is on its select.
    headless.click(
        WIDTH as f32 / 2.0 + ROW_X,
        harness.get_long_y() + CONTROL / 2.0,
    );
    headless.wait(PAST_BASE);
    headless.press_key(Key::Escape);

    // One letter repeated goes through the items starting with it: from Item 25, «i» is Item 26, «i» again Item 27.
    headless.type_text("i");
    assert_eq!(harness.get_long_current(), 26);
    headless.type_text("i");
    assert_eq!(
        harness.get_long_current(),
        27,
        "a letter repeated goes to the next item with it"
    );
}

#[test]
fn the_list_is_never_narrower_than_its_select() {
    let (mut headless, harness) = start();
    let ground = headless.pixel(WIDTH as usize - 2, HEIGHT as usize / 2);

    // The list is never narrower than its select.
    headless.click(
        harness.get_filled_x() + ROW_X,
        harness.get_filled_y() + CONTROL / 2.0,
    );
    headless.wait(PAST_BASE);
    assert!(harness.get_filled_open());
    assert_ne!(
        headless.pixel(
            (harness.get_filled_x() + harness.get_filled_width() - EDGE_IN) as usize,
            (harness.get_filled_y() + row(0.0)) as usize
        ),
        ground,
        "the list is as wide as the select"
    );
    headless.press_key(Key::Escape);
    headless.wait(PAST_FAST);
}

#[test]
fn with_nothing_chosen_the_pointer_opens_the_list_on_no_item() {
    let (mut headless, harness) = start();

    // Nothing chosen: the pointer opens the list on no item, so Enter chooses nothing.
    let fresh = (
        harness.get_fresh_x() + ROW_X,
        harness.get_fresh_y() + CONTROL / 2.0,
    );
    headless.click(fresh.0, fresh.1);
    headless.frame();
    assert!(harness.get_fresh_open());
    headless.press_key(Key::Return);
    assert_eq!(
        harness.get_fresh_current(),
        -1,
        "the pointer opens it on no item"
    );
    headless.press_key(Key::Escape);
}

#[test]
fn with_nothing_chosen_enter_space_and_f4_open_on_the_first_item() {
    let (mut headless, harness) = start();
    // The focus on `fresh`, as the test above leaves it.
    focus_fresh(&mut headless, &harness);

    // Enter, Space and F4 open it on the first item.
    for (opening, says) in [
        (Key::Return, "Enter opens it on the first item"),
        (Key::Space, "Space opens it on the first item"),
        (Key::F4, "F4 opens it on the first item"),
    ] {
        harness.set_fresh_current(-1);
        headless.press_key(opening);
        assert!(harness.get_fresh_open());
        headless.press_key(Key::Return);
        headless.wait(PAST_FAST);
        assert_eq!(harness.get_fresh_current(), SIZE, "{says}");
    }
}

#[test]
fn with_wrap_around_up_from_the_first_item_goes_to_the_last() {
    let (mut headless, harness) = start();
    focus_fresh(&mut headless, &harness);

    // With `wrap-around`, ↑ from the first item goes round to the last.
    harness.set_fresh_current(-1);
    headless.press_key(Key::F4);
    headless.press_key(Key::UpArrow);
    headless.press_key(Key::Return);
    headless.wait(PAST_FAST);
    assert_eq!(
        harness.get_fresh_current(),
        TYPE,
        "`wrap-around` goes round"
    );
}

#[test]
fn end_in_the_list_reaches_the_last_item() {
    let (mut headless, harness) = start();

    // The menu's keys in the list; each choice arrives after the fade.
    headless.click(ROW_X, CONTROL / 2.0);
    headless.frame();
    assert!(harness.get_sort_open());
    headless.press_key(Key::End);
    headless.press_key(Key::Return);
    headless.wait(PAST_FAST);
    assert_eq!(harness.get_current(), TYPE, "End reaches the last item");
}

#[test]
fn home_in_the_list_reaches_the_first_item() {
    let (mut headless, harness) = start();
    // «Type» chosen with End, as in the test above.
    choose_in_list(&mut headless, 1);

    headless.press_key(Key::Return);
    headless.press_key(Key::Home);
    headless.press_key(Key::Return);
    headless.wait(PAST_FAST);
    assert_eq!(harness.get_current(), SIZE, "Home reaches the first item");
}

#[test]
fn page_down_in_the_list_goes_a_page_down() {
    let (mut headless, harness) = start();
    // «Size» chosen with Home, as in the test above.
    choose_in_list(&mut headless, 2);

    headless.press_key(Key::Return);
    headless.press_key(Key::PageDown);
    headless.press_key(Key::Return);
    headless.wait(PAST_FAST);
    assert_eq!(harness.get_current(), TYPE, "PgDn goes a page down");
}

#[test]
fn page_up_in_the_list_goes_a_page_up_and_space_chooses() {
    let (mut headless, harness) = start();
    // «Type» chosen with PgDn, as in the test above.
    choose_in_list(&mut headless, 3);

    headless.press_key(Key::Return);
    headless.press_key(Key::PageUp);
    headless.press_key(Key::Space);
    headless.wait(PAST_FAST);
    assert_eq!(
        harness.get_current(),
        SIZE,
        "PgUp goes a page up, Space chooses"
    );
    assert!(!harness.get_sort_open());
}

#[test]
fn typing_in_the_list_jumps_to_the_item() {
    let (mut headless, harness) = start();
    // «Size» chosen with PgUp, as in the test above.
    choose_in_list(&mut headless, 4);

    headless.press_key(Key::Return);
    headless.type_text("n");
    headless.press_key(Key::Return);
    headless.wait(PAST_FAST);
    assert_eq!(
        harness.get_current(),
        NAME,
        "typing in the list jumps to the item"
    );
}

#[test]
fn tab_closes_the_list() {
    let (mut headless, harness) = start();
    // «Name» chosen, the focus on the closed select.
    choose_name(&mut headless);

    headless.press_key(Key::Return);
    assert!(harness.get_sort_open());
    headless.press_key(Key::Tab);
    assert!(!harness.get_sort_open(), "Tab closes the list");
    assert_eq!(harness.get_current(), NAME);
}

/// The harness shown off screen, on this test's thread.
fn start() -> (Headless, KitSelectHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitSelectHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.frame();
    (headless, harness)
}

/// `sort` focused from the keyboard: the first Tab stop of the window, nothing chosen yet.
fn start_on_sort() -> (Headless, KitSelectHarness) {
    let (mut headless, harness) = start();
    headless.press_key(Key::Tab);
    headless.frame();
    assert_eq!(harness.get_current(), -1);
    (headless, harness)
}

/// On the closed select ↓ and ↑ choose the next and the previous enabled item without opening the list, stopping at
/// the ends; with nothing chosen ↑ is the last; Home and End the first and the last (Windows' closed combo box).
#[test]
fn the_closed_arrows_choose_without_opening() {
    let (mut headless, harness) = start_on_sort();
    let mut press = |key: Key| {
        headless.press_key(key);
        headless.frame();
        assert!(!harness.get_sort_open(), "the list stays closed");
        harness.get_current()
    };
    assert_eq!(
        press(Key::UpArrow),
        TYPE,
        "nothing chosen: ↑ is the last item"
    );
    assert_eq!(
        press(Key::UpArrow),
        LAST_MODIFIED,
        "past Allocated (disabled) and the separator"
    );
    assert_eq!(press(Key::Home), SIZE, "Home: the first item");
    assert_eq!(press(Key::UpArrow), SIZE, "no wrap at the start");
    assert_eq!(press(Key::DownArrow), NAME);
    assert_eq!(press(Key::End), TYPE, "End: the last item");
    assert_eq!(press(Key::DownArrow), TYPE, "no wrap at the end");
    // Each change said once, as a pick from the list; the ends change nothing.
    assert_eq!(selections(&harness), 5);
    assert_eq!(harness.global::<KitSelectProbe>().get_last_selected(), TYPE);
}

/// Alt+↓, Alt+↑ and F4 open the closed select's list (Windows).
#[test]
fn alt_arrows_and_f4_open_the_list() {
    let (mut headless, harness) = start_on_sort();
    headless.press_key_with(Key::Alt, Key::DownArrow);
    assert!(harness.get_sort_open(), "Alt+↓ opens the list");
    headless.press_key(Key::Escape);
    headless.wait(PAST_FAST);
    headless.press_key_with(Key::Alt, Key::UpArrow);
    assert!(harness.get_sort_open(), "Alt+↑ opens the list");
    headless.press_key(Key::Escape);
    headless.wait(PAST_FAST);
    headless.press_key(Key::F4);
    assert!(harness.get_sort_open(), "F4 opens the list");
    assert_eq!(harness.get_current(), -1, "opening chooses nothing");
}

/// On the closed select, Space typed within a type-ahead is a letter of the search, as Radix; once the letters have
/// reset it opens the list.
#[test]
fn space_in_a_closed_typeahead_is_a_letter() {
    let (mut headless, harness) = start_on_sort();
    headless.type_text("last");
    headless.press_key(Key::Space);
    headless.type_text("m");
    headless.frame();
    assert!(
        !harness.get_sort_open(),
        "Space within the search does not open"
    );
    assert_eq!(
        harness.get_current(),
        LAST_MODIFIED,
        "«last m» is Last modified"
    );
    headless.wait(PAST_TYPEAHEAD_RESET);
    headless.press_key(Key::Space);
    assert!(harness.get_sort_open(), "after the reset Space opens");
}

/// In the open list, Space typed within a type-ahead is a letter of the search too: it does not choose.
#[test]
fn space_in_an_open_typeahead_is_a_letter() {
    let (mut headless, harness) = start_on_sort();
    headless.press_key(Key::Return);
    assert!(harness.get_sort_open());
    headless.type_text("last");
    headless.press_key(Key::Space);
    headless.type_text("m");
    headless.wait(PAST_FAST);
    assert!(
        harness.get_sort_open(),
        "Space within the search does not choose"
    );
    assert_eq!(harness.get_current(), -1);
    headless.press_key(Key::Return);
    headless.wait(PAST_FAST);
    assert_eq!(
        harness.get_current(),
        LAST_MODIFIED,
        "«last m» highlighted Last modified"
    );
}

/// Item-aligned, the list opens over the select with the chosen row on it, their middles lined up: the row's top
/// `(CONTROL - ROW) / 2` below the select's.
#[test]
fn the_list_opens_with_the_chosen_row_over_the_select() {
    let (mut headless, harness) = start();
    let (x, y) = (harness.get_over_x(), harness.get_over_y());
    open_over(&mut headless, x, y);
    assert!(harness.get_over_open());
    headless.save_shot(SHOTS, "over");
    let top = y + (CONTROL - ROW) / 2.0;
    assert_eq!(
        highlight_band(&headless, x - PAD_COLUMN, y + CONTROL / 2.0),
        top as usize..(top + ROW) as usize,
        "the chosen row, Type, lies over the select"
    );
}

/// Item-aligned, the chosen row's text starts where the select's did.
#[test]
fn the_chosen_rows_text_lines_up_with_the_selects() {
    let (mut headless, harness) = start();
    let (x, y, width) = (
        harness.get_over_x(),
        harness.get_over_y(),
        harness.get_over_width(),
    );
    let ground = headless.pixel((x + 3.0) as usize, (y + CONTROL / 2.0) as usize);
    let rows = (y + INK_INSET) as usize..(y + CONTROL - INK_INSET) as usize;
    let text = x as usize + PAD_X - 1..(x + width) as usize - PAD_X_ICON - ICON - GAP;
    let (closed_start, _) = headless
        .ink_columns(text.clone(), rows.clone(), ground)
        .expect("the select's text is drawn");

    open_over(&mut headless, x, y);
    let fill = headless.pixel((x - PAD_COLUMN) as usize, (y + CONTROL / 2.0) as usize);
    let (open_start, _) = headless
        .ink_columns(text, rows, fill)
        .expect("the row's text is drawn");
    assert_eq!(
        open_start, closed_start,
        "the row's text where the select's was"
    );
}

/// At the window's top edge the list keeps `popup-margin` and the chosen row sits lower than the select.
#[test]
fn near_the_top_edge_the_list_keeps_the_margin() {
    let (mut headless, harness) = start();
    let x = harness.get_over_x();
    open_over(&mut headless, x, 0.0);
    headless.save_shot(SHOTS, "over-top");
    let top = MARGIN + INSET + ABOVE_TYPE;
    assert_eq!(
        highlight_band(&headless, x - PAD_COLUMN, top + ROW / 2.0),
        top as usize..(top + ROW) as usize,
        "the list from the margin down, Type in its place"
    );
}

/// A list opened by a click under a still pointer leaves the highlight on the chosen row, as Windows: at the window's
/// top the list opens with Size, not Type, under the pointer, and Enter keeps Type.
#[test]
fn a_list_opened_under_a_still_pointer_keeps_the_chosen_row() {
    let (mut headless, harness) = start();
    let x = harness.get_over_x();
    open_over(&mut headless, x, 0.0);
    headless.press_key(Key::Return);
    headless.wait(PAST_FAST);
    assert!(!harness.get_over_top_open());
    assert_eq!(
        harness.get_over_top_current(),
        TYPE,
        "Enter chose the chosen row, not the one under the pointer"
    );
}

/// Once the pointer moves over the list opened under it, the row under it takes the highlight.
#[test]
fn a_move_after_opening_highlights_the_row_under_the_pointer() {
    let (mut headless, harness) = start();
    let x = harness.get_over_x();
    open_over(&mut headless, x, 0.0);
    // From Size (under the click) down to Name, the second row of the list at the top margin.
    let name = MARGIN + INSET + ROW + ROW / 2.0;
    headless.sweep((x + ROW_X, CONTROL / 2.0), (x + ROW_X, name), 4);
    headless.press_key(Key::Return);
    headless.wait(PAST_FAST);
    assert_eq!(
        harness.get_over_top_current(),
        NAME,
        "the moved pointer highlighted Name"
    );
}

/// At the window's bottom edge the list keeps `popup-margin` and the chosen row sits higher than the select.
#[test]
fn near_the_bottom_edge_the_list_keeps_the_margin() {
    let (mut headless, harness) = start();
    let x = harness.get_over_x();
    let y = harness.get_over_bottom_y();
    assert_eq!(y, HEIGHT as f32 - CONTROL);
    open_over(&mut headless, x, y);
    // Five rows and the separator, in the frame: it ends `MARGIN` above the window's bottom.
    let list = 5.0 * ROW + SEPARATOR + 2.0 * INSET;
    let top = HEIGHT as f32 - MARGIN - list + INSET;
    assert_eq!(
        highlight_band(&headless, x - PAD_COLUMN, top + ROW / 2.0),
        top as usize..(top + ROW) as usize,
        "the list up from the margin, Size its first row"
    );
}

/// A list taller than the window keeps the top margin and scrolls to the chosen row.
#[test]
fn a_list_taller_than_the_window_scrolls_to_the_chosen_row() {
    let (mut headless, harness) = start();
    let (x, y) = (harness.get_over_long_x(), harness.get_over_long_y());
    open_over(&mut headless, x, y);
    headless.save_shot(SHOTS, "over-long");
    // The rows' room: from the frame at the top margin to the one at the bottom margin.
    let room = (MARGIN + INSET) as usize..(HEIGHT as f32 - MARGIN - INSET) as usize;
    let column = (x - PAD_COLUMN) as usize;
    let ground = headless.pixel(column, room.start);
    let lit: Vec<usize> = room
        .clone()
        .filter(|&row| headless.pixel(column, row) != ground)
        .collect();
    let (Some(&first), Some(&last)) = (lit.first(), lit.last()) else {
        panic!("the chosen row is in view");
    };
    assert_eq!(
        first..last + 1,
        first..first + ROW as usize,
        "one whole row is highlighted"
    );
    assert_eq!(lit.len(), ROW as usize, "in one run");
    assert!(room.start <= first && last < room.end);
}

/// Tab lands on the select the user sees, and Enter opens its list: the key shell around its button is no Tab stop of
/// its own (it was one, invisible before the button, and took Tab and Enter).
#[test]
fn tab_lands_on_the_visible_select() {
    let (mut headless, harness) = start();

    // `sort`, the first select of the window, is its first Tab stop.
    headless.press_key(Key::Tab);
    headless.frame();
    headless.press_key(Key::Return);
    headless.wait(PAST_BASE);
    assert!(
        harness.get_sort_open(),
        "one Tab reaches the select, and Enter opens it"
    );
}

/// In the open list F4, Alt+↓ and Alt+↑ close it choosing the highlighted item, as Windows' combo box; on a disabled
/// item they close it choosing nothing.
#[test]
fn f4_and_alt_arrows_close_the_open_list_on_the_highlighted_item() {
    let (mut headless, harness) = start_on_sort();
    headless.press_key(Key::F4);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::F4);
    assert!(!harness.get_sort_open(), "F4 closes the list");
    headless.wait(PAST_FAST);
    assert_eq!(harness.get_current(), NAME, "F4 chose the highlighted item");

    headless.press_key_with(Key::Alt, Key::DownArrow);
    headless.press_key(Key::DownArrow);
    headless.press_key_with(Key::Alt, Key::UpArrow);
    assert!(!harness.get_sort_open(), "Alt+↑ closes the list");
    headless.wait(PAST_FAST);
    assert_eq!(harness.get_current(), LAST_MODIFIED, "Alt+↑ chose it");

    // Down to Allocated, disabled.
    headless.press_key_with(Key::Alt, Key::UpArrow);
    headless.press_key(Key::DownArrow);
    headless.press_key_with(Key::Alt, Key::DownArrow);
    assert!(!harness.get_sort_open(), "Alt+↓ closes the list");
    headless.wait(PAST_FAST);
    assert_eq!(
        harness.get_current(),
        LAST_MODIFIED,
        "a disabled item is never chosen"
    );
    assert_eq!(selections(&harness), 2);
}

/// A click on another control while the list is open closes the list and leaves the focus there: the select's
/// `closed` gives the focus back to its button only before that click lands.
#[test]
fn a_click_on_another_control_over_an_open_list_keeps_the_focus_there() {
    let (mut headless, harness) = start();
    headless.click(ROW_X, CONTROL / 2.0);
    headless.wait(PAST_BASE);
    assert!(harness.get_sort_open());
    let (x, y) = (
        harness.get_elsewhere_x() + ROW_X,
        harness.get_elsewhere_y() + CONTROL / 2.0,
    );
    headless.press(x, y);
    headless.frame();
    headless.release(x, y);
    headless.wait(PAST_BASE);
    assert!(!harness.get_sort_open(), "the list closed");
    assert!(
        harness.get_elsewhere_focus(),
        "the other control keeps the focus"
    );
}

/// A screen reader hears a combo box named by its label (else its placeholder), its value the shown text, expanded
/// while the list is open.
#[test]
fn a_screen_reader_hears_the_combobox_its_name_value_and_state() {
    let (mut headless, harness) = start();
    let sort = || only(&harness, "Order", AccessibleRole::Combobox);
    only(&harness, "Fresh", AccessibleRole::Combobox);
    assert_eq!(
        sort().accessible_value().as_deref(),
        Some("Sort by"),
        "nothing chosen: the placeholder"
    );
    assert_eq!(sort().accessible_expanded(), Some(false));
    headless.click(ROW_X, CONTROL / 2.0);
    headless.wait(PAST_BASE);
    assert_eq!(sort().accessible_expanded(), Some(true), "the list is open");
    headless.press_key(Key::Escape);
    headless.wait(PAST_FAST);
    assert_eq!(sort().accessible_expanded(), Some(false));
    // The focus is back on the select: ↓ chooses the first item.
    headless.press_key(Key::DownArrow);
    headless.frame();
    assert_eq!(sort().accessible_value().as_deref(), Some("Size"));
}

/// A select's list has no floor of its own (Q20): never narrower than the select, then as wide as its rows, so it ends
/// well before `menu-min`, the menus' floor.
#[test]
fn the_list_is_as_wide_as_its_rows_with_no_floor() {
    let (mut headless, harness) = start();
    let ground = headless.pixel(WIDTH as usize - 2, HEIGHT as usize / 2);
    headless.click(ROW_X, CONTROL / 2.0);
    headless.wait(PAST_BASE);
    assert!(harness.get_sort_open());
    let first_row = row(0.0) as usize;
    assert_ne!(
        headless.pixel((harness.get_sort_width() - EDGE_IN) as usize, first_row),
        ground,
        "at least as wide as the select"
    );
    assert_eq!(
        headless.pixel((MENU_MIN - EDGE_IN) as usize, first_row),
        ground,
        "no `menu-min` floor: the rows are narrower"
    );
}
