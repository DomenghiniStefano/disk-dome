//! The Dialog off screen (`crates/dome-ui/ui/components/dialog/dialog.slint`, `docs/screens.md` § 6.4), on its test
//! window `KitDialogHarness`: it opens centred at its size over a scrim that stops the pointer, the wheel and the
//! screen's keys, fading in while its surface grows and fading out (at once under reduced motion); the focus goes to
//! the default action, or to the first control, Tab and Shift+Tab go round inside it, Enter from the check box chooses
//! the default action and a focused button takes it itself, Esc the cancel one (or closes with -1), a disabled default
//! leaves Enter without effect and the focus on the first control and says its reason in its tooltip, `cancel()`,
//! `activate-default()`, `close-on-escape`, `close-on-scrim` and `keep-open` do what they say, the buttons sit at the
//! bottom right in the order given, the focus goes back to the opening button when it closes; its parts are
//! `dialog-pad` apart only when there, its blocks `dialog-gap`, its description wraps, and a body taller than the
//! window scrolls inside a dialog kept `dialog-margin` from the edges, a scroll bar over its right padding, and is a Tab
//! stop named by the title that the arrows scroll; three long actions in a small dialog stack full width, in the order
//! given; opening says the title and the description, a full stop between them when the title has no end mark; Esc in
//! the title row's search clears it before the dialog closes. A disabled cancel action leaves Esc without effect; with
//! three dialogs open and the middle one closed first, the window's Close reaches the newest, then the oldest.

use std::time::Duration;

dome_ui_harness::test_window!("kit-dialog-harness");

use crate::generated::{DialogFocus, DialogSize, KitDialogHarness, Size, Theme};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{named, only, press_button};
use dome_ui_headless::pixels::rgba;
use dome_ui_headless::waits::{PAST_FAST, PAST_TOOLTIP_DELAY};
use i_slint_backend_testing::{AccessibleLiveness, AccessibleRole};
use slint::ComponentHandle;
use slint::platform::Key;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// `Size.dialog-md`, `Size.dialog-sm` and `Size.dialog-lg`.
const NORMAL: f32 = 520.0;
const SMALL: f32 = 400.0;
const LARGE: f32 = 680.0;
/// `Size.dialog-margin` (`space-16`).
const MARGIN: f32 = 16.0;
/// Centred: (960 − 520) / 2.
const NORMAL_X: f32 = 220.0;
/// A body taller than the window: 600 − 2 × 16.
const TALL_HEIGHT: f32 = 568.0;
/// A window narrower than a normal dialog and its margins: the dialog takes 500 − 2 × 16.
const NARROW: u32 = 500;
/// `dialog-pad` (16) and the hairline edge (1): the content's inset from the panel's edge.
const DIALOG_PAD: f32 = 16.0;
const INSET: f32 = DIALOG_PAD + 1.0;
/// `dialog-gap` between the body's blocks, and a large button / block (`control-lg`, 32 at normal density).
const DIALOG_GAP: f32 = 12.0;
const CONTROL_LG: f32 = 32.0;
/// `dialog-button-gap` (`group-gap`, 8): between the footer's buttons, in a row or stacked.
const BUTTON_GAP: f32 = 8.0;
/// Past the opening (`Motion.slow`, 200 ms) and the closing (`Motion.fast`, 90 ms) fades, with room for the
/// frame that shows the end.
const PAST_OPEN_AND_CLOSE: Duration = Duration::from_millis(500);
/// A quarter of the opening (`slow`, 200 ms): the surface has grown from 98 % to 98.5 % of 520, so it starts 3.9 px
/// inside the panel's place; and under half of the closing (`fast`, 90 ms).
const MID_OPENING: Duration = Duration::from_millis(50);
const MID_CLOSING: Duration = Duration::from_millis(40);
/// Past the closing (`fast`, 90 ms) and short of the opening (`slow`, 200 ms): the surface is at 99.2 % of 520, so it
/// starts 2.1 px inside the panel's place.
const BETWEEN_FADES: Duration = Duration::from_millis(120);
/// Inside the panel's top padding, from the panel's left edge: 1 px in is outside the surface while it grows (also
/// `BETWEEN_FADES` in), 6 px in is inside it from 98 % on (and outside one that grows from 97 % or less), 30 px in is
/// well inside it.
const GROWING_EDGE: f32 = 1.0;
const NEAR_EDGE: f32 = 6.0;
const PAST_NEAR_EDGE: f32 = NEAR_EDGE + 2.0;
const INSIDE: f32 = 30.0;
const TOP_PAD: f32 = 8.0;
/// Wide enough to hold «Line 39» at the body's start.
const TEXT_SPAN: f32 = 60.0;
/// A quick turn of the wheel, as the Kit's tests send it.
const NOTCH: f32 = 60.0;
const BURST: u32 = 5;
/// From the footer's inner right edge, past «Cancel» and the gap into the default action, whatever the font.
const BEFORE_CANCEL: f32 = 130.0;
/// A point of the window's ground away from every control: the top edge, mid-width.
const GROUND: (usize, usize) = (480, 4);
/// The default action and the cancel one (the harness's `actions`); -1 is a close without an action.
const DEFAULT: i32 = 0;
const CANCEL: i32 = 1;
const NONE: i32 = -1;
/// A description longer than a normal dialog's line.
const LONG: &str = "You can restore them from the Recycle Bin, where they stay until you empty it or Windows needs \
                    the room: until then nothing is lost, and every folder keeps its place.";

fn back_tab(headless: &mut Headless) {
    headless.press_key_with(Key::Shift, Key::Tab);
    headless.settle();
}

/// Every pixel of the window.
fn frame(headless: &Headless) -> Vec<[u8; 4]> {
    headless.pixels_in(0..WIDTH as usize, 0..HEIGHT as usize)
}

/// The harness shown off screen.
fn shown() -> (Headless, KitDialogHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitDialogHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

/// Past an opening or a closing fade, and the turns of the loop after it.
fn past_the_fade(headless: &mut Headless) {
    headless.wait(PAST_OPEN_AND_CLOSE);
    headless.settle();
}

/// Opens the dialog by a click on its button, and lets it fade in.
fn open_by_click(headless: &mut Headless, harness: &KitDialogHarness) {
    headless.click(10.0, harness.get_trigger_height() / 2.0);
    headless.settle();
    past_the_fade(headless);
}

/// Opens the tall dialog, as a screen would, and lets it fade in.
fn open_tall(headless: &mut Headless, harness: &KitDialogHarness) {
    harness.set_tall_open(true);
    headless.settle();
    past_the_fade(headless);
}

/// The button under the scrim.
fn behind(harness: &KitDialogHarness) -> (f32, f32) {
    (
        10.0,
        harness.get_behind_y() + harness.get_trigger_height() / 2.0,
    )
}

/// The middle of the footer's buttons.
fn footer_y(harness: &KitDialogHarness) -> f32 {
    harness.get_panel_y() + harness.get_panel_height() - INSET - CONTROL_LG / 2.0
}

/// Two actions chosen and two closings: the check box ticked from the default action and Enter, then «Cancel» by
/// Shift+Tab. The box stays ticked, and the focus is back on the opening button.
fn replay_two_actions(headless: &mut Headless, harness: &KitDialogHarness) {
    open_by_click(headless, harness);
    headless.key(Key::Tab);
    headless.key(Key::Tab);
    headless.key(Key::Space);
    headless.key(Key::Return);
    past_the_fade(headless);
    reopen_by_keyboard(headless, harness);
    back_tab(headless);
    back_tab(headless);
    headless.key(Key::Space);
    past_the_fade(headless);
}

/// Opens the dialog with Space on the focused opening button, and lets it fade in.
fn reopen_by_keyboard(headless: &mut Headless, harness: &KitDialogHarness) {
    headless.key(Key::Space);
    headless.wait(PAST_OPEN_AND_CLOSE);
    headless.settle();
    assert!(
        harness.get_open(),
        "the focus came back to the opening button, and Space on it opens the dialog again"
    );
}

/// Closes the dialog from the test, as a screen would, and lets it fade out.
fn close(headless: &mut Headless, harness: &KitDialogHarness) {
    harness.set_open(false);
    headless.settle();
    headless.wait(PAST_OPEN_AND_CLOSE);
    headless.settle();
}

/// Opens: a click on the button. A quarter into the fade the scrim is on its way and the surface has not reached its
/// full size: its first pixels are still scrim.
#[test]
fn a_click_opens_the_dialog_fading_in_while_its_surface_grows() {
    let (mut headless, harness) = shown();
    let ground = headless.pixel(GROUND.0, GROUND.1);
    let raised = rgba(harness.global::<Theme>().get_raised());

    headless.click(10.0, harness.get_trigger_height() / 2.0);
    headless.settle();
    headless.wait(MID_OPENING);
    let top = (harness.get_panel_y() + TOP_PAD) as usize;
    let mid_scrim = headless.pixel(GROUND.0, GROUND.1);
    let mid_edge = headless.pixel((NORMAL_X + GROWING_EDGE) as usize, top);
    let mid_near = headless.pixel((NORMAL_X + NEAR_EDGE) as usize, top);
    let mid_inside = headless.pixel((NORMAL_X + INSIDE) as usize, top);
    let mid_past_near = headless.pixel((NORMAL_X + PAST_NEAR_EDGE) as usize, top);
    assert_ne!(mid_scrim, ground, "the scrim fades in");
    assert_ne!(
        mid_edge, mid_inside,
        "the surface grows: its edge is not there yet"
    );
    // Surface, not scrim nor border. Its twin is two pixels on: under the fade the surface is not one colour all across
    // (this row is a step lighter in its first pixels than at `INSIDE`).
    assert_ne!(mid_near, mid_edge, "it grows from 98 %, not from less");
    assert_eq!(mid_near, mid_past_near, "it grows from 98 %, not from less");
    headless.wait(BETWEEN_FADES - MID_OPENING);
    assert_ne!(
        headless.pixel((NORMAL_X + GROWING_EDGE) as usize, top),
        headless.pixel((NORMAL_X + INSIDE) as usize, top),
        "it opens over `slow`: still growing after `fast`"
    );
    past_the_fade(&mut headless);
    assert!(harness.get_open(), "a click on the button opens it");
    let scrim = headless.pixel(GROUND.0, GROUND.1);
    assert_ne!(mid_scrim, scrim, "the scrim was still fading in");
    assert_eq!(
        headless.pixel((NORMAL_X + GROWING_EDGE) as usize, top),
        raised,
        "grown, the surface reaches its place's edge"
    );
}

/// Medium, centred on a whole pixel; the scrim darkens the window around it, the surface is `raised` to its edge.
#[test]
fn an_open_dialog_is_centred_at_its_size_over_a_scrim() {
    let (mut headless, harness) = shown();
    let ground = headless.pixel(GROUND.0, GROUND.1);
    let raised = rgba(harness.global::<Theme>().get_raised());
    open_by_click(&mut headless, &harness);

    assert_eq!(harness.get_panel_width(), NORMAL, "normal is 520 wide");
    assert_eq!(harness.get_panel_x(), NORMAL_X, "centred across");
    let (panel_y, panel_height) = (harness.get_panel_y(), harness.get_panel_height());
    // Centred down, on a whole pixel: the body's text may make the height fractional.
    assert!(
        (panel_y - (HEIGHT as f32 - panel_height) / 2.0).abs() <= 0.5,
        "centred down"
    );
    assert_eq!(panel_y, panel_y.round(), "on a whole pixel");

    let scrim = headless.pixel(GROUND.0, GROUND.1);
    assert_ne!(scrim, ground, "the scrim covers the window");
    let surface = headless.pixel(
        (harness.get_panel_x() + 8.0) as usize,
        (panel_y + panel_height / 2.0) as usize,
    );
    assert_eq!(surface, raised, "the surface is drawn in `raised`");
}

/// The pointer never reaches what is behind: it does not light the button under the scrim, a click does not reach it,
/// and a click on the scrim does not close the dialog (modal).
#[test]
fn the_scrim_takes_the_pointer_and_a_click_on_it_leaves_the_dialog_open() {
    let (mut headless, harness) = shown();
    open_by_click(&mut headless, &harness);

    let behind = behind(&harness);
    let behind_before = headless.pixel(behind.0 as usize, behind.1 as usize);
    headless.hover(behind.0, behind.1);
    headless.settle();
    headless.wait(PAST_FAST);
    assert_eq!(
        headless.pixel(behind.0 as usize, behind.1 as usize),
        behind_before,
        "the scrim takes the hover"
    );
    headless.click(behind.0, behind.1);
    headless.settle();
    assert_eq!(
        harness.get_behind_clicks(),
        0,
        "the scrim stops the pointer"
    );
    assert!(harness.get_open(), "a click on the scrim leaves it open");
}

/// The focus went to the default action: two Tabs pass «Cancel», go round the end and reach the check box, the first
/// control; Space ticks it. Escaped to the window, the second Tab would land on the buttons behind.
#[test]
fn tab_goes_round_inside_the_dialog_from_the_default_action() {
    let (mut headless, harness) = shown();
    open_by_click(&mut headless, &harness);

    headless.key(Key::Tab);
    headless.key(Key::Tab);
    headless.key(Key::Space);
    assert!(
        harness.get_box_checked(),
        "Tab goes round inside the dialog, to its first control"
    );
}

/// Enter on the check box (which does not take it) chooses the default action, and the dialog closes.
#[test]
fn enter_from_the_check_box_chooses_the_default_action() {
    let (mut headless, harness) = shown();
    open_by_click(&mut headless, &harness);
    // To the check box, and ticked.
    headless.key(Key::Tab);
    headless.key(Key::Tab);
    headless.key(Key::Space);

    headless.key(Key::Return);
    assert_eq!(harness.get_activations(), 1, "Enter chooses one action");
    assert_eq!(
        harness.get_last_index(),
        DEFAULT,
        "Enter from anywhere in the dialog chooses the default action"
    );
    assert!(!harness.get_open(), "an action closes the dialog");
    assert_eq!(harness.get_closings(), 1, "`closed` says it closed");
}

/// It fades out over `fast`.
#[test]
fn a_closing_dialog_fades_out_over_fast() {
    let (mut headless, harness) = shown();
    let ground = headless.pixel(GROUND.0, GROUND.1);
    open_by_click(&mut headless, &harness);
    let scrim = headless.pixel(GROUND.0, GROUND.1);
    // The pointer rests away from the opening button, on the one under the scrim.
    let behind = behind(&harness);
    headless.hover(behind.0, behind.1);
    headless.settle();
    headless.key(Key::Return);

    headless.wait(MID_CLOSING);
    let closing = headless.pixel(GROUND.0, GROUND.1);
    assert!(closing != scrim && closing != ground, "the scrim fades out");
    headless.wait(BETWEEN_FADES - MID_CLOSING);
    let closed = frame(&headless);
    headless.wait(PAST_OPEN_AND_CLOSE);
    headless.settle();
    // The whole window: the last of the scrim alone rounds to the ground, the last of the text does not.
    assert!(
        closed == frame(&headless),
        "it closes over `fast`: nothing is left of it before `slow`"
    );
    assert_eq!(
        headless.pixel(GROUND.0, GROUND.1),
        ground,
        "the scrim fades away"
    );
}

/// Shift+Tab from the default action reaches the check box, then goes round the start to the last action, «Cancel»;
/// Space chooses it.
#[test]
fn shift_tab_goes_round_inside_the_dialog_to_its_last_action() {
    let (mut headless, harness) = shown();
    open_by_click(&mut headless, &harness);

    back_tab(&mut headless);
    back_tab(&mut headless);
    headless.key(Key::Space);
    assert_eq!(
        harness.get_last_index(),
        CANCEL,
        "Shift+Tab goes round inside the dialog, to its last action"
    );
    assert!(!harness.get_open(), "«Cancel» closes the dialog");
}

/// Esc chooses the cancel action.
#[test]
fn esc_chooses_the_cancel_action() {
    let (mut headless, harness) = shown();
    replay_two_actions(&mut headless, &harness);
    reopen_by_keyboard(&mut headless, &harness);

    headless.key(Key::Escape);
    assert_eq!(harness.get_activations(), 3, "Esc chooses one action");
    assert_eq!(harness.get_last_index(), CANCEL, "Esc chooses «Cancel»");
    assert!(!harness.get_open(), "Esc closes the dialog");
}

/// A disabled default: the focus goes to the first control, the check box, and Enter does nothing; Esc still closes it.
#[test]
fn a_disabled_default_leaves_enter_without_effect() {
    let (mut headless, harness) = shown();
    // Three actions and closings first, the last by Esc; the box stays ticked.
    replay_two_actions(&mut headless, &harness);
    reopen_by_keyboard(&mut headless, &harness);
    headless.key(Key::Escape);
    past_the_fade(&mut headless);

    harness.set_default_disabled(true);
    headless.settle();
    reopen_by_keyboard(&mut headless, &harness);
    headless.key(Key::Return);
    assert!(
        harness.get_open(),
        "Enter leaves it open: the default is disabled"
    );
    assert_eq!(
        harness.get_activations(),
        3,
        "a disabled default is not chosen"
    );
    headless.key(Key::Space);
    assert!(
        !harness.get_box_checked(),
        "the focus went to the first control: Space unticks the check box"
    );
    headless.key(Key::Escape);
    assert!(!harness.get_open(), "Esc still closes it");
    assert_eq!(harness.get_closings(), 4, "every close says `closed`");
}

/// It says its reason in its tooltip: on the disabled default, left of «Cancel», only the tooltip changes a pixel.
#[test]
fn a_disabled_action_says_its_reason_in_its_tooltip() {
    let (mut headless, harness) = shown();
    harness.set_default_disabled(true);
    headless.settle();
    open_by_click(&mut headless, &harness);

    let default_x = NORMAL_X + NORMAL - INSET - BEFORE_CANCEL;
    headless.hover(default_x, footer_y(&harness));
    headless.settle();
    // Past any hover's fade, before the tooltip's delay.
    headless.wait(PAST_FAST);
    let resting = frame(&headless);
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert!(
        frame(&headless) != resting,
        "a disabled action says its reason in its tooltip"
    );
}

/// A focused button takes Enter itself: Tab from the default action to «Cancel», then Enter.
#[test]
fn a_focused_button_takes_enter_itself() {
    let (mut headless, harness) = shown();
    open_by_click(&mut headless, &harness);

    headless.key(Key::Tab);
    headless.key(Key::Return);
    assert_eq!(
        harness.get_last_index(),
        CANCEL,
        "a focused button takes Enter itself"
    );
}

/// The buttons sit at the bottom right in the order given: the last one, «Cancel», ends at the inner right edge.
#[test]
fn the_buttons_sit_at_the_bottom_right_in_the_order_given() {
    let (mut headless, harness) = shown();
    open_by_click(&mut headless, &harness);

    headless.click(NORMAL_X + NORMAL - INSET - 4.0, footer_y(&harness));
    headless.settle();
    assert_eq!(
        harness.get_last_index(),
        CANCEL,
        "the buttons are at the bottom right, the last one given last"
    );
}

/// Modal: no wheel turn and no key reaches the screen behind; closed, the wheel reaches it again.
#[test]
fn no_wheel_turn_and_no_key_reaches_the_screen_behind() {
    let (mut headless, harness) = shown();
    open_by_click(&mut headless, &harness);

    let wheel = (harness.get_wheel_x() + CONTROL_LG, CONTROL_LG);
    headless.wheel_burst(wheel.0, wheel.1, -NOTCH, BURST);
    assert_eq!(harness.get_wheels(), 0, "the scrim takes the wheel");
    headless.key(Key::Delete);
    assert_eq!(
        harness.get_leaked_keys(),
        0,
        "the screen's shortcuts never fire behind it"
    );
    harness.invoke_cancel_dialog();
    headless.settle();
    past_the_fade(&mut headless);
    headless.wheel_burst(wheel.0, wheel.1, -NOTCH, BURST);
    assert!(
        harness.get_wheels() > 0,
        "closed, the wheel reaches the area"
    );
}

/// The window's close button, `cancel()`, chooses the cancel action.
#[test]
fn cancel_chooses_the_cancel_action() {
    let (mut headless, harness) = shown();
    open_by_click(&mut headless, &harness);

    harness.invoke_cancel_dialog();
    headless.settle();
    assert_eq!(harness.get_last_index(), CANCEL, "`cancel()` is Esc");
    assert!(!harness.get_open());
}

/// `activate-default()` chooses the default action, for a field that takes Enter itself.
#[test]
fn activate_default_chooses_the_default_action() {
    let (mut headless, harness) = shown();
    open_by_click(&mut headless, &harness);

    harness.invoke_accept_dialog();
    headless.settle();
    assert_eq!(harness.get_last_index(), DEFAULT, "`activate-default()`");
    assert!(!harness.get_open());
}

/// With no cancel action, Esc closes with -1.
#[test]
fn esc_with_no_cancel_action_closes_without_one() {
    let (mut headless, harness) = shown();
    harness.set_cancel_at(NONE);
    open_by_click(&mut headless, &harness);

    headless.key(Key::Escape);
    assert_eq!(
        harness.get_last_index(),
        NONE,
        "Esc with no cancel action: closed without one"
    );
    assert!(!harness.get_open());
}

/// `close-on-escape: false`: Esc stops at the dialog and leaves it open.
#[test]
fn esc_leaves_it_open_when_close_on_escape_is_off() {
    let (mut headless, harness) = shown();
    harness.set_escape_closes(false);
    open_by_click(&mut headless, &harness);

    let chosen = harness.get_activations();
    headless.key(Key::Escape);
    assert!(harness.get_open(), "Esc does not close it");
    assert_eq!(harness.get_activations(), chosen);
}

/// `close-on-scrim`: a click on the scrim cancels, and still reaches nothing behind.
#[test]
fn a_click_on_the_scrim_cancels_when_close_on_scrim_is_on() {
    let (mut headless, harness) = shown();
    harness.set_scrim_closes(true);
    open_by_click(&mut headless, &harness);

    let behind = behind(&harness);
    headless.click(behind.0, behind.1);
    headless.settle();
    assert!(!harness.get_open(), "a click on the scrim closes it");
    assert_eq!(harness.get_last_index(), CANCEL);
    assert_eq!(harness.get_behind_clicks(), 0);
}

/// `initial-focus: first`: the focus goes to the first control, though the default is enabled.
#[test]
fn initial_focus_first_goes_to_the_first_control() {
    let (mut headless, harness) = shown();
    harness.set_focus_mode(DialogFocus::First);
    let ticked = harness.get_box_checked();
    open_by_click(&mut headless, &harness);

    headless.key(Key::Space);
    assert_ne!(
        harness.get_box_checked(),
        ticked,
        "the focus went to the first control"
    );
}

/// However it closes (`closed`), the screen's button has the focus again: each reopening is Space on it.
#[test]
fn the_focus_goes_back_to_the_opening_button_however_the_dialog_closes() {
    let (mut headless, harness) = shown();
    open_by_click(&mut headless, &harness);
    // Enter on the default action.
    headless.key(Key::Return);
    past_the_fade(&mut headless);
    reopen_by_keyboard(&mut headless, &harness);
    // Space on «Cancel».
    back_tab(&mut headless);
    back_tab(&mut headless);
    headless.key(Key::Space);
    past_the_fade(&mut headless);
    reopen_by_keyboard(&mut headless, &harness);
    headless.key(Key::Escape);
    past_the_fade(&mut headless);
    // Esc from the check box, the default disabled.
    harness.set_default_disabled(true);
    headless.settle();
    reopen_by_keyboard(&mut headless, &harness);
    headless.key(Key::Escape);
    past_the_fade(&mut headless);
    harness.set_default_disabled(false);
    headless.settle();
    reopen_by_keyboard(&mut headless, &harness);
    // Enter on a focused «Cancel».
    headless.key(Key::Tab);
    headless.key(Key::Return);
    past_the_fade(&mut headless);
    reopen_by_keyboard(&mut headless, &harness);
    // A click on «Cancel».
    headless.click(NORMAL_X + NORMAL - INSET - 4.0, footer_y(&harness));
    headless.settle();
    past_the_fade(&mut headless);
    reopen_by_keyboard(&mut headless, &harness);
    harness.invoke_cancel_dialog();
    headless.settle();
    past_the_fade(&mut headless);
    reopen_by_keyboard(&mut headless, &harness);
    harness.invoke_accept_dialog();
    headless.settle();
    past_the_fade(&mut headless);
    // Esc with no cancel action.
    harness.set_cancel_at(NONE);
    reopen_by_keyboard(&mut headless, &harness);
    headless.key(Key::Escape);
    past_the_fade(&mut headless);
    harness.set_cancel_at(CANCEL);
    reopen_by_keyboard(&mut headless, &harness);
    // Closed by the screen.
    close(&mut headless, &harness);
    // A click on the scrim.
    harness.set_scrim_closes(true);
    reopen_by_keyboard(&mut headless, &harness);
    let behind = behind(&harness);
    headless.click(behind.0, behind.1);
    headless.settle();
    past_the_fade(&mut headless);
    reopen_by_keyboard(&mut headless, &harness);
}

/// Reduced motion: the scrim is there at once, and gone at once.
#[test]
fn reduced_motion_shows_and_hides_the_scrim_at_once() {
    let (mut headless, harness) = shown();
    let ground = headless.pixel(GROUND.0, GROUND.1);
    // The scrim's colour, from an opening with its motion.
    open_by_click(&mut headless, &harness);
    let scrim = headless.pixel(GROUND.0, GROUND.1);
    close(&mut headless, &harness);

    harness.set_reduced(true);
    harness.set_open(true);
    headless.settle();
    assert_eq!(headless.pixel(GROUND.0, GROUND.1), scrim, "at once");
    headless.wait(MID_OPENING);
    assert_eq!(
        headless.pixel(GROUND.0, GROUND.1),
        scrim,
        "nothing moves under reduced motion"
    );
    harness.set_open(false);
    headless.settle();
    assert_eq!(headless.pixel(GROUND.0, GROUND.1), ground, "gone at once");
}

/// As tall as its content: a description longer than a line wraps and makes it taller.
#[test]
fn a_long_description_wraps_and_makes_the_dialog_taller() {
    let (mut headless, harness) = shown();

    let short = harness.get_panel_height();
    harness.set_description(LONG.into());
    headless.settle();
    assert!(
        harness.get_panel_height() > short,
        "a long description wraps"
    );
    assert_eq!(harness.get_panel_width(), NORMAL, "and keeps the width");
}

/// `dialog-pad` only around the parts that are there, `dialog-gap` between the body's blocks.
#[test]
fn only_the_parts_there_are_take_the_pads_and_gaps() {
    let (_headless, harness) = shown();

    let title_only = harness.get_title_only_height();
    assert_eq!(
        harness.get_with_action_height() - title_only,
        DIALOG_PAD + CONTROL_LG,
        "the footer, `dialog-pad` under the title"
    );
    assert_eq!(
        harness.get_one_block_height() - title_only,
        DIALOG_PAD + CONTROL_LG,
        "the body, `dialog-pad` under the title"
    );
    assert_eq!(
        harness.get_two_blocks_height() - harness.get_one_block_height(),
        DIALOG_GAP + CONTROL_LG,
        "a second block, `dialog-gap` under the first"
    );
}

/// Never closer than `dialog-margin` to the edges across either.
#[test]
fn a_narrow_window_keeps_the_margin_at_both_sides() {
    let (mut headless, harness) = shown();

    headless.resize(NARROW, HEIGHT);
    headless.settle();
    assert_eq!(
        harness.get_panel_width(),
        NARROW as f32 - 2.0 * MARGIN,
        "a narrow window keeps the margin at both sides"
    );
}

/// A body taller than the window: the dialog keeps its margin from the edges.
#[test]
fn a_tall_dialog_keeps_the_margin_above_and_below() {
    let (mut headless, harness) = shown();
    open_tall(&mut headless, &harness);

    assert_eq!(harness.get_tall_panel_width(), SMALL, "small is 400 wide");
    assert_eq!(
        harness.get_tall_panel_height(),
        TALL_HEIGHT,
        "a tall dialog stays `dialog-margin` from the top and the bottom"
    );
    assert!(
        harness.get_tall_panel_height() + 2.0 * MARGIN <= HEIGHT as f32,
        "inside the window"
    );
}

/// The middle of the tall dialog's body.
fn tall_body(harness: &KitDialogHarness) -> (f32, f32) {
    (
        harness.get_tall_panel_x() + SMALL / 2.0,
        harness.get_tall_panel_y() + TALL_HEIGHT / 2.0,
    )
}

/// A column of the tall dialog's body at `x`, over its middle half: across its text, or over the right padding beside
/// it, where the scroll bar is.
fn tall_column(headless: &Headless, harness: &KitDialogHarness, x: f32) -> Vec<[u8; 4]> {
    let top = (tall_body(harness).1 - TALL_HEIGHT / 4.0) as usize;
    (0..(TALL_HEIGHT / 2.0) as usize)
        .map(|dy| headless.pixel(x as usize, top + dy))
        .collect()
}

/// The tall body's lines, their start and their numbers: «Line » alone is the same on every line.
fn tall_text(headless: &Headless, harness: &KitDialogHarness) -> Vec<[u8; 4]> {
    let left = harness.get_tall_panel_x() + INSET;
    (0..TEXT_SPAN as usize)
        .flat_map(|dx| tall_column(headless, harness, left + dx as f32))
        .collect()
}

/// Its body scrolls, a scroll bar over its right padding.
#[test]
fn a_tall_body_scrolls_under_a_bar_over_its_right_padding() {
    let (mut headless, harness) = shown();
    let raised = rgba(harness.global::<Theme>().get_raised());
    open_tall(&mut headless, &harness);

    let text_before = tall_text(&headless, &harness);
    let bar_x = harness.get_tall_panel_x() + SMALL - 1.0 - DIALOG_PAD / 2.0;
    assert!(
        tall_column(&headless, &harness, bar_x)
            .iter()
            .any(|pixel| *pixel != raised),
        "a scroll bar over the right padding says the body scrolls"
    );
    let body = tall_body(&harness);
    headless.wheel_burst(body.0, body.1, -NOTCH, BURST);
    headless.wait(PAST_OPEN_AND_CLOSE);
    assert!(
        tall_text(&headless, &harness) != text_before,
        "the body scrolls"
    );
}

/// A body taller than its room is a Tab stop (WCAG 2.1.1): the focus opens on «Apply», a Tab passes «Close» and the
/// next goes round to the body, the first stop, where ↓ scrolls it. A body with nothing to focus that fits is none:
/// `tab_goes_round_inside_the_dialog_from_the_default_action` reaches the check box on the same two Tabs.
#[test]
fn tab_reaches_a_tall_body_and_the_arrows_scroll_it() {
    let (mut headless, harness) = shown();
    open_tall(&mut headless, &harness);
    let text_before = tall_text(&headless, &harness);

    headless.key(Key::Tab);
    headless.key(Key::Tab);
    headless.key(Key::DownArrow);
    assert!(
        tall_text(&headless, &harness) != text_before,
        "Tab reached the body, and ↓ scrolls it"
    );
}

/// The tall dialog's title (the harness's).
const TALL_TITLE: &str = "Open 40 items?";

/// The body's Tab stop is named by the dialog's title, as the dialog itself is: a screen reader finds two groups of
/// that name, the panel and its scrolling body.
#[test]
fn a_tall_body_is_named_by_the_title() {
    let (mut headless, harness) = shown();
    open_tall(&mut headless, &harness);

    assert_eq!(
        named(&harness, TALL_TITLE, AccessibleRole::Groupbox).len(),
        2,
        "the panel and its body are named by the title"
    );
}

/// Its first action keeps it open.
#[test]
fn a_keep_open_action_leaves_the_dialog_open_until_esc() {
    let (mut headless, harness) = shown();
    open_tall(&mut headless, &harness);

    headless.key(Key::Return);
    assert_eq!(harness.get_tall_activations(), 1, "Enter chooses «Apply»");
    assert!(harness.get_tall_open(), "`keep-open` leaves it open");
    headless.key(Key::Escape);
    assert!(!harness.get_tall_open(), "Esc closes the tall dialog too");
}

/// Large is 680 wide.
#[test]
fn a_large_dialog_is_680_wide() {
    let (mut headless, harness) = shown();

    harness.set_tall_size(DialogSize::Large);
    headless.settle();
    assert_eq!(harness.get_tall_panel_width(), LARGE, "large is 680 wide");
}

/// A dialog keeps the normal sizes in compact density (`docs/slint.md` › Sizes and density): its footer, `dialog-pad`
/// and its buttons, is as tall as in normal density.
#[test]
fn dialog_buttons_keep_their_height_in_compact_density() {
    let (mut headless, harness) = shown();
    let footer = |harness: &KitDialogHarness| {
        harness.get_with_action_height() - harness.get_title_only_height()
    };
    let normal = footer(&harness);

    harness.global::<Size>().set_compact(true);
    headless.settle();
    assert_eq!(
        footer(&harness),
        normal,
        "the footer's buttons are as tall in compact as in normal density"
    );
}

/// Three long Italian actions in a small dialog do not fit in a row (its band leaves an inside narrower than three
/// buttons at `button-min-w`, so no font fits them): they stack, each as wide as the panel's inside,
/// `dialog-button-gap` apart, in the order given (the decisive one on top), so no label is cut.
#[test]
fn long_actions_in_a_small_dialog_stack_full_width() {
    let (mut headless, harness) = shown();
    harness.set_wordy_open(true);
    past_the_fade(&mut headless);
    let left = harness.get_wordy_panel_x() + INSET;
    let inside = harness.get_wordy_panel_width() - 2.0 * INSET;
    let mut above: Option<f32> = None;
    for action in ["Elimina definitivamente", "Sposta nel Cestino", "Annulla"] {
        let button = only(&harness, action, AccessibleRole::Button);
        let (place, size) = (button.absolute_position(), button.size());
        assert_eq!(
            (place.x, size.width),
            (left, inside),
            "«{action}» spans the panel's inside"
        );
        if let Some(y) = above {
            assert_eq!(
                place.y,
                y + CONTROL_LG + BUTTON_GAP,
                "«{action}» sits under the one before it"
            );
        }
        above = Some(place.y);
    }
}

/// Whether a polite live region says `text` (what Narrator announces as it appears).
fn said(harness: &KitDialogHarness, text: &str) -> bool {
    named(harness, text, AccessibleRole::Text)
        .iter()
        .any(|element| element.accessible_live_region() == Some(AccessibleLiveness::Polite))
}

/// The confirmation's title.
const TITLE: &str = "Move 3 items to the Recycle Bin?";

/// As it opens, Narrator says the question, not only the focused button: one polite live region says the title then
/// the description while it is open (two regions raised in one frame could lose the title).
#[test]
fn opening_says_the_title_and_the_description() {
    let (mut headless, harness) = shown();
    const BOTH: &str =
        "Move 3 items to the Recycle Bin? You can restore them from the Recycle Bin.";
    assert!(!said(&harness, BOTH), "nothing is said while it is closed");
    harness.set_open(true);
    past_the_fade(&mut headless);
    assert!(said(&harness, BOTH), "the title, then the description");
    assert!(!said(&harness, TITLE), "in one region, not two");
}

/// With no description, the region says the title alone.
#[test]
fn opening_a_dialog_without_a_description_says_its_title() {
    let (mut headless, harness) = shown();
    harness.set_description("".into());
    harness.set_open(true);
    past_the_fade(&mut headless);
    assert!(said(&harness, TITLE), "the title");
}

/// A title without its own end mark is said as a sentence of its own: a full stop before the description, so Narrator
/// pauses instead of running the two together.
#[test]
fn a_title_without_an_end_mark_is_said_as_its_own_sentence() {
    let (mut headless, harness) = shown();
    harness.set_confirm_title("Delete 3 items".into());
    harness.set_open(true);
    past_the_fade(&mut headless);
    assert!(
        said(
            &harness,
            "Delete 3 items. You can restore them from the Recycle Bin."
        ),
        "a full stop between the title and the description"
    );
}

/// `dialog-settings-w` and `dialog-settings-h`: Settings' fixed size (§ 6.10).
const SETTINGS_W: f32 = 780.0;
const SETTINGS_H: f32 = 560.0;
/// The panel's edge, `border-hairline`.
const HAIRLINE: f32 = 1.0;
/// `dialog-bar`: a flush dialog's footer bar, its line included; its buttons `space-8` from its bottom.
const BAR: f32 = 48.0;
const BAR_PAD: f32 = 8.0;
/// Settings' footer: its start action and its action (`KitDialogHarness`).
const RESTORE: &str = "Restore the defaults…";
const DONE: &str = "Done";
/// The second answer of Settings' question in the bar.
const NOT_NOW: &str = "Not now";
/// The shortcuts' search field, named by its placeholder.
const SEARCH: &str = "Search an action or a key";

/// The harness with Settings' dialog open, faded in.
fn settings_shown() -> (Headless, KitDialogHarness) {
    let (mut headless, harness) = shown();
    harness.set_settings_open(true);
    past_the_fade(&mut headless);
    (headless, harness)
}

/// A fixed width and height replace the size's width and the content's height, centred as any dialog.
#[test]
fn a_fixed_size_sets_the_panel() {
    let (_headless, harness) = settings_shown();
    assert_eq!(
        (
            harness.get_settings_panel_width(),
            harness.get_settings_panel_height()
        ),
        (SETTINGS_W, SETTINGS_H)
    );
    assert_eq!(
        (
            harness.get_settings_panel_x(),
            harness.get_settings_panel_y()
        ),
        (
            (WIDTH as f32 - SETTINGS_W) / 2.0,
            (HEIGHT as f32 - SETTINGS_H) / 2.0
        ),
        "centred"
    );
}

/// A fixed height taller than the room still keeps `dialog-margin` above and below.
#[test]
fn a_fixed_height_keeps_the_margin_in_a_short_window() {
    let (mut headless, harness) = settings_shown();
    let short = SETTINGS_H as u32;
    headless.resize(WIDTH, short);
    headless.settle();
    assert_eq!(
        harness.get_settings_panel_height(),
        short as f32 - 2.0 * MARGIN
    );
}

/// A flush body with no title row: its content fills the panel inside the edge, from the top down to the footer's bar.
#[test]
fn a_flush_body_fills_the_room_inside_the_edge() {
    let (_headless, harness) = settings_shown();
    let (x, y) = (
        harness.get_settings_panel_x(),
        harness.get_settings_panel_y(),
    );
    assert_eq!(
        (harness.get_fill_x(), harness.get_fill_y()),
        (x + HAIRLINE, y + HAIRLINE),
        "from the panel's corner, inside the edge"
    );
    assert_eq!(
        (harness.get_fill_width(), harness.get_fill_height()),
        (
            SETTINGS_W - 2.0 * HAIRLINE,
            SETTINGS_H - 2.0 * HAIRLINE - BAR
        ),
        "across the panel, down to the bar"
    );
}

/// A flush dialog's footer is a bar: its start action at its left and its action at its right, `dialog-pad` in from
/// the edge, both `space-8` above the bar's bottom.
#[test]
fn the_footer_bar_holds_the_start_at_its_left_and_the_actions_at_its_right() {
    let (_headless, harness) = settings_shown();
    let (x, y) = (
        harness.get_settings_panel_x(),
        harness.get_settings_panel_y(),
    );
    let button_y = y + SETTINGS_H - HAIRLINE - BAR_PAD - CONTROL_LG;
    let restore = only(&harness, RESTORE, AccessibleRole::Button);
    assert_eq!(
        (restore.absolute_position().x, restore.absolute_position().y),
        (x + INSET, button_y),
        "the start action at the bar's left"
    );
    let done = only(&harness, DONE, AccessibleRole::Button);
    assert_eq!(
        (
            done.absolute_position().x + done.size().width,
            done.absolute_position().y
        ),
        (x + SETTINGS_W - INSET, button_y),
        "the action at the bar's right"
    );
}

/// The note takes the room between the start actions and the actions.
#[test]
fn the_footer_note_sits_between_the_start_and_the_actions() {
    let (_headless, harness) = settings_shown();
    let restore = only(&harness, RESTORE, AccessibleRole::Button);
    let done = only(&harness, DONE, AccessibleRole::Button);
    let note = named(
        &harness,
        "Changes apply at once: nothing to save.",
        AccessibleRole::Text,
    );
    assert!(!note.is_empty(), "the note is drawn");
    let start = note[0].absolute_position().x;
    assert!(
        start >= restore.absolute_position().x + restore.size().width + BUTTON_GAP,
        "after the start action and its gap: {start}"
    );
    assert!(
        start + note[0].size().width <= done.absolute_position().x - BUTTON_GAP,
        "before the action and its gap"
    );
}

/// A start action says `start-activated`, and one with `keep-open` leaves the dialog open, even when the screen takes
/// that start action away in answer (Settings' «Restore the defaults…» asks in the bar).
#[test]
fn a_start_action_says_so_and_keep_open_keeps_the_dialog() {
    let (mut headless, harness) = settings_shown();
    let restore = only(&harness, RESTORE, AccessibleRole::Button);
    let (place, size) = (restore.absolute_position(), restore.size());
    headless.click(place.x + size.width / 2.0, place.y + size.height / 2.0);
    headless.settle();
    assert_eq!(harness.get_start_activations(), 1);
    assert!(harness.get_settings_asking(), "the bar asks");
    assert!(harness.get_settings_open(), "it stays open");
}

/// An action with `keep-open` leaves the dialog open even when the screen gives other actions in answer: the bar's
/// question answered, Settings stays.
#[test]
fn keep_open_holds_when_the_actions_change_in_answer() {
    let (mut headless, harness) = settings_shown();
    press_button(&mut headless, &harness, RESTORE);
    press_button(&mut headless, &harness, NOT_NOW);
    assert!(!harness.get_settings_asking(), "the bar is back");
    assert!(harness.get_settings_open(), "it stays open");
}

/// The harness with the shortcuts' dialog open, faded in.
fn shortcuts_shown() -> (Headless, KitDialogHarness) {
    let (mut headless, harness) = shown();
    harness.set_shortcuts_open(true);
    past_the_fade(&mut headless);
    (headless, harness)
}

/// The search field ends the title row, `inset` in from the panel's right edge.
#[test]
fn a_search_field_ends_the_title_row() {
    let (_headless, harness) = shortcuts_shown();
    let field = only(&harness, SEARCH, AccessibleRole::Search);
    let right = harness.get_shortcuts_panel_x() + harness.get_shortcuts_panel_width() - INSET;
    assert_eq!(field.absolute_position().x + field.size().width, right);
}

/// With the focus on the first control, the search field takes the typing, and the dialog's `search-text` has it.
#[test]
fn the_title_rows_search_field_takes_the_typing() {
    let (mut headless, harness) = shortcuts_shown();
    headless.type_keys("ctrl");
    assert_eq!(harness.get_search_text(), "ctrl");
}

/// The title row's search field and the dialog share Esc: the first one clears the typed text and leaves the dialog
/// open; the next one, on an empty text, reaches the dialog, which cancels.
#[test]
fn esc_in_the_title_rows_search_clears_it_before_the_dialog_closes() {
    let (mut headless, harness) = shortcuts_shown();
    headless.type_keys("ctrl");
    headless.key(Key::Escape);
    past_the_fade(&mut headless);
    assert_eq!(
        harness.get_search_text(),
        "",
        "the first Esc clears the text"
    );
    assert!(harness.get_shortcuts_open(), "and leaves the dialog open");
    headless.key(Key::Escape);
    past_the_fade(&mut headless);
    assert!(!harness.get_shortcuts_open(), "the next Esc closes it");
}

/// Three dialogs open over each other, the middle one closed first: the window's Close cancels the newest, then the
/// oldest, never a dialog already closed (`Modal.top` follows the dialogs still open).
#[test]
fn close_reaches_the_oldest_once_the_middle_one_closed_first() {
    let (mut headless, harness) = shown();
    open_by_click(&mut headless, &harness);
    open_tall(&mut headless, &harness);
    harness.set_wordy_open(true);
    headless.settle();
    harness.set_tall_open(false);
    headless.settle();

    harness.invoke_close_window();
    headless.settle();
    assert!(!harness.get_wordy_open(), "Close cancels the newest dialog");
    assert!(harness.get_open(), "the oldest is still open");
    harness.invoke_close_window();
    headless.settle();
    assert!(!harness.get_open(), "the next Close cancels the oldest");
    assert_eq!(
        harness.get_last_index(),
        CANCEL,
        "through its cancel action"
    );
}

/// A cancel action that is disabled (a step that cannot stop) leaves Esc and `cancel()` without effect.
#[test]
fn a_disabled_cancel_action_leaves_esc_without_effect() {
    let (mut headless, harness) = shown();
    harness.set_cancel_at(0);
    harness.set_default_disabled(true);
    headless.settle();
    open_by_click(&mut headless, &harness);

    headless.key(Key::Escape);
    harness.invoke_cancel_dialog();
    headless.settle();
    assert!(harness.get_open(), "the dialog stays open");
    assert_eq!(harness.get_activations(), 0, "no action is chosen");
}
