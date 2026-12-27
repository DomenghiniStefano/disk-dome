//! Badge, Kbd, Chip and Breadcrumb off screen (`crates/dome-ui/ui/components/badge/badge.slint`,
//! `crates/dome-ui/ui/components/kbd/kbd.slint`, `crates/dome-ui/ui/components/chip/chip.slint`,
//! `crates/dome-ui/ui/components/breadcrumb/breadcrumb.slint`), on their test window `KitTextBitsHarness`: a badge's
//! height and icon, square one-letter key caps and a shortcut's gaps; a filter chip in `control`, `control-hover` under
//! the pointer (over its `x` too), that opens with a click, Enter or Space and goes with its `x` (whose ink changes under the pointer and
//! which says its name in a tooltip), Delete or Backspace; a toggle chip that flips by click, Space and Enter and is
//! `accent-soft` when on; a swatch in its category's or age bucket's data colour; a long chip that gives way down to `chip-min-w` and says its text; a path that asks its whole
//! width and no more, goes to a segment by pointer, Tab, Enter and Space, never to where you are (which Tab goes past),
//! shows a segment's tooltip on keyboard focus and puts it away on Esc, folds in the middle or from the start as it narrows, goes
//! through the «…» menu by keyboard (its chevron on the bar's middle row), gives up its first segment too when tiny,
//! never drawing past its box nor asking less than the «…», a separator and `breadcrumb-min-w`, cuts its last name
//! down to `breadcrumb-min-w` and says it in its tooltip; a disabled path is no Tab stop and ignores a click and a
//! screen reader's press. Then a
//! long badge that gives way and says its text, a key name never cut, and a badge on a button that leaves the click to
//! the button. A toggle chip on and an active saved filter take the veil under the pointer; a saved filter's `pencil`
//! and `x` show only under the pointer, over the end of its name (at rest it hugs it, and nothing around moves), and
//! keep inside its edge when squeezed; the `pencil` silences the chip's tooltip, the `x`'s says Delete; the `pencil`
//! and F2 ask to rename it; an active one is said checked; a disabled toggle chip ignores a screen reader's press;
//! inside a popup a chip's and a badge's tooltips go to its host; a shortcut is said as one text.

use crate::generated::{AgeBucket, Data, DataShade, FileCategory, KitTextBitsHarness, Theme};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{bubble, description, named, only};
use dome_ui_headless::pixels::{near, over, rgba};
use dome_ui_headless::waits::{PAST_BASE, PAST_FAST, PAST_TOOLTIP_DELAY};
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::ComponentHandle;
use slint::platform::Key;
use std::time::Duration;

dome_ui_harness::test_window!("kit-text-bits-harness");

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// `Size.control-sm` at normal density: a chip and a breadcrumb segment.
const CONTROL_SM: f32 = 24.0;
/// `badge-h` (`crates/dome-ui/ui/components/badge/badge.slint`).
const BADGE: f32 = 16.0;
/// A badge's leading icon adds `icon-sm` (12) and `badge-gap` (2).
const BADGE_ICON_LEAD: f32 = 12.0 + 2.0;
/// `kbd-h`: the caption's 16 px line (`Type.line`) and two 1 px edges (`crates/dome-ui/ui/components/kbd/kbd.slint`); a
/// one-letter key is as wide.
const KEY: f32 = 16.0 + 2.0 * 1.0;
/// `kbd-gap` between the caps of a shortcut.
const KEY_GAP: f32 = 4.0;
/// The `x` adds `label-gap` (6), its 16 px hit area and the inset that centres it on the chip's end
/// ((24 − 16) / 2 = 4), in place of the right `chip-pad-x` (8).
const REMOVE_LEAD: f32 = 6.0 + 16.0 + 4.0 - 8.0;
/// The `x`'s centre from the chip's right edge: the inset and half the hit area.
const REMOVE_CENTRE: f32 = 4.0 + 8.0;
/// A swatch adds `chip-swatch` (8) and `label-gap` (6).
const SWATCH_LEAD: f32 = 8.0 + 6.0;
/// Six segments: the whole path at the window's width, folded at a narrower one, and the last name alone and cut.
const SEGMENTS: i32 = 6;
const NARROW: f32 = 220.0;
/// The narrowest a folded path gets: the «…» (`control-sm`, 24), the last segment's 12 px separator and
/// `breadcrumb-min-w` (48).
const TINY: f32 = 24.0 + 12.0 + 48.0;
/// The top rows of a path, above its 12 px icons and chevrons centred on its 24 px height and its text's ink.
const PATH_TOP: usize = 5;
/// `chip-min-w` and `breadcrumb-min-w`: how far a long chip and a path's last segment give way.
const CHIP_MIN_W: f32 = 48.0;
const BREADCRUMB_MIN_W: f32 = 48.0;
/// Inside a chip's `chip-pad-x` (8), left of its text: the fill alone.
const CHIP_FILL_X: f32 = 3.0;
/// Half the `x`'s 12 px icon, and a point of its 16 px hit area off the icon's strokes.
const X_HALF: f32 = 6.0;
const X_CORNER: f32 = 7.0;
/// A path's segment ends `breadcrumb-pad-x` (4) after its text: a point inside the last one's padding.
const LAST_END: f32 = 2.0;
/// With the fold from the start, the «…» (`control-sm`, 24) comes first, then the last segment's 12 px separator and
/// its `breadcrumb-pad-x` (4): a point inside its name.
const START_LAST_X: f32 = 24.0 + 12.0 + 4.0 + 4.0;

/// The strongest ink in a square around `(x, y)`: the largest channel distance from the square's corner, its fill.
fn ink_peak(headless: &Headless, x: f32, y: f32) -> u8 {
    let fill = headless.pixel((x + X_CORNER) as usize, (y - X_CORNER) as usize);
    let half = X_HALF as i32;
    (-half..=half)
        .flat_map(|dy| (-half..=half).map(move |dx| (dx, dy)))
        .map(|(dx, dy)| {
            let pixel = headless.pixel((x as i32 + dx) as usize, (y as i32 + dy) as usize);
            (0..3)
                .map(|c| pixel[c].abs_diff(fill[c]))
                .max()
                .unwrap_or(0)
        })
        .max()
        .unwrap_or(0)
}

/// The middle of a chip's swatch from the chip's start: `chip-pad-x` (8) and half the 8 px `chip-swatch`.
const SWATCH_MIDDLE: f32 = 8.0 + 4.0;
/// The centre of an editable chip's `pencil` from the chip's end: the `x`'s inset (4) and side (`dismiss-sm`, 16),
/// `label-gap` (6), then half the pencil's 16.
const EDIT_CENTRE: f32 = 4.0 + 16.0 + 6.0 + 8.0;
/// The narrowest a saved filter (icon, `pencil`, `x`) gets: `chip-pad-x` (8), the 12 px icon, three `label-gap`s (6)
/// around a text cut to nothing, the `pencil` and the `x` (`dismiss-sm`, 16) and the `x`'s inset ((24 − 16) / 2 = 4).
const SAVED_MIN: f32 = 8.0 + 12.0 + 3.0 * 6.0 + 16.0 + 16.0 + 4.0;

/// The test window shown and settled.
fn open() -> (Headless, KitTextBitsHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitTextBitsHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

/// The theme's `raised`, a tooltip's bubble among others.
fn raised(harness: &KitTextBitsHarness) -> [u8; 4] {
    rgba(harness.global::<Theme>().get_raised())
}

/// The middle height of the chips' row.
fn chip_y(harness: &KitTextBitsHarness) -> f32 {
    harness.get_chips_y() + CONTROL_SM / 2.0
}

/// The centre of the filter chip's `x`.
fn x_centre(harness: &KitTextBitsHarness) -> f32 {
    harness.get_filter_x() + harness.get_filter_width() - REMOVE_CENTRE
}

/// The middle height of the path in the wide row.
fn free_y(harness: &KitTextBitsHarness) -> f32 {
    harness.get_free_y() + CONTROL_SM / 2.0
}

/// The pointer onto the filter chip's fill, left of its text, until the hover colour has arrived.
fn hover_filter_fill(headless: &mut Headless, harness: &KitTextBitsHarness) {
    headless.hover(harness.get_filter_x() + CHIP_FILL_X, chip_y(harness));
    headless.settle();
    headless.wait(PAST_FAST);
}

/// A click on the filter chip's body, which also gives it the focus.
fn click_filter_chip(headless: &mut Headless, harness: &KitTextBitsHarness) {
    headless.click(harness.get_filter_x() + 4.0, chip_y(harness));
    headless.settle();
}

/// A click on the filter chip's `x`.
fn click_filter_x(headless: &mut Headless, harness: &KitTextBitsHarness) {
    headless.click(x_centre(harness), chip_y(harness));
    headless.settle();
}

/// A click on the toggle chip.
fn click_toggle_chip(headless: &mut Headless, harness: &KitTextBitsHarness) {
    headless.click(harness.get_toggle_x() + 4.0, chip_y(harness));
    headless.settle();
}

/// Four activations of the path in the wide row, by pointer and keys: a click on the first segment, Tab and Enter,
/// Space, then Tab on to the second-to-last segment and Enter.
fn walk_to_the_segment_before_last(headless: &mut Headless, harness: &KitTextBitsHarness) {
    headless.click(4.0, free_y(harness));
    headless.settle();
    for key in [Key::Tab, Key::Return, Key::Space] {
        headless.press_key(key);
        headless.settle();
    }
    for _ in 2..SEGMENTS - 1 {
        headless.press_key(Key::Tab);
        headless.settle();
    }
    headless.press_key(Key::Return);
    headless.settle();
}

/// Narrows the two paths until they fold, then until only the last segment stays.
fn narrow_to_tiny(headless: &mut Headless, harness: &KitTextBitsHarness) {
    harness.set_crumb_width(NARROW);
    headless.settle();
    harness.set_crumb_width(TINY);
    headless.settle();
}

/// A chip given a category or an age bucket draws that one's data colour in its swatch.
#[test]
fn a_chips_swatch_is_its_categorys_or_its_ages_colour() {
    let (headless, harness) = open();
    let middle = chip_y(&harness) as usize;
    let data = harness.global::<Data>();
    assert_eq!(
        headless.pixel((harness.get_swatch_x() + SWATCH_MIDDLE) as usize, middle),
        rgba(data.invoke_colour(FileCategory::Video, DataShade::Base)),
        "a `category` swatch: the category's base colour"
    );
    assert_eq!(
        headless.pixel((harness.get_age_x() + SWATCH_MIDDLE) as usize, middle),
        rgba(data.invoke_age(AgeBucket::Y1)),
        "an `age` swatch: the bucket's colour"
    );
}

#[test]
fn a_badge_is_badge_h_tall() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_badge_height(),
        BADGE,
        "a badge is `badge-h` tall"
    );
}

#[test]
fn a_badges_leading_icon_widens_it() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_badge_icon_width() - harness.get_badge_width(),
        BADGE_ICON_LEAD,
        "a badge's icon"
    );
}

#[test]
fn a_one_letter_key_cap_is_square() {
    let (_headless, harness) = open();
    assert_eq!(
        (harness.get_key_width(), harness.get_key_height()),
        (KEY, KEY),
        "a one-letter key cap is square"
    );
}

#[test]
fn a_long_key_name_widens_its_cap() {
    let (_headless, harness) = open();
    assert!(
        harness.get_long_key_width() > KEY,
        "a long key name widens its cap"
    );
}

#[test]
fn a_shortcuts_caps_sit_kbd_gap_apart() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_group_width(),
        harness.get_ctrl_width() + harness.get_shift_width() + KEY + 2.0 * KEY_GAP,
        "a shortcut's caps"
    );
}

#[test]
fn a_chip_is_control_sm_tall() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_filter_height(),
        CONTROL_SM,
        "a chip is `control-sm` tall"
    );
}

#[test]
fn a_filter_chips_x_and_a_swatch_widen_a_chip() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_filter_width() - harness.get_toggle_width(),
        REMOVE_LEAD,
        "a filter chip's `x`; a toggle chip has none"
    );
    assert_eq!(
        harness.get_swatch_width() - harness.get_toggle_width(),
        SWATCH_LEAD,
        "a toggle chip's swatch"
    );
}

#[test]
fn a_chip_is_filled_control_and_control_hover_under_the_pointer() {
    let (mut headless, harness) = open();
    let theme = harness.global::<Theme>();
    let chip_y = chip_y(&harness);
    let fill_x = harness.get_filter_x() + CHIP_FILL_X;
    assert_eq!(
        headless.pixel(fill_x as usize, chip_y as usize),
        rgba(theme.get_control()),
        "a chip is filled with `control`"
    );
    hover_filter_fill(&mut headless, &harness);
    assert_eq!(
        headless.pixel(fill_x as usize, chip_y as usize),
        rgba(theme.get_control_hover()),
        "`control-hover` under the pointer"
    );
}

#[test]
fn the_xs_ink_grows_stronger_under_the_pointer() {
    let (mut headless, harness) = open();
    let (x_centre, chip_y) = (x_centre(&harness), chip_y(&harness));
    let calm_ink = ink_peak(&headless, x_centre, chip_y);
    hover_filter_fill(&mut headless, &harness);
    headless.hover(x_centre, chip_y);
    headless.settle();
    headless.wait(PAST_FAST);
    assert!(
        ink_peak(&headless, x_centre, chip_y) > calm_ink,
        "the `x`'s ink grows stronger under the pointer"
    );
}

/// The chip's one pointer area holds its `x`: over the `x` the chip stays `control-hover`, as a Windows tab under its
/// close button.
#[test]
fn the_chip_stays_hovered_over_its_x() {
    let (mut headless, harness) = open();
    let (fill_x, chip_y) = (harness.get_filter_x() + CHIP_FILL_X, chip_y(&harness));
    hover_filter_fill(&mut headless, &harness);
    headless.hover(x_centre(&harness), chip_y);
    headless.settle();
    headless.wait(PAST_FAST);
    assert_eq!(
        headless.pixel(fill_x as usize, chip_y as usize),
        rgba(harness.global::<Theme>().get_control_hover()),
        "the chip keeps `control-hover` under its `x`"
    );
}

#[test]
fn the_x_says_its_name_in_a_tooltip() {
    let (mut headless, harness) = open();
    let raised = raised(&harness);
    hover_filter_fill(&mut headless, &harness);
    let calm_tooltips = headless.count_pixels(raised);
    headless.hover(x_centre(&harness), chip_y(&harness));
    headless.settle();
    headless.wait(PAST_FAST);
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert!(
        headless.count_pixels(raised) > calm_tooltips,
        "the `x` says its name in a tooltip"
    );
}

#[test]
fn a_click_opens_a_filter_chip() {
    let (mut headless, harness) = open();
    click_filter_chip(&mut headless, &harness);
    assert_eq!(harness.get_clicks(), 1, "a click on a filter chip opens it");
}

#[test]
fn the_x_removes_a_filter_chip_without_opening_it() {
    let (mut headless, harness) = open();
    // Opened once first, so the count shows the `x` adds nothing to it.
    click_filter_chip(&mut headless, &harness);
    click_filter_x(&mut headless, &harness);
    assert_eq!(harness.get_removals(), 1, "the `x` removes the chip");
    assert_eq!(harness.get_clicks(), 1, "the `x` does not open the filter");
}

/// The click gave the chip the focus; the `x` did not take it.
#[test]
fn delete_and_backspace_remove_a_focused_chip() {
    let (mut headless, harness) = open();
    click_filter_chip(&mut headless, &harness);
    click_filter_x(&mut headless, &harness);
    headless.press_key(Key::Delete);
    headless.settle();
    assert_eq!(harness.get_removals(), 2, "Delete removes a focused chip");
    headless.press_key(Key::Backspace);
    headless.settle();
    assert_eq!(
        harness.get_removals(),
        3,
        "Backspace removes a focused chip"
    );
}

#[test]
fn enter_and_space_open_a_focused_filter_chip() {
    let (mut headless, harness) = open();
    click_filter_chip(&mut headless, &harness);
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(harness.get_clicks(), 2, "Enter opens a focused filter chip");
    headless.press_key(Key::Space);
    headless.settle();
    assert_eq!(harness.get_clicks(), 3, "Space opens a focused filter chip");
}

#[test]
fn a_click_turns_a_toggle_chip_on() {
    let (mut headless, harness) = open();
    click_toggle_chip(&mut headless, &harness);
    assert!(
        harness.get_toggle_checked(),
        "a click turns a toggle chip on"
    );
    assert!(
        harness.get_last_toggled(),
        "`toggled` carries the new state"
    );
}

#[test]
fn an_on_toggle_chip_is_filled_accent_soft() {
    let (mut headless, harness) = open();
    let (width, height) = headless.size();
    let ground = headless.pixel(width - 2, height - 2);
    click_toggle_chip(&mut headless, &harness);
    // Under the pointer an on chip takes the `state-hover` veil (§ 6.6, Chip), so its rest fill is read with the pointer
    // away, at the window's far corner.
    headless.hover(width as f32 - 2.0, height as f32 - 2.0);
    headless.settle();
    headless.wait(PAST_FAST);
    let on = headless.pixel(
        (harness.get_toggle_x() + CHIP_FILL_X) as usize,
        chip_y(&harness) as usize,
    );
    let soft = over(rgba(harness.global::<Theme>().get_accent_soft()), ground);
    assert!(
        on.iter()
            .zip(soft.iter())
            .all(|(got, want)| got.abs_diff(*want) <= 2),
        "an on toggle chip is filled with `accent-soft` ({on:?} against {soft:?})"
    );
}

#[test]
fn space_and_enter_flip_a_toggle_chip() {
    let (mut headless, harness) = open();
    click_toggle_chip(&mut headless, &harness);
    headless.press_key(Key::Space);
    headless.settle();
    assert!(!harness.get_toggle_checked(), "Space turns it off");
    headless.press_key(Key::Return);
    headless.settle();
    assert!(harness.get_toggle_checked(), "Enter turns it on");
    // Delete flips nothing.
    headless.press_key(Key::Delete);
    headless.settle();
    assert_eq!(harness.get_flips(), 3, "every flip says `toggled` once");
}

#[test]
fn delete_does_not_remove_a_toggle_chip() {
    let (mut headless, harness) = open();
    // The filter chip removed three times first (`x`, Delete, Backspace), so the count shows the toggle adds nothing.
    click_filter_chip(&mut headless, &harness);
    click_filter_x(&mut headless, &harness);
    for key in [Key::Delete, Key::Backspace] {
        headless.press_key(key);
        headless.settle();
    }
    click_toggle_chip(&mut headless, &harness);
    headless.press_key(Key::Delete);
    headless.settle();
    assert_eq!(harness.get_removals(), 3, "a toggle chip is not removable");
}

#[test]
fn a_long_chip_gives_way_to_its_box_and_cuts_its_text() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_long_width(),
        harness.get_narrow_box(),
        "a long chip gives way to its box"
    );
    assert!(harness.get_long_cut(), "its text is cut");
}

#[test]
fn a_cut_chip_says_its_text_in_the_tooltip() {
    let (mut headless, harness) = open();
    headless.hover(4.0, harness.get_long_y() + CONTROL_SM / 2.0);
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert!(
        harness.get_long_tooltip(),
        "a cut chip says its text in the tooltip"
    );
}

#[test]
fn a_long_chip_gives_way_down_to_chip_min_w() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_tiny_chip_width(),
        CHIP_MIN_W,
        "a long chip gives way down to `chip-min-w`, and no further"
    );
}

#[test]
fn a_breadcrumb_shows_the_whole_path_where_it_fits() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_crumb_height(),
        CONTROL_SM,
        "a breadcrumb is `control-sm` tall"
    );
    assert_eq!(harness.get_middle_first(), 0, "the whole path shows");
    assert!(!harness.get_middle_collapsed(), "nothing is folded");
    assert!(!harness.get_start_collapsed(), "nothing is folded");
}

#[test]
fn a_breadcrumb_in_a_wider_row_asks_for_its_whole_width_and_no_more() {
    let (_headless, harness) = open();
    assert_eq!(harness.get_free_first(), 0, "the whole path shows");
    let free_width = harness.get_free_width();
    assert!(
        free_width < WIDTH as f32,
        "it never asks for more than the whole path ({free_width})"
    );
}

#[test]
fn a_click_goes_to_a_segment() {
    let (mut headless, harness) = open();
    headless.click(4.0, free_y(&harness));
    headless.settle();
    assert_eq!((harness.get_free_index(), harness.get_free_count()), (0, 1));
}

#[test]
fn a_segments_tooltip_shows_on_keyboard_focus_and_esc_puts_it_away() {
    let (mut headless, harness) = open();
    let raised = raised(&harness);
    // A click on the first segment puts the focus in the path.
    headless.click(4.0, free_y(&harness));
    headless.settle();
    // The segment's hover fill settled first: `state-hover` over the dark `bg` blends to `raised`, so a fill mid-fade
    // would change the count.
    headless.wait(PAST_FAST);
    headless.settle();
    let calm = headless.count_pixels(raised);
    headless.press_key(Key::Tab);
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert!(
        headless.count_pixels(raised) > calm,
        "a segment's tooltip shows on keyboard focus"
    );
    headless.press_key(Key::Escape);
    headless.settle();
    headless.wait(PAST_BASE);
    headless.settle();
    assert_eq!(
        headless.count_pixels(raised),
        calm,
        "Esc puts the tooltip away"
    );
}

#[test]
fn enter_and_space_go_to_the_focused_segment() {
    let (mut headless, harness) = open();
    // A click on the first segment, then Tab to the next.
    headless.click(4.0, free_y(&harness));
    headless.settle();
    headless.press_key(Key::Tab);
    headless.settle();
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(
        (harness.get_free_index(), harness.get_free_count()),
        (1, 2),
        "Tab goes through the segments, Enter goes"
    );
    headless.press_key(Key::Space);
    headless.settle();
    assert_eq!(
        (harness.get_free_index(), harness.get_free_count()),
        (1, 3),
        "Space goes"
    );
}

#[test]
fn tab_reaches_the_segment_before_the_last() {
    let (mut headless, harness) = open();
    walk_to_the_segment_before_last(&mut headless, &harness);
    assert_eq!(
        (harness.get_free_index(), harness.get_free_count()),
        (SEGMENTS - 2, 4),
        "Tab reaches the segment before the last"
    );
}

/// The focus goes past the path to the next control (the filter chip), and a click on the last segment does nothing.
#[test]
fn where_you_are_is_neither_a_tab_stop_nor_a_button() {
    let (mut headless, harness) = open();
    walk_to_the_segment_before_last(&mut headless, &harness);
    let chip_clicks = harness.get_clicks();
    headless.press_key(Key::Tab);
    headless.settle();
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(
        harness.get_clicks(),
        chip_clicks + 1,
        "where you are, the last segment, is not a Tab stop"
    );
    headless.click(harness.get_free_width() - LAST_END, free_y(&harness));
    headless.settle();
    assert_eq!(
        harness.get_free_count(),
        4,
        "where you are, the last segment, is not a button"
    );
}

/// A click on a disabled path's first segment goes nowhere.
#[test]
fn a_click_on_a_disabled_path_goes_nowhere() {
    let (mut headless, harness) = open();
    headless.click(4.0, harness.get_off_crumb_y() + CONTROL_SM / 2.0);
    headless.settle();
    assert_eq!(
        harness.get_off_crumb_count(),
        0,
        "a disabled path says nothing"
    );
}

/// Tab goes from the wide path past the disabled one, to the filter chip, and Enter there opens the chip.
#[test]
fn tab_goes_past_a_disabled_path() {
    let (mut headless, harness) = open();
    walk_to_the_segment_before_last(&mut headless, &harness);
    headless.press_key(Key::Tab);
    headless.settle();
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(
        (harness.get_off_crumb_count(), harness.get_clicks()),
        (0, 1),
        "the disabled path is no Tab stop"
    );
}

/// A screen reader's press on a disabled path's segment goes nowhere, as the pointer's.
#[test]
fn a_disabled_path_ignores_a_screen_readers_press() {
    let (mut headless, harness) = open();
    only(&harness, "Volumes", AccessibleRole::Button).invoke_accessible_default_action();
    headless.settle();
    assert_eq!(
        harness.get_off_crumb_count(),
        0,
        "a disabled path says nothing"
    );
}

/// In the middle after the first segment, or from the start; the last one stays.
#[test]
fn a_narrow_path_folds_in_the_middle_or_from_the_start() {
    let (mut headless, harness) = open();
    harness.set_crumb_width(NARROW);
    headless.settle();
    let first = harness.get_middle_first();
    assert!(harness.get_middle_collapsed(), "a narrow path folds");
    assert!(
        (2..SEGMENTS).contains(&first),
        "the middle folds after the first segment, the last stays: {first}"
    );
    assert!(harness.get_start_collapsed(), "a narrow path folds");
    assert!(
        (1..SEGMENTS).contains(&harness.get_start_first()),
        "the start folds, the last stays"
    );
    assert!(
        harness.get_start_first() <= first,
        "without the first segment, as many or more of the last fit"
    );
    assert!(!harness.get_middle_last_cut(), "the last name fits");
}

#[test]
fn a_click_on_a_segment_of_a_folded_path_goes_there() {
    let (mut headless, harness) = open();
    harness.set_crumb_width(NARROW);
    headless.settle();
    headless.click(4.0, CONTROL_SM / 2.0);
    headless.settle();
    assert_eq!(
        (harness.get_crumb_index(), harness.get_crumb_count()),
        (0, 1),
        "a click on a segment goes there"
    );
}

/// The keyboard reaches the «…» after the first segment; ↓ opens its menu on the first folded segment, the second of
/// the path, and Enter goes there.
#[test]
fn the_more_menu_goes_to_a_folded_segment() {
    let (mut headless, harness) = open();
    harness.set_crumb_width(NARROW);
    headless.settle();
    headless.click(4.0, CONTROL_SM / 2.0);
    headless.settle();
    headless.press_key(Key::Tab);
    headless.settle();
    headless.press_key(Key::DownArrow);
    headless.settle();
    headless.wait(PAST_BASE);
    headless.settle();
    headless.press_key(Key::Return);
    headless.wait(PAST_FAST);
    assert_eq!(
        (harness.get_crumb_index(), harness.get_crumb_count()),
        (1, 2),
        "the «…» menu goes to a folded segment"
    );
}

#[test]
fn a_tiny_path_keeps_only_its_last_segment_and_cuts_its_name() {
    let (mut headless, harness) = open();
    narrow_to_tiny(&mut headless, &harness);
    assert_eq!(
        harness.get_middle_first(),
        SEGMENTS - 1,
        "only the last segment stays"
    );
    assert!(harness.get_middle_last_cut(), "the last name is cut");
    assert_eq!(harness.get_start_first(), SEGMENTS - 1);
}

/// With the first segment kept, «C:», «…» and the last segment at its narrowest would be wider than the box.
#[test]
fn a_tiny_path_draws_nothing_past_its_box() {
    let (mut headless, harness) = open();
    narrow_to_tiny(&mut headless, &harness);
    let ground = rgba(harness.global::<Theme>().get_bg());
    let past = TINY as usize..(TINY + 2.0 * BREADCRUMB_MIN_W) as usize;
    assert_eq!(
        headless.ink_columns(past, 0..CONTROL_SM as usize, ground),
        None,
        "the middle fold gives up the first segment too, so the path stays in its box"
    );
}

#[test]
fn a_folded_path_asks_for_the_more_button_a_separator_and_the_last_segments_minimum() {
    let (_headless, harness) = open();
    assert_eq!(harness.get_free_min(), TINY);
}

/// The chevron between «C:» and «…» sits on the path's middle row, as the others: nothing is drawn in its top rows.
#[test]
fn the_chevron_before_the_more_button_sits_on_the_paths_middle_row() {
    let (mut headless, harness) = open();
    harness.set_crumb_width(NARROW);
    headless.settle();
    assert!(harness.get_middle_collapsed());
    let ground = rgba(harness.global::<Theme>().get_bg());
    assert_eq!(
        headless.ink_columns(0..NARROW as usize, 0..PATH_TOP, ground),
        None
    );
}

#[test]
fn a_cut_last_name_is_said_whole_in_its_tooltip() {
    let (mut headless, harness) = open();
    let raised = raised(&harness);
    narrow_to_tiny(&mut headless, &harness);
    let calm = headless.count_pixels(raised);
    headless.hover(START_LAST_X, harness.get_start_y() + CONTROL_SM / 2.0);
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert!(
        headless.count_pixels(raised) > calm,
        "the cut last name is said whole in its tooltip"
    );
}

/// Alone and long in a box too narrow for anything.
#[test]
fn a_lone_segment_gives_way_down_to_breadcrumb_min_w() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_lone_width(),
        BREADCRUMB_MIN_W,
        "the last segment gives way down to `breadcrumb-min-w`"
    );
    assert!(harness.get_lone_cut(), "and its name is cut");
}

#[test]
fn a_long_badge_gives_way_to_its_box() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_badge_long_width(),
        harness.get_narrow_box(),
        "a long badge gives way to its box"
    );
}

#[test]
fn a_cut_badge_says_its_text_in_the_tooltip() {
    let (mut headless, harness) = open();
    headless.hover(4.0, harness.get_badge_long_y() + BADGE / 2.0);
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert!(
        harness.get_badge_long_tooltip(),
        "a cut badge says its text in the tooltip"
    );
}

/// In a box narrower than any cap, the cap keeps its name's width.
#[test]
fn a_key_name_is_never_cut() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_tiny_key_width(),
        harness.get_long_key_width(),
        "a key name is never cut"
    );
}

/// A badge with nothing to say takes no click.
#[test]
fn a_click_on_a_badge_reaches_the_button_under_it() {
    let (mut headless, harness) = open();
    headless.click(
        harness.get_over_x() + harness.get_over_width() / 2.0,
        harness.get_over_y() + harness.get_over_height() / 2.0,
    );
    headless.settle();
    assert_eq!(
        harness.get_button_clicks(),
        1,
        "a click on the badge reaches the button"
    );
}

/// The middle height of the saved filters' row.
fn saved_y(harness: &KitTextBitsHarness) -> f32 {
    harness.get_saved_y() + CONTROL_SM / 2.0
}

/// The pointer onto the active saved filter's fill, left of its icon, until the hover has arrived.
fn hover_active_fill(headless: &mut Headless, harness: &KitTextBitsHarness) {
    headless.hover(harness.get_active_x() + CHIP_FILL_X, saved_y(harness));
    headless.settle();
    headless.wait(PAST_FAST);
}

/// On, a toggle chip still answers the pointer: the veil over its `accent-soft` (a click turns it off).
#[test]
fn a_toggle_chip_on_takes_the_veil_under_the_pointer() {
    let (mut headless, harness) = open();
    let theme = harness.global::<Theme>();
    let (x, y) = (harness.get_toggle_x() + CHIP_FILL_X, chip_y(&harness));
    click_toggle_chip(&mut headless, &harness);
    // Off the chip, to the window's far corner: the fill at rest.
    headless.hover(WIDTH as f32 - 2.0, HEIGHT as f32 - 2.0);
    headless.settle();
    headless.wait(PAST_FAST);
    let on = headless.pixel(x as usize, y as usize);

    headless.hover(x, y);
    headless.settle();
    headless.wait(PAST_FAST);
    assert!(
        near(
            headless.pixel(x as usize, y as usize),
            over(rgba(theme.get_state_hover()), on)
        ),
        "a hovered toggle chip that is on shows the veil"
    );
}

/// An active saved filter is `accent-soft`, as a toggle chip on.
#[test]
fn an_active_saved_filter_is_filled_accent_soft() {
    let (headless, harness) = open();
    let (width, height) = headless.size();
    let ground = headless.pixel(width - 2, height - 2);

    let fill = headless.pixel(
        (harness.get_active_x() + CHIP_FILL_X) as usize,
        saved_y(&harness) as usize,
    );
    let soft = over(rgba(harness.global::<Theme>().get_accent_soft()), ground);
    assert!(near(fill, soft), "{fill:?} is not `accent-soft` {soft:?}");
}

/// A saved filter's `pencil` and `x` show only under the pointer (or the keyboard focus): at rest they are not there
/// at all (only the saved filter that always shows them has a «Rename»), under the pointer the active one's come.
#[test]
fn a_saved_filters_actions_show_only_under_the_pointer() {
    let (mut headless, harness) = open();
    // The `pencil` is found by its English name whatever the PC's language is.
    slint::select_bundled_translation("en").expect("English is the source");
    let renames =
        |harness: &KitTextBitsHarness| named(harness, "Rename", AccessibleRole::Button).len();
    let at_rest = renames(&harness);

    hover_active_fill(&mut headless, &harness);
    assert_eq!(
        renames(&harness),
        at_rest + 1,
        "the `pencil` shows under the pointer"
    );
}

/// At rest a saved filter hugs its name: as wide as the same chip with no actions, no empty band where they go.
#[test]
fn a_saved_filter_at_rest_hugs_its_name() {
    let (_headless, harness) = open();

    assert_eq!(harness.get_big_width(), harness.get_big_bare_width());
}

/// Its actions come over the end of its name: the chip keeps its width and the chip after it does not move.
#[test]
fn a_saved_filters_actions_keep_the_chips_around_in_place() {
    let (mut headless, harness) = open();
    let (width, next) = (harness.get_active_width(), harness.get_big_x());

    hover_active_fill(&mut headless, &harness);
    assert_eq!(
        harness.get_active_width(),
        width,
        "the chip keeps its width"
    );
    assert_eq!(harness.get_big_x(), next, "the next chip stays");
}

/// Over the `pencil` the `pencil`'s own tooltip speaks, not the chip's: never two at once. The chip's tooltip was read
/// first, so the `pencil`'s comes at once (`skip-delay`): a chip that still counted the pointer as its own would ask
/// for its tooltip again in the same moment, and the last to ask would win.
#[test]
fn the_pencil_does_not_show_the_chips_own_tooltip() {
    let (mut headless, harness) = open();
    hover_active_fill(&mut headless, &harness);
    headless.wait(PAST_TOOLTIP_DELAY);
    assert!(
        harness.get_active_tooltip(),
        "the chip's tooltip shows over its fill"
    );

    headless.hover(
        harness.get_active_x() + harness.get_active_width() - EDIT_CENTRE,
        saved_y(&harness),
    );
    headless.settle();
    let mut waited = Duration::ZERO;
    while waited < PAST_TOOLTIP_DELAY {
        assert!(
            !harness.get_active_tooltip(),
            "the chip's tooltip stays quiet over the `pencil` ({waited:?} after reaching it)"
        );
        headless.wait(PAST_FAST);
        waited += PAST_FAST;
    }
    // The chip's is quiet, so the bubble is the `pencil`'s (its text follows the app's language).
    assert!(
        bubble(&harness).is_some(),
        "the `pencil`'s own tooltip speaks"
    );
}

/// Short of room a saved filter keeps its icon and its actions inside its edge: it gives way down to `chip-pad-x`, the
/// icon, three `label-gap`s, the `pencil`, the `x` and the inset that centres it, not to `chip-min-w`.
#[test]
fn a_squeezed_saved_filter_keeps_room_for_its_icon_and_actions() {
    let (_headless, harness) = open();

    assert_eq!(harness.get_tiny_saved_width(), SAVED_MIN);
}

/// A screen reader hears which saved filter is in use: an active one is said checked, not only coloured.
#[test]
fn an_active_saved_filter_is_said_checked() {
    let (_headless, harness) = open();

    let active = only(&harness, "Old videos", AccessibleRole::Button);
    assert_eq!(active.accessible_checkable(), Some(true));
    assert_eq!(active.accessible_checked(), Some(true));
}

/// The `x`'s tooltip says Delete beside its name, as the `pencil`'s says F2: the key on the focused chip that does the
/// same.
#[test]
fn the_xs_tooltip_says_delete() {
    let (mut headless, harness) = open();
    // The key's name is checked in English whatever the PC's language is.
    slint::select_bundled_translation("en").expect("English is the source");
    hover_filter_fill(&mut headless, &harness);

    headless.hover(x_centre(&harness), chip_y(&harness));
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    let shown = ElementHandle::find_by_element_type_name(&harness, "TooltipBubble")
        .next()
        .expect("the `x`'s tooltip shows");
    assert_eq!(shown.accessible_label().as_deref(), Some("Remove"));
    assert_eq!(shown.accessible_description().as_deref(), Some("Del"));
}

/// The `pencil` asks to rename a saved filter, and so does F2 on the focused chip.
#[test]
fn the_pencil_and_f2_ask_to_rename_a_saved_filter() {
    let (mut headless, harness) = open();
    let y = saved_y(&harness);
    hover_active_fill(&mut headless, &harness);

    headless.click(
        harness.get_active_x() + harness.get_active_width() - EDIT_CENTRE,
        y,
    );
    headless.settle();
    assert_eq!(harness.get_edits(), 1, "the pencil asks to rename");
    headless.click(harness.get_active_x() + CHIP_FILL_X, y);
    headless.settle();
    headless.press_key(Key::F2);
    headless.settle();
    assert_eq!(harness.get_edits(), 2, "F2 asks to rename");
}

/// A disabled toggle chip ignores a screen reader's press.
#[test]
fn a_disabled_toggle_chip_ignores_a_screen_readers_press() {
    let (mut headless, harness) = open();

    only(&harness, "Audio", AccessibleRole::Button).invoke_accessible_default_action();
    headless.settle();
    assert!(!harness.get_off_chip_checked(), "a disabled chip stays off");
}

/// A control that takes a tooltip host: its name, where the pointer rests, and whether its bubble is in the host.
type Hosted = (&'static str, f32, fn(&KitTextBitsHarness) -> bool);

/// Inside a popup a chip's and a badge's tooltips go to the popup's host: each shows, and the window draws no bubble
/// under the popup.
#[test]
fn inside_a_popup_the_tooltips_go_to_its_host() {
    let (mut headless, harness) = open();
    let y = harness.get_hosted_y() + BADGE / 2.0;
    let hosted: [Hosted; 2] = [
        (
            "chip",
            CHIP_FILL_X,
            KitTextBitsHarness::get_hosted_chip_tooltip,
        ),
        (
            "badge",
            harness.get_hosted_badge_x() + CHIP_FILL_X,
            KitTextBitsHarness::get_hosted_badge_tooltip,
        ),
    ];
    for (name, x, tooltip_shown) in hosted {
        headless.hover(x, y);
        headless.settle();
        headless.wait(PAST_TOOLTIP_DELAY);
        headless.settle();
        assert!(tooltip_shown(&harness), "the {name}'s tooltip shows");
        assert_eq!(
            bubble(&harness),
            None,
            "the window does not draw the {name}'s"
        );
    }
}

/// A shortcut is said as one text, its `label`, not cap by cap.
#[test]
fn a_shortcut_is_said_as_one_text() {
    let (_headless, harness) = open();

    only(&harness, "Ctrl+Maiusc+F", AccessibleRole::Text);
    assert!(
        named(&harness, "Maiusc", AccessibleRole::Text).len() == 1,
        "only the lone «Maiusc» cap is said; the shortcut's caps are not"
    );
}

/// A screen reader hears the keys of a focused saved filter, as the `pencil`'s and the `x`'s tooltips show them: F2
/// renames it, Delete removes it.
#[test]
fn a_saved_filter_describes_its_keys() {
    let (_headless, harness) = open();
    // The keys' names are checked in English whatever the PC's language is.
    slint::select_bundled_translation("en").expect("English is the source");
    assert_eq!(
        description(&harness, "Old videos", AccessibleRole::Button),
        "Rename, F2, Remove, Del"
    );
}
