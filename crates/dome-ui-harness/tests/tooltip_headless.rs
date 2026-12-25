//! The Tooltip off screen (`crates/dome-ui/ui/components/tooltip/tooltip.slint`), on its test window
//! `KitTooltipHarness`: the rest delay, an icon-only button saying its label, the pointer leaving closing it, the
//! skip delay from one tooltip to the next, keyboard focus showing it at once and the focus leaving closing it, Esc
//! and a press putting it away, a disabled button saying why, a scroll closing the open tooltip, and a long reason
//! wrapping inside the window at its far right.
//!
//! `DISKDOME_KIT_SHOTS=<folder>` also saves the tooltips near both corners, for a look.

use std::time::Duration;

use dome_ui_harness::design_system;
use dome_ui_harness::generated::KitTooltipHarness;
use dome_ui_headless::Headless;
use dome_ui_headless::waits::{PAST_BASE, PAST_TOOLTIP_DELAY};
use i_slint_backend_testing::ElementHandle;
use slint::ComponentHandle;
use slint::platform::Key;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// Well inside the delay: nothing may show yet.
const BEFORE_DELAY: Duration = Duration::from_millis(150);
/// Past `Motion.tooltip-skip` (300 ms): the next tooltip waits again.
const COOLED: Duration = Duration::from_millis(500);
/// Inside a button, away from its edges.
const INSET: f32 = 6.0;
/// A point over the background, where nothing reacts.
const NOWHERE: (f32, f32) = (480.0, 300.0);
/// `Size.tooltip-max` and `Size.popup-margin` (normal density): a bubble's widest, and how far it stays inside the window.
const TOOLTIP_MAX: f32 = 320.0;
const POPUP_MARGIN: f32 = 8.0;

/// The prefix of this test's shots (`Headless::save_shot`).
const SHOTS: &str = "tooltip";

/// Waits, then lets the timers run and draws.
fn after(headless: &mut Headless, wait: Duration) {
    headless.advance(wait);
    headless.settle();
}

/// The test window shown and drawn once.
fn open() -> (Headless, KitTooltipHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitTooltipHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.frame();
    (headless, harness)
}

/// The middle height of the buttons along the top.
fn middle(harness: &KitTooltipHarness) -> f32 {
    harness.get_button_height() / 2.0
}

/// A point inside Export, the second button.
fn second(harness: &KitTooltipHarness) -> f32 {
    harness.get_second_x() + INSET
}

/// The pointer rests on the icon button until its tooltip shows.
fn rest_on_first(headless: &mut Headless, harness: &KitTooltipHarness) {
    headless.hover(INSET, middle(harness));
    after(headless, BEFORE_DELAY);
    after(headless, PAST_TOOLTIP_DELAY);
}

/// From the icon button's tooltip, the pointer leaves and reaches Export within the skip delay.
fn move_on_to_second(headless: &mut Headless, harness: &KitTooltipHarness) {
    rest_on_first(headless, harness);
    headless.hover(NOWHERE.0, NOWHERE.1);
    headless.settle();
    headless.hover(second(harness), middle(harness));
    headless.settle();
}

/// A click gives Export the focus, then the pointer goes away long enough for the delay to apply again.
fn focus_second_by_click(headless: &mut Headless, harness: &KitTooltipHarness) {
    headless.click(second(harness), middle(harness));
    headless.settle();
    headless.hover(NOWHERE.0, NOWHERE.1);
    after(headless, COOLED);
}

/// The icon button has no `tooltip`: nothing at first, its label after the delay.
#[test]
fn an_icon_only_button_says_its_label_after_the_delay() {
    let (mut headless, harness) = open();
    headless.hover(INSET, middle(&harness));
    after(&mut headless, BEFORE_DELAY);
    assert!(!harness.get_first_shown(), "no tooltip before the delay");
    after(&mut headless, PAST_TOOLTIP_DELAY);
    assert!(
        harness.get_first_shown(),
        "an icon-only button says its label after the delay"
    );
    headless.save_shot(SHOTS, "icon-button");
}

#[test]
fn the_pointer_leaving_closes_the_tooltip() {
    let (mut headless, harness) = open();
    rest_on_first(&mut headless, &harness);
    headless.hover(NOWHERE.0, NOWHERE.1);
    headless.settle();
    assert!(!harness.get_first_shown(), "leaving closes the tooltip");
}

#[test]
fn the_next_tooltip_opens_without_the_delay() {
    let (mut headless, harness) = open();
    move_on_to_second(&mut headless, &harness);
    assert!(
        harness.get_second_shown(),
        "the next tooltip skips the delay"
    );
}

#[test]
fn a_press_closes_the_tooltip_while_the_pointer_stays() {
    let (mut headless, harness) = open();
    move_on_to_second(&mut headless, &harness);
    headless.click(second(&harness), middle(&harness));
    headless.settle();
    assert!(!harness.get_second_shown(), "a press closes the tooltip");
}

#[test]
fn after_a_pause_the_delay_applies_again() {
    let (mut headless, harness) = open();
    // A tooltip shown and put away, so there is a skip delay to run out.
    move_on_to_second(&mut headless, &harness);
    headless.click(second(&harness), middle(&harness));
    headless.settle();
    headless.hover(NOWHERE.0, NOWHERE.1);
    after(&mut headless, COOLED);
    headless.hover(second(&harness), middle(&harness));
    after(&mut headless, BEFORE_DELAY);
    assert!(
        !harness.get_second_shown(),
        "after a pause the delay applies again"
    );
}

#[test]
fn keyboard_focus_shows_the_tooltip_at_once() {
    let (mut headless, harness) = open();
    focus_second_by_click(&mut headless, &harness);
    // Shift+Tab to the icon button.
    headless.press_key(Key::Backtab);
    headless.settle();
    assert!(
        harness.get_first_shown(),
        "keyboard focus shows the tooltip at once"
    );
}

/// From the icon button the focus moves on to Export, then to Plain, which has nothing to say.
#[test]
fn the_tooltip_follows_the_keyboard_focus_and_leaves_with_it() {
    let (mut headless, harness) = open();
    focus_second_by_click(&mut headless, &harness);
    headless.key(Key::Backtab);
    headless.press_key(Key::Tab);
    headless.settle();
    assert!(
        !harness.get_first_shown() && harness.get_second_shown(),
        "the tooltip of the button the focus reached replaces the one it left"
    );
    headless.press_key(Key::Tab);
    headless.settle();
    assert!(
        !harness.get_second_shown(),
        "the focus leaving closes the tooltip"
    );
}

#[test]
fn esc_puts_the_tooltip_away() {
    let (mut headless, harness) = open();
    focus_second_by_click(&mut headless, &harness);
    // Back to the icon button, on to Export and Plain, then back on Export, where it shows again.
    for key in [Key::Backtab, Key::Tab, Key::Tab] {
        headless.key(key);
    }
    headless.press_key(Key::Backtab);
    headless.settle();
    assert!(harness.get_second_shown());
    headless.press_key(Key::Escape);
    headless.settle();
    assert!(
        !harness.get_first_shown() && !harness.get_second_shown(),
        "Esc puts the tooltip away"
    );
}

/// The disabled button sits in the far corner: its reason shows above it, inside the window.
#[test]
fn a_disabled_button_says_why_in_the_far_corner() {
    let (mut headless, harness) = open();
    // The bubble is read as what it changes in the rows above the button, which sits on the window's bottom edge.
    let top = harness.get_far_y() as usize;
    let above = headless.pixels_in(0..WIDTH as usize, 0..top);
    headless.hover(
        harness.get_far_x() + INSET,
        harness.get_far_y() + middle(&harness),
    );
    after(&mut headless, PAST_TOOLTIP_DELAY);
    assert!(
        harness.get_far_shown(),
        "a disabled button's tooltip shows its reason"
    );
    // The bubble fades in from nothing over `Motion.base`: it is read once drawn whole.
    after(&mut headless, PAST_BASE);
    assert_ne!(
        headless.pixels_in(0..WIDTH as usize, 0..top),
        above,
        "the bubble is drawn above the button"
    );
    headless.save_shot(SHOTS, "disabled-far-corner");
}

/// A small turn of the wheel: the list moves under the resting pointer, which stays on the button.
const NOTCH: f32 = 3.0;
const BURST: u32 = 3;

/// A scroll that moves the control closes its open tooltip at once (decision for card 123); resting there brings it
/// back only after the pointer leaves and returns, and then after the full delay.
#[test]
fn a_scroll_closes_the_open_tooltip() {
    let (mut headless, harness) = open();
    let point = (
        INSET,
        harness.get_scrolled_y() + harness.get_button_height() / 2.0,
    );

    headless.hover(point.0, point.1);
    after(&mut headless, PAST_TOOLTIP_DELAY);
    assert!(
        harness.get_scrolled_shown(),
        "the tooltip shows after the delay"
    );

    // The first notch of the wheel moves the list, and the tooltip goes with that very notch.
    headless.wheel_burst(point.0, point.1, -NOTCH, 1);
    headless.settle();
    assert!(
        harness.get_scroller_content_y() < 0.0,
        "the wheel scrolls the list"
    );
    assert!(
        !harness.get_scrolled_shown(),
        "a scroll that moves the control closes its tooltip"
    );
    // The rest of the burst, then a rest with the pointer still on the button: it does not come back.
    headless.wheel_burst(point.0, point.1, -NOTCH, BURST - 1);
    after(&mut headless, PAST_TOOLTIP_DELAY);
    assert!(
        !harness.get_scrolled_shown(),
        "resting after a scroll does not bring the tooltip back"
    );

    // The pointer leaves and returns: the full delay again, not the skip delay of a tooltip just closed.
    headless.hover(NOWHERE.0, NOWHERE.1);
    headless.settle();
    headless.hover(point.0, point.1);
    after(&mut headless, BEFORE_DELAY);
    assert!(
        !harness.get_scrolled_shown(),
        "after a scroll the next tooltip waits the full delay"
    );
    after(&mut headless, PAST_TOOLTIP_DELAY);
    assert!(
        harness.get_scrolled_shown(),
        "back on the button, the tooltip shows after the delay"
    );
}

/// The bubble the window draws, as its element: where it is and how big.
fn bubble_box(harness: &KitTooltipHarness) -> (f32, f32, f32) {
    let bubble = ElementHandle::find_by_element_type_name(harness, "TooltipBubble")
        .next()
        .expect("a bubble shows");
    let (at, size) = (bubble.absolute_position(), bubble.size());
    (at.x, size.width, size.height)
}

/// A reason longer than `tooltip-max` (Italian, in the top-right corner) wraps on more lines than a short one, is no
/// wider than `tooltip-max`, and keeps `popup-margin` from the window's right edge.
#[test]
fn a_long_reason_wraps_and_stays_inside_at_the_far_right() {
    let (mut headless, harness) = open();
    headless.hover(second(&harness), middle(&harness));
    after(&mut headless, PAST_TOOLTIP_DELAY);
    let (_, _, one_line) = bubble_box(&harness);
    headless.hover(NOWHERE.0, NOWHERE.1);
    after(&mut headless, COOLED);

    headless.hover(harness.get_wordy_x() + INSET, middle(&harness));
    after(&mut headless, PAST_TOOLTIP_DELAY);
    let (x, width, height) = bubble_box(&harness);
    assert!(height > one_line, "the long reason wraps");
    assert!(width <= TOOLTIP_MAX, "no wider than `tooltip-max`");
    assert!(
        x + width <= WIDTH as f32 - POPUP_MARGIN,
        "`popup-margin` inside the window's right edge"
    );
    headless.save_shot(SHOTS, "long-reason");
}
