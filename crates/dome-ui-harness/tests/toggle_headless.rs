//! The ToggleButton off screen (`crates/dome-ui/ui/components/toggle-button/toggle-button.slint`), on its test window
//! `KitToggleHarness`: the three sizes are square with an icon only, a text toggle hugs its label and an icon widens
//! it, the outline variant draws its edge, a long label gives way to its box down to a square and says its full text in
//! the tooltip, a click, Space and Enter flip it and say so through `toggled`, and an icon-only toggle reached by Tab
//! says its label in the tooltip, which Esc puts away; a disabled toggle flips neither by a click nor by a screen
//! reader's press and says why, a screen reader hears `checked`, a checked toggle takes the veil under the pointer,
//! and one that opens a panel is heard expanded or collapsed with its count as its value.

use crate::generated::{KitToggleHarness, Theme};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{bubble, only};
use dome_ui_headless::pixels::{near, over, rgba};
use dome_ui_headless::waits::{PAST_FAST, PAST_TOOLTIP_DELAY};
use i_slint_backend_testing::AccessibleRole;
use slint::ComponentHandle;
use slint::platform::Key;

dome_ui_harness::test_window!("kit-toggle-harness");

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// `Size.control-sm`, `Size.control`, `Size.control-lg` at normal density (`docs/slint.md` › Spacing).
const SMALL: f32 = 24.0;
const NORMAL: f32 = 28.0;
const LARGE: f32 = 32.0;
/// A leading icon adds the icon (16 at normal density) and `label-gap` (6), and takes the 2 px the padding loses on
/// the side with an icon (`button-pad-x` 10 → `button-pad-x-icon` 8).
const ICON_LEAD: f32 = 16.0 + 6.0 - 2.0;
/// How far inside a toggle the pointer goes and its fill is read: past the rounded corner, short of the label.
const INSIDE: f32 = 4.0;
/// A point far from every toggle, where the pointer rests to leave no hover.
const AWAY: (f32, f32) = (900.0, 580.0);

fn open() -> (Headless, KitToggleHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitToggleHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

#[test]
fn an_icon_only_toggle_is_square_in_the_three_sizes() {
    let (_headless, harness) = open();

    for (name, width, height, side) in [
        (
            "small",
            harness.get_small_width(),
            harness.get_small_height(),
            SMALL,
        ),
        (
            "normal",
            harness.get_normal_width(),
            harness.get_normal_height(),
            NORMAL,
        ),
        (
            "large",
            harness.get_large_width(),
            harness.get_large_height(),
            LARGE,
        ),
    ] {
        assert_eq!(
            (width, height),
            (side, side),
            "{name}: an icon-only toggle is square"
        );
    }
}

#[test]
fn a_text_toggle_hugs_its_label_and_an_icon_widens_it() {
    let (_headless, harness) = open();

    // Wider than square; an icon widens it by the icon and its gap.
    assert!(
        harness.get_text_width() > NORMAL,
        "a text toggle hugs its label"
    );
    assert_eq!(
        harness.get_icon_text_width() - harness.get_text_width(),
        ICON_LEAD,
        "a leading icon"
    );
}

#[test]
fn the_outline_variant_draws_its_edge_and_a_ghost_toggle_has_none() {
    let (headless, harness) = open();

    // The outline's edge differs from the ground inside it, which has no fill at rest.
    let y = (harness.get_outline_y() + NORMAL / 2.0) as usize;
    let edge = harness.get_outline_x() as usize;
    assert_ne!(
        headless.pixel(edge, y),
        headless.pixel(edge + 4, y),
        "the outline toggle draws its edge"
    );
    let ghost = harness.get_text_x() as usize;
    let ghost_y = (harness.get_text_y() + NORMAL / 2.0) as usize;
    assert_eq!(
        headless.pixel(ghost, ghost_y),
        headless.pixel(ghost + 4, ghost_y),
        "a ghost toggle has no edge"
    );
}

#[test]
fn a_long_label_gives_way_to_its_box_and_says_its_text_in_the_tooltip() {
    let (mut headless, harness) = open();

    assert_eq!(
        harness.get_long_width(),
        harness.get_narrow_box(),
        "a long label gives way to its box"
    );
    headless.hover(10.0, harness.get_long_y() + NORMAL / 2.0);
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert!(
        harness.get_long_tooltip(),
        "a cut label says its full text in the tooltip"
    );
}

#[test]
fn short_of_room_a_toggle_gives_way_down_to_a_square() {
    let (_headless, harness) = open();

    assert_eq!(
        harness.get_tiny_width(),
        NORMAL,
        "short of room it gives way down to a square, not below"
    );
}

#[test]
fn a_click_space_and_enter_flip_it_and_say_toggled() {
    let (mut headless, harness) = open();

    // A click turns it on, Space off, Enter on again; `toggled` says each new state.
    let flip_y = harness.get_flip_y() + NORMAL / 2.0;
    headless.click(10.0, flip_y);
    headless.settle();
    assert!(harness.get_flip_checked(), "a click turns it on");
    assert_eq!(harness.get_flips(), 1, "a click says `toggled`");
    assert!(
        harness.get_last_toggled(),
        "`toggled` carries the new state"
    );

    headless.press_key(Key::Space);
    headless.settle();
    assert!(!harness.get_flip_checked(), "Space turns it off");
    assert!(
        !harness.get_last_toggled(),
        "`toggled` carries the new state"
    );

    headless.press_key(Key::Return);
    headless.settle();
    assert!(harness.get_flip_checked(), "Enter turns it on");
    assert_eq!(harness.get_flips(), 3, "every flip says `toggled` once");
}

#[test]
fn an_icon_only_toggle_reached_by_tab_says_its_label_until_esc() {
    let (mut headless, harness) = open();

    // A click puts the focus on the last toggle, so Tab goes round to the first, icon only.
    headless.click(10.0, harness.get_flip_y() + NORMAL / 2.0);
    headless.settle();

    headless.press_key(Key::Tab);
    headless.settle();
    assert!(
        harness.get_small_tooltip(),
        "an icon-only toggle says its label in the tooltip"
    );
    headless.press_key(Key::Escape);
    headless.settle();
    assert!(!harness.get_small_tooltip(), "Esc puts the tooltip away");
}

/// The point `INSIDE` a toggle of the states row starting at `x`, at its middle.
fn in_states_row(harness: &KitToggleHarness, x: f32) -> (f32, f32) {
    (x + INSIDE, harness.get_states_y() + NORMAL / 2.0)
}

/// Disabled, neither a click nor a screen reader's press flips it.
#[test]
fn a_disabled_toggle_does_not_flip() {
    let (mut headless, harness) = open();

    let (x, y) = in_states_row(&harness, harness.get_off_x());
    headless.click(x, y);
    headless.settle();
    only(&harness, "Hidden files", AccessibleRole::Button).invoke_accessible_default_action();
    headless.settle();
    assert!(
        !harness.get_off_checked(),
        "a disabled toggle does not flip"
    );
    assert_eq!(harness.get_off_flips(), 0, "nor says `toggled`");
}

/// Disabled, it says why on hover.
#[test]
fn a_disabled_toggle_says_its_reason_on_hover() {
    let (mut headless, harness) = open();

    let (x, y) = in_states_row(&harness, harness.get_off_x());
    headless.hover(x, y);
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert_eq!(bubble(&harness).as_deref(), Some("Not in this mode"));
}

/// A screen reader hears a checkable button, checked as the toggle is: a click turns both off.
#[test]
fn a_screen_reader_hears_whether_the_toggle_is_checked() {
    let (mut headless, harness) = open();
    let live = || only(&harness, "Live", AccessibleRole::Button);
    assert_eq!(live().accessible_checkable(), Some(true));
    assert_eq!(live().accessible_checked(), Some(true));

    let (x, y) = in_states_row(&harness, harness.get_on_x());
    headless.click(x, y);
    headless.settle();
    assert_eq!(
        live().accessible_checked(),
        Some(false),
        "`accessible-checked` follows `checked`"
    );
}

/// Checked, it still answers the pointer: the veil over its `accent-soft`, stronger pressed.
#[test]
fn a_checked_toggle_takes_the_veil_under_the_pointer() {
    let (mut headless, harness) = open();
    let theme = harness.global::<Theme>();
    let (x, y) = in_states_row(&harness, harness.get_on_x());
    let (column, row) = (x as usize, y as usize);
    headless.hover(AWAY.0, AWAY.1);
    headless.settle();
    headless.wait(PAST_FAST);
    let chosen = headless.pixel(column, row);

    headless.hover(x, y);
    headless.settle();
    headless.wait(PAST_FAST);
    let hovered = over(rgba(theme.get_state_hover()), chosen);
    assert!(
        near(headless.pixel(column, row), hovered),
        "a hovered checked toggle shows the veil"
    );
    headless.press(x, y);
    headless.settle();
    headless.wait(PAST_FAST);
    let pressed = over(rgba(theme.get_state_press()), chosen);
    assert!(
        near(headless.pixel(column, row), pressed),
        "a pressed checked toggle shows the stronger veil"
    );
    headless.release(AWAY.0, AWAY.1);
}

/// A toggle that opens a panel is heard expanded or collapsed, not checked.
#[test]
fn a_toggle_that_opens_a_panel_is_heard_expanded_or_collapsed() {
    let (_headless, harness) = open();

    let panel = only(&harness, "Columns", AccessibleRole::Button);
    assert_eq!(panel.accessible_checkable(), Some(false));
    assert_eq!(panel.accessible_expandable(), Some(true));
    assert_eq!(panel.accessible_expanded(), Some(false));
    assert_eq!(
        panel.accessible_value().as_deref(),
        Some("2"),
        "its count is its value"
    );
}

/// A flexbox measures a control by its content and leaves the root's `height` out (`docs/slint.md` › Slint 1.19
/// traps): its line still holds the toggle whole, `control` tall.
#[test]
fn a_flexbox_gives_a_toggle_its_whole_height() {
    let (_headless, harness) = open();

    assert_eq!(harness.get_flexed_height(), NORMAL);
}
