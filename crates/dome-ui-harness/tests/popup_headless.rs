//! The Popup off screen (`crates/dome-ui/ui/components/popup/popup.slint`), on its test window `KitPopupHarness`: a
//! click on its element opens it under the element at `popup-width`, the focus goes to the first control inside, Tab and
//! Shift+Tab go round the controls inside, Esc closes it (unless `close-on-escape` is off) and the focus goes back to
//! the element, a click outside closes it without reaching what is behind (or reaching it, with
//! `passes-outside-click`); a panel with no control takes the focus itself, so Esc closes it even after a Tab; a long
//! text wraps at the panel's width; with no room below it opens above; the panel is a group named by its label. A
//! focus moved in `closed` stays where it was moved. With `auto-focus: panel` the panel takes the focus, so Enter
//! presses nothing, and from it Tab reaches the first control, Shift+Tab the last. A content taller than the window
//! scrolls inside the margins; under reduced motion it closes at once; the wheel outside scrolls nothing.

use crate::generated::{KitPopupHarness, Theme};
use dome_ui_headless::Headless;
use dome_ui_headless::access::named;
use dome_ui_headless::pixels::rgba;
use dome_ui_headless::waits::{PAST_BASE, PAST_FAST};
use i_slint_backend_testing::AccessibleRole;
use slint::ComponentHandle;
use slint::platform::Key;

dome_ui_harness::test_window!("kit-popup-harness");

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// `Size.popup-width`: the panel's width, edge and padding included.
const POPUP_WIDTH: f32 = 320.0;
/// `Size.popup-margin`: the panel stays this far inside the window, so one under an element at the left edge starts here.
const POPUP_MARGIN: f32 = 8.0;
/// `Size.popup-gap` under the element, then a few pixels into the panel's padding (`card-pad`, 10, past its 1 px edge).
const INTO_PANEL: f32 = 4.0 + 5.0;
/// A point inside an element, away from its edges.
const INSET: f32 = 6.0;
/// The panel's label (the harness's).
const LABEL: &str = "Map options";

/// The harness shown off screen.
fn shown() -> (Headless, KitPopupHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitPopupHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

/// A click on «Options», and the panel risen into place.
fn open_options(headless: &mut Headless, harness: &KitPopupHarness) {
    headless.click(INSET, harness.get_trigger_height() / 2.0);
    headless.settle();
    headless.wait(PAST_BASE);
    assert!(
        harness.get_options_open(),
        "a click on its element opens it"
    );
}

/// A click on «About», and the panel risen into place.
fn open_about(headless: &mut Headless, harness: &KitPopupHarness) {
    headless.click(
        INSET,
        harness.get_about_y() + harness.get_trigger_height() / 2.0,
    );
    headless.settle();
    headless.wait(PAST_BASE);
    assert!(harness.get_about_open(), "a click on its element opens it");
}

/// Past the closing fade (`Motion.fast`), and the turns of the loop after it.
fn past_the_fade(headless: &mut Headless) {
    headless.wait(PAST_FAST);
    headless.settle();
}

/// Under its element, at the window's margin from the left edge, `popup-width` wide, drawn in `raised`.
#[test]
fn a_click_opens_the_panel_under_its_element_at_its_width() {
    let (mut headless, harness) = shown();
    let raised = rgba(harness.global::<Theme>().get_raised());
    open_options(&mut headless, &harness);

    assert_eq!(
        harness.get_options_frame_x(),
        POPUP_MARGIN,
        "lined up with the element, inside the margin"
    );
    assert_eq!(
        harness.get_options_frame_width(),
        POPUP_WIDTH,
        "`popup-width` wide"
    );
    let under = harness.get_trigger_height() + INTO_PANEL;
    assert_eq!(
        headless.pixel((POPUP_MARGIN + POPUP_WIDTH / 2.0) as usize, under as usize),
        raised,
        "the panel is drawn under its element"
    );
}

/// Radix's auto focus: the focus is on the check box, the first control, so Space ticks it.
#[test]
fn opening_moves_the_focus_to_the_first_control() {
    let (mut headless, harness) = shown();
    open_options(&mut headless, &harness);

    headless.key(Key::Space);
    assert!(
        harness.get_box_checked(),
        "the focus went to the first control"
    );
}

/// Tab from the check box reaches «Apply», and the next one goes round to the check box: the focus stays inside.
#[test]
fn tab_goes_round_the_controls_inside() {
    let (mut headless, harness) = shown();
    open_options(&mut headless, &harness);

    headless.key(Key::Tab);
    headless.key(Key::Space);
    assert_eq!(harness.get_applied(), 1, "Tab reached «Apply»");
    headless.key(Key::Tab);
    headless.key(Key::Space);
    assert!(
        harness.get_box_checked(),
        "the next Tab went round to the check box"
    );
}

/// Shift+Tab from the check box, the first control, goes round to «Apply», the last.
#[test]
fn shift_tab_goes_round_to_the_last_control() {
    let (mut headless, harness) = shown();
    open_options(&mut headless, &harness);

    headless.press_key_with(Key::Shift, Key::Tab);
    headless.settle();
    headless.key(Key::Space);
    assert_eq!(harness.get_applied(), 1, "Shift+Tab went round to «Apply»");
}

/// Esc closes it, `closed` runs once, and the focus is back on «Options»: Space opens it again.
#[test]
fn esc_closes_it_and_the_focus_goes_back_to_its_element() {
    let (mut headless, harness) = shown();
    open_options(&mut headless, &harness);

    headless.key(Key::Escape);
    past_the_fade(&mut headless);
    assert!(!harness.get_options_open(), "Esc closes it");
    assert_eq!(harness.get_closings(), 1, "`closed` runs once");
    headless.key(Key::Space);
    headless.wait(PAST_BASE);
    assert!(
        harness.get_options_open(),
        "the focus came back to «Options»"
    );
}

/// With `close-on-escape` off, Esc leaves it open.
#[test]
fn esc_leaves_it_open_when_close_on_escape_is_off() {
    let (mut headless, harness) = shown();
    harness.set_escape_closes(false);
    open_options(&mut headless, &harness);

    headless.key(Key::Escape);
    past_the_fade(&mut headless);
    assert!(harness.get_options_open(), "Esc leaves it open");
}

/// The middle of «Behind».
fn behind(harness: &KitPopupHarness) -> (f32, f32) {
    (
        harness.get_behind_x() + INSET,
        harness.get_behind_y() + harness.get_trigger_height() / 2.0,
    )
}

/// A click outside closes it, as a Windows flyout, and does not reach what is under the pointer.
#[test]
fn a_click_outside_closes_it_without_reaching_behind() {
    let (mut headless, harness) = shown();
    open_options(&mut headless, &harness);

    let (x, y) = behind(&harness);
    headless.click(x, y);
    past_the_fade(&mut headless);
    assert!(!harness.get_options_open(), "a click outside closes it");
    assert_eq!(
        harness.get_behind_clicks(),
        0,
        "the click does not reach behind"
    );
}

/// With `passes-outside-click`, a click outside closes it and lands where it falls, as Radix's non-modal Popover.
#[test]
fn a_passing_click_outside_closes_it_and_lands_behind() {
    let (mut headless, harness) = shown();
    harness.set_passes(true);
    open_options(&mut headless, &harness);

    let (x, y) = behind(&harness);
    headless.click(x, y);
    past_the_fade(&mut headless);
    assert!(!harness.get_options_open(), "a click outside closes it");
    assert_eq!(harness.get_behind_clicks(), 1, "the click lands behind");
}

/// A panel with no control takes the focus itself, so Esc reaches it.
#[test]
fn esc_closes_a_panel_with_no_control() {
    let (mut headless, harness) = shown();
    open_about(&mut headless, &harness);

    headless.key(Key::Escape);
    past_the_fade(&mut headless);
    assert!(!harness.get_about_open(), "Esc closes it");
}

/// A Tab in a panel with no control leaves the focus on the panel: Esc still closes it.
#[test]
fn a_tab_in_a_panel_with_no_control_keeps_the_focus_on_it() {
    let (mut headless, harness) = shown();
    open_about(&mut headless, &harness);

    headless.key(Key::Tab);
    headless.key(Key::Escape);
    past_the_fade(&mut headless);
    assert!(!harness.get_about_open(), "Esc still closes it after a Tab");
}

/// A text longer than a line wraps at `popup-width`: the panel is no wider.
#[test]
fn a_long_text_wraps_at_the_panels_width() {
    let (mut headless, harness) = shown();
    open_about(&mut headless, &harness);

    assert_eq!(
        harness.get_about_frame_width(),
        POPUP_WIDTH,
        "the text wraps, the panel keeps its width"
    );
}

/// An element at the bottom edge has no room below: the panel opens above it.
#[test]
fn with_no_room_below_it_opens_above() {
    let (mut headless, harness) = shown();
    open_about(&mut headless, &harness);

    assert!(harness.get_about_above(), "it opens above");
}

/// A screen reader finds the panel as a group named by its label.
#[test]
fn the_panel_is_a_group_named_by_its_label() {
    let (mut headless, harness) = shown();
    assert!(
        named(&harness, LABEL, AccessibleRole::Groupbox).is_empty(),
        "nothing while it is closed"
    );
    open_options(&mut headless, &harness);

    assert_eq!(
        named(&harness, LABEL, AccessibleRole::Groupbox).len(),
        1,
        "one group named by its label"
    );
}

/// A screen that moves the focus in `closed` keeps it there: `closed` runs once the popup has really closed and Slint
/// has given the focus back to «Options», not when the fade starts. Space then presses «Behind», not «Options».
#[test]
fn the_focus_moved_in_closed_stays_where_it_was_moved() {
    let (mut headless, harness) = shown();
    harness.set_focus_behind_on_close(true);
    open_options(&mut headless, &harness);

    headless.key(Key::Escape);
    past_the_fade(&mut headless);
    assert_eq!(harness.get_closings(), 1, "`closed` ran");
    headless.key(Key::Space);
    headless.wait(PAST_BASE);
    assert_eq!(harness.get_behind_clicks(), 1, "«Behind» kept the focus");
    assert!(!harness.get_options_open(), "«Options» did not open again");
}

/// A click on «Details», and the panel risen into place.
fn open_details(headless: &mut Headless, harness: &KitPopupHarness) {
    headless.click(
        harness.get_details_x() + INSET,
        harness.get_trigger_height() / 2.0,
    );
    headless.settle();
    headless.wait(PAST_BASE);
    assert!(
        harness.get_details_open(),
        "a click on its element opens it"
    );
}

/// `auto-focus: panel`: the panel takes the focus, so an Enter presses no control inside.
#[test]
fn panel_focus_keeps_enter_off_the_first_control() {
    let (mut headless, harness) = shown();
    open_details(&mut headless, &harness);

    headless.key(Key::Return);
    assert_eq!(harness.get_first_presses(), 0, "Enter pressed nothing");
    assert!(harness.get_details_open(), "and the popup stays open");
}

/// From the panel, Tab goes to the first control inside.
#[test]
fn tab_from_the_panel_reaches_the_first_control() {
    let (mut headless, harness) = shown();
    open_details(&mut headless, &harness);

    headless.key(Key::Tab);
    headless.key(Key::Space);
    assert_eq!(harness.get_first_presses(), 1, "Tab reached «First»");
    assert_eq!(harness.get_last_presses(), 0);
}

/// From the panel, Shift+Tab goes to the last control inside.
#[test]
fn shift_tab_from_the_panel_reaches_the_last_control() {
    let (mut headless, harness) = shown();
    open_details(&mut headless, &harness);

    headless.press_key_with(Key::Shift, Key::Tab);
    headless.settle();
    headless.key(Key::Space);
    assert_eq!(harness.get_last_presses(), 1, "Shift+Tab reached «Last»");
    assert_eq!(harness.get_first_presses(), 0);
}

/// The panel's edge (1 px) and its `card-pad` (10): the content starts this far below the panel's top.
const CONTENT_TOP: f32 = 1.0 + 10.0;
/// A wheel turn down, in notches (`Headless::wheel_burst`): more than the mark at the top of the tall content is high.
const WHEEL_DOWN: f32 = -50.0;
const NOTCHES: u32 = 3;

/// A content taller than the window: the panel stays inside the margins, and the wheel over it scrolls the content
/// (the mark at its top moves away).
#[test]
fn a_tall_content_scrolls_inside_the_margin() {
    let (mut headless, harness) = shown();
    let accent = rgba(harness.global::<Theme>().get_accent());
    headless.click(
        harness.get_tall_x() + INSET,
        harness.get_tall_y() + harness.get_trigger_height() / 2.0,
    );
    headless.settle();
    headless.wait(PAST_BASE);

    let top = harness.get_tall_frame_y();
    let bottom = top + harness.get_tall_frame_height();
    assert!(
        top >= POPUP_MARGIN,
        "the panel starts inside the margin: {top}"
    );
    assert!(
        bottom <= HEIGHT as f32 - POPUP_MARGIN,
        "the panel ends inside the margin: {bottom}"
    );
    let mark = (
        harness.get_tall_frame_x() + POPUP_WIDTH / 2.0,
        top + CONTENT_TOP + INSET,
    );
    assert_eq!(
        headless.pixel(mark.0 as usize, mark.1 as usize),
        accent,
        "the content starts at its top"
    );
    headless.wheel_burst(mark.0, mark.1, WHEEL_DOWN, NOTCHES);
    headless.settle();
    assert_ne!(
        headless.pixel(mark.0 as usize, mark.1 as usize),
        accent,
        "the wheel scrolled the content"
    );
}

/// Windows' «Animation effects» off: Esc closes it at once, `closed` has run before the loop turns again (no fade of
/// 0 ms waits for a timer), and the next frame shows no panel.
#[test]
fn under_reduced_motion_it_closes_at_once_and_says_closed() {
    let (mut headless, harness) = shown();
    harness.set_reduced(true);
    headless.frame();
    let inside = (
        POPUP_MARGIN + POPUP_WIDTH / 2.0,
        harness.get_trigger_height() + INTO_PANEL,
    );
    let ground = headless.pixel(inside.0 as usize, inside.1 as usize);
    open_options(&mut headless, &harness);

    headless.press_key(Key::Escape);
    assert_eq!(harness.get_closings(), 1, "`closed` has run with the key");
    headless.frame();
    assert_eq!(
        headless.pixel(inside.0 as usize, inside.1 as usize),
        ground,
        "the panel is gone at once"
    );
}

/// While it is open the wheel outside reaches nothing: the area behind keeps its place. Closed, the same wheel
/// scrolls it.
#[test]
fn a_wheel_outside_scrolls_nothing() {
    let (mut headless, harness) = shown();
    let over = (
        harness.get_scrolled_x() + INSET,
        harness.get_scrolled_y() + INSET,
    );
    open_options(&mut headless, &harness);

    headless.wheel_burst(over.0, over.1, WHEEL_DOWN, NOTCHES);
    headless.settle();
    assert_eq!(
        harness.get_scrolled_offset(),
        0.0,
        "the wheel outside the popup scrolls nothing"
    );
    headless.key(Key::Escape);
    past_the_fade(&mut headless);
    headless.wheel_burst(over.0, over.1, WHEEL_DOWN, NOTCHES);
    headless.settle();
    assert!(
        harness.get_scrolled_offset() < 0.0,
        "with the popup closed, the same wheel scrolls the area"
    );
}
