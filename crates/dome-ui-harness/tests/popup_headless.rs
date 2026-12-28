//! The Popup off screen (`crates/dome-ui/ui/components/popup/popup.slint`), on its test window `KitPopupHarness`: a
//! click on its element opens it under the element at `popup-width`, the focus goes to the first control inside, Tab and
//! Shift+Tab go round the controls inside, Esc closes it (unless `close-on-escape` is off) and the focus goes back to
//! the element, a click outside closes it without reaching what is behind (or reaching it, with
//! `passes-outside-click`); a panel with no control takes the focus itself, so Esc closes it even after a Tab; a long
//! text wraps at the panel's width; with no room below it opens above; the panel is a group named by its label. A
//! focus moved in `closed` stays where it was moved. With `auto-focus: panel` the panel takes the focus, so Enter
//! presses nothing, and from it Tab reaches the first control, Shift+Tab the last. A content taller than the window
//! scrolls inside the margins; under reduced motion it closes at once; the wheel outside scrolls nothing. A select in
//! the panel opens its list over the panel; a click in the list chooses without closing the panel, one on the panel
//! closes the list and lands there; Esc closes the list first, then the panel; the focus goes back to the select; the
//! panel closed from outside closes its list first, with and without motion.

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

/// `Size.control`: the select's height, and the list's first row under it: `popup-gap` 4, the list's 1 px edge,
/// `menu-pad` 4, then half of a `menu-item` row (24).
const SELECT_HEIGHT: f32 = 28.0;
const FIRST_ROW_MIDDLE: f32 = 4.0 + 1.0 + 4.0 + 12.0;
/// `Size.menu-item`: from a row of the list to the next.
const ROW: f32 = 24.0;
/// The harness's second item, «Video».
const VIDEO: i32 = 1;

/// A click on «Filters», and the panel risen into place.
fn open_nest(headless: &mut Headless, harness: &KitPopupHarness) {
    headless.click(
        INSET,
        harness.get_nest_y() + harness.get_trigger_height() / 2.0,
    );
    headless.settle();
    headless.wait(PAST_BASE);
    assert!(harness.get_nest_open(), "a click on its element opens it");
}

/// The select's top-left corner: the panel's content starts past its edge and padding.
fn select_corner(harness: &KitPopupHarness) -> (f32, f32) {
    (
        harness.get_nest_frame_x() + CONTENT_TOP,
        harness.get_nest_frame_y() + CONTENT_TOP,
    )
}

/// The panel open, then a click on the select inside, and its list risen into place.
fn open_nested_list(headless: &mut Headless, harness: &KitPopupHarness) {
    open_nest(headless, harness);
    let (x, y) = select_corner(harness);
    headless.click(x + INSET, y + SELECT_HEIGHT / 2.0);
    headless.settle();
    headless.wait(PAST_BASE);
    assert!(
        harness.get_list_open(),
        "a click on the select opens its list"
    );
    assert!(harness.get_nest_open(), "and the panel stays open");
}

/// The middle of the list's row `index`, a little in from its left edge.
fn row_point(harness: &KitPopupHarness, index: i32) -> (f32, f32) {
    let (x, y) = select_corner(harness);
    (
        x + INSET * 3.0,
        y + SELECT_HEIGHT + FIRST_ROW_MIDDLE + ROW * index as f32,
    )
}

/// The select's list opens over the panel: its first row lies over «Inside», and a click there chooses the row
/// instead of pressing «Inside».
#[test]
fn a_nested_list_opens_over_the_panel() {
    let (mut headless, harness) = shown();
    open_nested_list(&mut headless, &harness);

    let (x, y) = row_point(&harness, 0);
    headless.click(x, y);
    past_the_fade(&mut headless);
    assert_eq!(
        harness.get_chosen_index(),
        0,
        "the row over «Inside» was chosen"
    );
    assert_eq!(
        harness.get_inside_presses(),
        0,
        "«Inside», under the list, got nothing"
    );
}

/// A click in the nested list chooses its item and closes the list only: the panel stays open.
#[test]
fn a_click_in_the_nested_list_keeps_the_panel_open() {
    let (mut headless, harness) = shown();
    open_nested_list(&mut headless, &harness);

    let (x, y) = row_point(&harness, VIDEO);
    headless.click(x, y);
    past_the_fade(&mut headless);
    assert_eq!(harness.get_chosen_index(), VIDEO, "the item was chosen");
    assert!(!harness.get_list_open(), "the list closed");
    assert!(harness.get_nest_open(), "the panel stays open");
}

/// Esc closes the innermost first: the list, then, at the next press, the panel.
#[test]
fn esc_closes_the_nested_list_before_the_panel() {
    let (mut headless, harness) = shown();
    open_nested_list(&mut headless, &harness);

    headless.key(Key::Escape);
    past_the_fade(&mut headless);
    assert!(!harness.get_list_open(), "the first Esc closes the list");
    assert!(harness.get_nest_open(), "and leaves the panel open");
    headless.key(Key::Escape);
    past_the_fade(&mut headless);
    assert!(!harness.get_nest_open(), "the second Esc closes the panel");
}

/// Closing the list gives the focus back to the select in the panel: Space opens the list again.
#[test]
fn closing_the_nested_list_gives_the_focus_back_to_its_select() {
    let (mut headless, harness) = shown();
    open_nested_list(&mut headless, &harness);

    headless.key(Key::Escape);
    past_the_fade(&mut headless);
    headless.key(Key::Space);
    headless.wait(PAST_BASE);
    assert!(harness.get_list_open(), "the focus came back to the select");
}

/// A click on the panel while the list is open closes the list and lands where it falls (a select's list): on
/// «Beside», right of the select and above the list, and the panel stays open.
#[test]
fn a_click_on_the_panel_closes_the_list_and_lands() {
    let (mut headless, harness) = shown();
    open_nested_list(&mut headless, &harness);

    let (x, y) = select_corner(&harness);
    headless.click(
        x + harness.get_select_width() + INSET,
        y + SELECT_HEIGHT / 2.0,
    );
    past_the_fade(&mut headless);
    assert!(!harness.get_list_open(), "the click closed the list");
    assert!(harness.get_nest_open(), "the panel stays open");
    assert_eq!(
        harness.get_beside_presses(),
        1,
        "the click landed on «Beside»"
    );
}

/// Both closed, and nothing left over the window: a click reaches «Behind». The list is proved gone by that click, not
/// by `list-open`: the select goes with the panel's content in the turn its list closes, and its `changed is-open`,
/// which copies the state out, may not run before it goes (`changed` handlers of one turn run in no set order,
/// `docs/slint.md` › Slint 1.19 traps). A list left open would cover the window and take the click.
fn assert_both_closed(headless: &mut Headless, harness: &KitPopupHarness) {
    assert!(!harness.get_nest_open(), "the panel closed");
    let (x, y) = behind(harness);
    headless.click(x, y);
    headless.settle();
    assert_eq!(
        harness.get_behind_clicks(),
        1,
        "no popup is left over the window"
    );
}

/// Closed from outside with its list open, the panel closes the list first: nothing stays over the window, so a
/// click reaches it again.
#[test]
fn closing_the_panel_closes_its_nested_list_first() {
    let (mut headless, harness) = shown();
    open_nested_list(&mut headless, &harness);

    harness.set_close_nest(true);
    headless.settle();
    // The panel's fade, then the list's close and the panel's own, a turn of the loop each.
    past_the_fade(&mut headless);
    headless.settle();
    assert_both_closed(&mut headless, &harness);
}

/// The same under reduced motion, where the panel would close at once: it still waits for its list.
#[test]
fn under_reduced_motion_closing_the_panel_closes_its_nested_list_first() {
    let (mut headless, harness) = shown();
    harness.set_reduced(true);
    headless.frame();
    open_nested_list(&mut headless, &harness);

    harness.set_close_nest(true);
    headless.settle();
    headless.settle();
    assert_both_closed(&mut headless, &harness);
}
