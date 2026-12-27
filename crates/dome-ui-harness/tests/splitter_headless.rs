//! The Splitter's sizes in percent and its panes that close, off screen (`crates/dome-ui/ui/components/splitter/`), on
//! its test window `KitSplitterHarness`: a splitter across the window whose first pane keeps its share of the window as
//! the window is resized, step by step, without a `resized`; dragged, it keeps its new share; a double click and Enter
//! put it back at the default, 42 % of the window at that size; and End reaches a limit in percent, which follows the
//! window too. A side panel that Enter closes and opens again at the size it had, that the screen closes without a
//! `resized`, that a drag closes under half its minimum and opens back past it, where an arrow towards the closed
//! pane does nothing and the other one opens it at its minimum, and a double click at the default; and a first pane
//! that closes the same way at the other end. Esc during a drag puts it back; a drag that ended, or a press after a
//! release never heard, lets the next Esc go on; so does a release lost outside the window, which ends the drag where
//! it is, and the next drag of another splitter is the only one Esc puts back.

use crate::generated::KitSplitterHarness;
use dome_ui_headless::Headless;
use dome_ui_headless::access::only;
use dome_ui_headless::lengths::near;
use i_slint_backend_testing::AccessibleRole;
use slint::ComponentHandle;
use slint::platform::Key;

dome_ui_harness::test_window!("kit-splitter-harness");

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;

/// The first pane's share of the window: 42 % by default, at most 75 % (`max-before: self.total * 75%`).
const SHARE: f32 = 0.42;
const MAX_SHARE: f32 = 0.75;
/// Half of the splitter's height, `treemap-min` (120).
const MID: f32 = 60.0;
/// The line (`border-hairline`): the pointer takes it at its middle.
const LINE: f32 = 1.0;
/// A double click this far right of the line is inside the 6 px hit area (`splitter-hit`).
const INSIDE_HIT: f32 = 3.0;
/// How far the test drags it.
const DRAG: f32 = 50.0;
/// A drag as the real pointer sends it: ten moves, a frame after each.
const DRAG_STEPS: u32 = 10;
/// The window's widths as a user drags its corner, narrower and back.
const NARROWER: [u32; 3] = [900, 800, 700];
const WIDER: [u32; 3] = [800, 900, 960];
/// A share read back from a length divided by the total.
const SHARE_EPSILON: f32 = 0.001;

/// Resizes the window through each of `widths` in turn, a frame after each, and checks the first pane keeps `share` of
/// the window at every step.
fn resize_through(
    headless: &mut Headless,
    harness: &KitSplitterHarness,
    widths: &[u32],
    share: f32,
) {
    for &width in widths {
        headless.resize(width, HEIGHT);
        headless.settle();
        assert!(
            near(harness.get_percent_actual(), share * width as f32),
            "at {width} the first pane keeps {share} of the window: {}",
            harness.get_percent_actual()
        );
    }
}

/// The harness shown off screen, its first frames drawn, on this test's thread.
fn open() -> (Headless, KitSplitterHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitSplitterHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

/// Drags the first pane's line `DRAG` to the right in a window narrowed to the last of `NARROWER`, and returns where
/// the line was and that width.
fn drag_first_line(headless: &mut Headless) -> (f32, f32) {
    let narrow = NARROWER[NARROWER.len() - 1] as f32;
    let from = SHARE * narrow;
    headless.press(from + LINE / 2.0, MID);
    headless.settle();
    headless.sweep(
        (from + LINE / 2.0, MID),
        (from + DRAG + LINE / 2.0, MID),
        DRAG_STEPS,
    );
    headless.settle();
    headless.release(from + DRAG + LINE / 2.0, MID);
    headless.settle();
    (from, narrow)
}

/// The window narrowed and the first pane's line dragged, then the new share it took.
fn narrow_and_drag(headless: &mut Headless, harness: &KitSplitterHarness) -> f32 {
    resize_through(headless, harness, &NARROWER, SHARE);
    let (from, narrow) = drag_first_line(headless);
    (from + DRAG) / narrow
}

#[test]
fn the_first_pane_takes_its_share_of_the_window() {
    let (_headless, harness) = open();

    // The harness's constants are the spec's: the splitter spans the window, its first pane 42 % of it.
    assert_eq!(
        harness.get_percent_total(),
        WIDTH as f32,
        "the splitter spans the window"
    );
    assert!(
        near(harness.get_percent_actual(), SHARE * WIDTH as f32),
        "42 % of the window: {}",
        harness.get_percent_actual()
    );
}

#[test]
fn the_first_pane_keeps_its_share_as_the_window_narrows_without_resized() {
    let (mut headless, harness) = open();

    // The window narrows: the first pane keeps 42 % at every step, and the screen is not told `resized`.
    resize_through(&mut headless, &harness, &NARROWER, SHARE);
    assert!(
        (harness.get_percent_share() - SHARE).abs() < SHARE_EPSILON,
        "the share itself is kept"
    );
    assert_eq!(
        harness.get_percent_resizes(),
        0,
        "no `resized` for a window resized"
    );
}

#[test]
fn a_drag_writes_a_new_share_and_says_resized() {
    let (mut headless, harness) = open();
    resize_through(&mut headless, &harness, &NARROWER, SHARE);

    // A drag gives it a new share, which `resized` reports as a length.
    let (from, narrow) = drag_first_line(&mut headless);
    let dragged = (from + DRAG) / narrow;
    assert!(
        near(harness.get_percent_actual(), from + DRAG),
        "it follows the pointer: {}",
        harness.get_percent_actual()
    );
    assert!(
        (harness.get_percent_share() - dragged).abs() < SHARE_EPSILON,
        "a drag writes the share: {}",
        harness.get_percent_share()
    );
    assert!(
        near(harness.get_percent_last_resize(), from + DRAG),
        "`resized` says the length"
    );
}

#[test]
fn the_new_share_follows_the_window_as_it_widens() {
    let (mut headless, harness) = open();
    // A share dragged in a narrow window, as in the test above.
    let dragged = narrow_and_drag(&mut headless, &harness);

    // The window widens back: the new share follows it.
    resize_through(&mut headless, &harness, &WIDER, dragged);
}

#[test]
fn a_double_click_on_the_line_puts_the_default_back() {
    let (mut headless, harness) = open();
    // A dragged share in the window at its first width, as in the test above.
    let dragged = narrow_and_drag(&mut headless, &harness);
    resize_through(&mut headless, &harness, &WIDER, dragged);

    // A double click on the line puts it back at the default, 42 % of the window at this size.
    let at = harness.get_percent_actual();
    headless.double_click(at + INSIDE_HIT, MID);
    headless.settle();
    assert!(
        near(harness.get_percent_actual(), SHARE * WIDTH as f32),
        "a double click: back to 42 %"
    );
}

#[test]
fn end_reaches_the_limit_in_percent_which_follows_the_window() {
    let (mut headless, harness) = open();

    // The keyboard: End reaches the limit in percent, which follows the window.
    headless.press_key(Key::Tab);
    headless.settle();
    headless.press_key(Key::End);
    headless.settle();
    assert!(
        near(harness.get_percent_actual(), MAX_SHARE * WIDTH as f32),
        "End: 75 % of the window"
    );
    resize_through(&mut headless, &harness, &NARROWER, MAX_SHARE);
}

#[test]
fn enter_puts_the_default_back_at_the_windows_new_size() {
    let (mut headless, harness) = open();
    let narrow = NARROWER[NARROWER.len() - 1] as f32;
    // At the limit in a narrowed window, as in the test above.
    headless.press_key(Key::Tab);
    headless.settle();
    headless.press_key(Key::End);
    headless.settle();
    resize_through(&mut headless, &harness, &NARROWER, MAX_SHARE);

    // Enter puts it back at 42 % of the window at its new size.
    headless.press_key(Key::Return);
    headless.settle();
    assert!(
        near(harness.get_percent_actual(), SHARE * narrow),
        "Enter: 42 % of the window at its new size"
    );
}

/// The side panel's splitter: `space-8` under the first one (`treemap-min` tall), as tall; `dialog-lg` (680) split
/// between a table and a side panel of `side-panel` (300) by default.
const SIDE_MID: f32 = 120.0 + 8.0 + 60.0;
const SIDE_TOTAL: f32 = 680.0;
const SIDE_DEFAULT: f32 = SIDE_TOTAL - 300.0 - LINE;
/// The side panel at `side-panel-min` (266: its columns at their narrowest and the scroll bar): the line's furthest
/// place while it is open.
const SIDE_MIN: f32 = 266.0;
const SIDE_HIGH: f32 = SIDE_TOTAL - LINE - SIDE_MIN;
/// Closed, the line sits at the side panel's end.
const SIDE_CLOSED: f32 = SIDE_TOTAL - LINE;
/// `splitter-step`.
const STEP: f32 = 16.0;
/// Where a drag leaves the side panel above half its minimum (133: 159 and 139 px), and below it (79 and 29 px).
const SIDE_OPEN_AT: f32 = 520.0;
const SIDE_CLOSE_AT: f32 = 600.0;
const SIDE_REOPEN_AT: f32 = 540.0;
const SIDE_RECLOSE_AT: f32 = 650.0;
/// A double click this far left of the closed line is inside its hit area, and inside the splitter's box.
const LEFT_IN_HIT: f32 = 2.0;
/// The stacked splitter: `dialog-lg` + `space-8` from the left, `side-panel-min` wide, under the first splitter; its
/// first pane at least `space-24`, so a drag under 12 px closes it.
const STACK_MID: f32 = 680.0 + 8.0 + SIDE_MIN / 2.0;
const STACK_TOP: f32 = 120.0 + 8.0;
const STACK_MIN: f32 = 24.0;
const STACK_OPEN_AT: f32 = 20.0;
const STACK_CLOSE_AT: f32 = 5.0;

/// Drags the side panel's line from `from` through each of `to`, checking where the line is and whether the panel is
/// closed after each leg, then lets go at the last one.
fn drag_side(
    headless: &mut Headless,
    harness: &KitSplitterHarness,
    from: f32,
    legs: &[(f32, f32, bool)],
) {
    headless.press(from + LINE / 2.0, SIDE_MID);
    headless.settle();
    let mut at = from;
    for &(to, line, closed) in legs {
        headless.sweep(
            (at + LINE / 2.0, SIDE_MID),
            (to + LINE / 2.0, SIDE_MID),
            DRAG_STEPS,
        );
        headless.settle();
        assert_eq!(
            (harness.get_side_actual(), harness.get_side_collapsed()),
            (line, closed),
            "dragged to {to}"
        );
        at = to;
    }
    headless.release(at + LINE / 2.0, SIDE_MID);
    headless.settle();
}

/// Tabs to the side panel's line, the window's second Tab stop.
fn focus_side(headless: &mut Headless) {
    headless.press_key(Key::Tab);
    headless.press_key(Key::Tab);
    headless.settle();
}

/// The side panel closed with Enter, its line focused.
fn close_side(headless: &mut Headless) {
    focus_side(headless);
    headless.press_key(Key::Return);
    headless.settle();
}

/// The side panel closed with Enter and opened with ←, at its minimum.
fn open_side_at_minimum(headless: &mut Headless) {
    close_side(headless);
    headless.press_key(Key::LeftArrow);
    headless.settle();
}

/// The first of the stacked panes closed with Enter, its line focused: one Tab on from the side panel's.
fn close_stack(headless: &mut Headless) {
    focus_side(headless);
    headless.press_key(Key::Tab);
    headless.settle();
    headless.press_key(Key::Return);
    headless.settle();
}

#[test]
fn the_side_panel_opens_at_side_panel() {
    let (_headless, harness) = open();

    assert_eq!(
        (harness.get_side_total(), harness.get_side_actual()),
        (SIDE_TOTAL, SIDE_DEFAULT),
        "the side panel at `side-panel`"
    );
    let side_y = harness.get_side_y();
    assert_eq!(side_y + 60.0, SIDE_MID, "the side splitter's middle");
}

#[test]
fn enter_closes_the_side_panel() {
    let (mut headless, harness) = open();

    // Enter on the focused line closes the side panel.
    headless.press_key(Key::Tab);
    headless.press_key(Key::Tab);
    headless.settle();
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(
        (harness.get_side_actual(), harness.get_side_collapsed()),
        (SIDE_CLOSED, true),
        "Enter closes the side panel"
    );
    assert_eq!(harness.get_side_resizes(), 1, "closing says `resized`");
}

#[test]
fn enter_opens_the_closed_side_panel_again_at_the_size_it_had() {
    let (mut headless, harness) = open();
    // The side panel closed with Enter, as in the test above.
    close_side(&mut headless);

    // Enter opens it again, at the size it had.
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(
        (
            harness.get_side_actual(),
            harness.get_side_collapsed(),
            harness.get_side_resizes()
        ),
        (SIDE_DEFAULT, false, 2),
        "Enter opens it again, and says `resized`"
    );
    headless.press_key(Key::LeftArrow);
    headless.settle();
    headless.press_key(Key::Return);
    headless.settle();
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(
        (harness.get_side_actual(), harness.get_side_collapsed()),
        (SIDE_DEFAULT - STEP, false),
        "closed and opened, it is back at the size it had"
    );
}

#[test]
fn an_arrow_towards_the_closed_panel_does_nothing() {
    let (mut headless, harness) = open();
    close_side(&mut headless);

    // Closed, the arrow towards the closed panel does nothing.
    let resizes = harness.get_side_resizes();
    headless.press_key(Key::RightArrow);
    headless.settle();
    assert_eq!(
        (
            harness.get_side_actual(),
            harness.get_side_collapsed(),
            harness.get_side_resizes()
        ),
        (SIDE_CLOSED, true, resizes),
        "→ towards the closed panel does nothing"
    );
}

#[test]
fn the_arrow_away_from_the_closed_panel_opens_it_at_its_minimum() {
    let (mut headless, harness) = open();
    close_side(&mut headless);

    // Closed, the other arrow opens it at its minimum.
    headless.press_key(Key::LeftArrow);
    headless.settle();
    assert_eq!(
        (harness.get_side_actual(), harness.get_side_collapsed()),
        (SIDE_HIGH, false),
        "← opens it at its minimum"
    );
}

#[test]
fn the_screen_closes_and_opens_the_side_panel_without_resized() {
    let (mut headless, harness) = open();
    // Open at its minimum, as the test above leaves it.
    open_side_at_minimum(&mut headless);

    // The screen closes and opens it (a toolbar button) without `resized`.
    let resizes = harness.get_side_resizes();
    harness.set_side_collapsed(true);
    headless.settle();
    assert_eq!(
        harness.get_side_actual(),
        SIDE_CLOSED,
        "the screen closes it"
    );
    harness.set_side_collapsed(false);
    headless.settle();
    assert_eq!(
        (harness.get_side_actual(), harness.get_side_resizes()),
        (SIDE_HIGH, resizes),
        "and opens it, without `resized`"
    );
}

#[test]
fn a_drag_holds_the_side_panel_at_its_minimum_closes_it_under_half_and_opens_it_past() {
    let (mut headless, harness) = open();
    open_side_at_minimum(&mut headless);

    // A drag: held at the side panel's minimum, closed under half of it, open again past it, closed when let go.
    drag_side(
        &mut headless,
        &harness,
        SIDE_HIGH,
        &[
            (SIDE_OPEN_AT, SIDE_HIGH, false),
            (SIDE_CLOSE_AT, SIDE_CLOSED, true),
            (SIDE_REOPEN_AT, SIDE_HIGH, false),
            (SIDE_RECLOSE_AT, SIDE_CLOSED, true),
        ],
    );
    assert!(
        harness.get_side_collapsed(),
        "let go closed, it stays closed"
    );
}

#[test]
fn a_double_click_on_the_closed_line_opens_it_at_the_default() {
    let (mut headless, harness) = open();
    close_side(&mut headless);
    assert!(
        harness.get_side_collapsed(),
        "a closed line to double-click"
    );

    // A double click on the closed line opens it at the default.
    headless.double_click(SIDE_CLOSED - LEFT_IN_HIT, SIDE_MID);
    headless.settle();
    assert_eq!(
        (harness.get_side_actual(), harness.get_side_collapsed()),
        (SIDE_DEFAULT, false),
        "a double click opens it at the default"
    );
}

#[test]
fn enter_closes_the_first_pane_to_the_start() {
    let (mut headless, harness) = open();
    focus_side(&mut headless);

    // The first pane closes the same way, at the start.
    headless.press_key(Key::Tab);
    headless.settle();
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(
        (harness.get_stack_actual(), harness.get_stack_collapsed()),
        (0.0, true),
        "Enter closes the first pane: the line at the start"
    );
}

#[test]
fn a_drag_past_half_its_minimum_opens_the_first_pane_and_under_it_closes() {
    let (mut headless, harness) = open();
    // The first pane closed with Enter, as in the test above.
    close_stack(&mut headless);

    let on_stack = |y: f32| (STACK_MID, STACK_TOP + y + LINE / 2.0);
    headless.press(on_stack(0.0).0, on_stack(0.0).1);
    headless.settle();
    headless.sweep(on_stack(0.0), on_stack(STACK_OPEN_AT), DRAG_STEPS);
    headless.settle();
    assert_eq!(
        (harness.get_stack_actual(), harness.get_stack_collapsed()),
        (STACK_MIN, false),
        "dragged past half its minimum, it opens at its minimum"
    );
    headless.sweep(
        on_stack(STACK_OPEN_AT),
        on_stack(STACK_CLOSE_AT),
        DRAG_STEPS,
    );
    headless.settle();
    headless.release(on_stack(STACK_CLOSE_AT).0, on_stack(STACK_CLOSE_AT).1);
    headless.settle();
    assert_eq!(
        (harness.get_stack_actual(), harness.get_stack_collapsed()),
        (0.0, true),
        "under half its minimum it closes"
    );
}

#[test]
fn up_towards_the_closed_first_pane_does_nothing() {
    let (mut headless, harness) = open();
    close_stack(&mut headless);

    headless.press_key(Key::UpArrow);
    headless.settle();
    assert!(
        harness.get_stack_collapsed(),
        "↑ towards the closed pane does nothing"
    );
}

#[test]
fn down_opens_the_closed_first_pane_at_its_minimum() {
    let (mut headless, harness) = open();
    close_stack(&mut headless);

    headless.press_key(Key::DownArrow);
    headless.settle();
    assert_eq!(
        (harness.get_stack_actual(), harness.get_stack_collapsed()),
        (STACK_MIN, false),
        "↓ opens it at its minimum"
    );
}

/// WAI-ARIA's window splitter values it 0–100: Narrator hears «42», not the first pane's 403 logical pixels.
#[test]
fn a_screen_reader_hears_the_first_panes_share_in_percent() {
    let (_headless, harness) = open();
    let splitter = only(&harness, "Resize the table", AccessibleRole::Slider);
    assert_eq!(splitter.accessible_value().as_deref(), Some("42"));
    assert_eq!(
        splitter.accessible_value_minimum(),
        Some(0.0),
        "no minimum for the first pane"
    );
    assert!(
        splitter
            .accessible_value_maximum()
            .is_some_and(|maximum| (maximum - MAX_SHARE * 100.0).abs() < 0.01),
        "its 75 % limit, in percent"
    );
}

/// With the side panel's line focused (Esc then reaches the window, `PointerDrag`), presses the first pane's line at
/// its default place, drags it `DRAG` to the right, checks it followed, and presses Esc with the button still held.
/// Returns the line's place at the press.
fn drag_first_line_and_escape(headless: &mut Headless, harness: &KitSplitterHarness) -> f32 {
    let from = drag_first_line_held(headless, harness);
    headless.press_key(Key::Escape);
    headless.settle();
    from
}

/// With the side panel's line focused, presses the first pane's line at its default place and drags it `DRAG` to the
/// right, the button still held; checks it followed. Returns the line's place at the press.
fn drag_first_line_held(headless: &mut Headless, harness: &KitSplitterHarness) -> f32 {
    focus_side(headless);
    let from = SHARE * WIDTH as f32;
    headless.press(from + LINE / 2.0, MID);
    headless.settle();
    headless.sweep(
        (from + LINE / 2.0, MID),
        (from + DRAG + LINE / 2.0, MID),
        DRAG_STEPS,
    );
    headless.settle();
    assert!(
        near(harness.get_percent_actual(), from + DRAG),
        "the drag moved the line"
    );
    from
}

/// A drag that ended lets go of the window's Esc: the next one goes on to whoever wants it (a dialog closes).
#[test]
fn after_a_drag_ends_esc_goes_on() {
    let (mut headless, harness) = open();
    let from = drag_first_line_held(&mut headless, &harness);
    headless.release(from + DRAG + LINE / 2.0, MID);
    headless.settle();
    headless.press_key(Key::Escape);
    headless.settle();
    assert_eq!(harness.get_escapes(), 1);
}

/// A press after a drag whose release was never heard lets go of the window's Esc too.
#[test]
fn a_press_after_a_lost_release_lets_esc_go_on() {
    let (mut headless, harness) = open();
    let from = drag_first_line_held(&mut headless, &harness);
    headless.press(from + DRAG + LINE / 2.0, MID);
    headless.settle();
    headless.press_key(Key::Escape);
    headless.settle();
    assert_eq!(harness.get_escapes(), 1);
}

/// Windows' own splitters: Esc during a drag puts the line back where the drag took it.
#[test]
fn esc_during_a_drag_puts_the_line_back() {
    let (mut headless, harness) = open();

    let from = drag_first_line_and_escape(&mut headless, &harness);
    assert!(
        near(harness.get_percent_actual(), from),
        "Esc puts the line back: {}",
        harness.get_percent_actual()
    );
    assert!(
        (harness.get_percent_share() - SHARE).abs() < SHARE_EPSILON,
        "and the share the screen keeps"
    );
    assert!(
        near(harness.get_percent_last_resize(), from),
        "the screen hears the line went back"
    );
}

/// The pointer still held after Esc moves nothing, and the release leaves the line where Esc put it.
#[test]
fn after_esc_the_rest_of_the_drag_does_nothing() {
    let (mut headless, harness) = open();
    let from = drag_first_line_and_escape(&mut headless, &harness);

    headless.sweep(
        (from + DRAG + LINE / 2.0, MID),
        (from + DRAG * 2.0 + LINE / 2.0, MID),
        DRAG_STEPS,
    );
    headless.settle();
    headless.release(from + DRAG * 2.0 + LINE / 2.0, MID);
    headless.settle();
    assert!(
        near(harness.get_percent_actual(), from),
        "the line stays where Esc put it: {}",
        harness.get_percent_actual()
    );
}

/// A drag that closed the side panel: Esc opens it again where the drag took it from.
#[test]
fn esc_during_a_drag_that_closed_the_side_panel_opens_it_again() {
    let (mut headless, harness) = open();
    open_side_at_minimum(&mut headless);

    headless.press(SIDE_HIGH + LINE / 2.0, SIDE_MID);
    headless.settle();
    headless.sweep(
        (SIDE_HIGH + LINE / 2.0, SIDE_MID),
        (SIDE_CLOSE_AT + LINE / 2.0, SIDE_MID),
        DRAG_STEPS,
    );
    headless.settle();
    assert!(harness.get_side_collapsed(), "the drag closed it");
    headless.press_key(Key::Escape);
    headless.settle();
    assert_eq!(
        (harness.get_side_actual(), harness.get_side_collapsed()),
        (SIDE_HIGH, false),
        "Esc opens it again at the size it had"
    );
}

/// The pointer leaves the window mid-drag and its release is lost (#244): the drag ends where it is, as a release
/// there would, and the next Esc goes on to whoever wants it instead of putting the line back.
#[test]
fn a_release_lost_outside_the_window_ends_the_drag_where_it_is() {
    let (mut headless, harness) = open();
    let from = drag_first_line_held(&mut headless, &harness);
    headless.leave_window();
    headless.settle();
    headless.press_key(Key::Escape);
    headless.settle();
    assert!(
        near(harness.get_percent_actual(), from + DRAG),
        "the line stays where the drag left it: {}",
        harness.get_percent_actual()
    );
    assert_eq!(harness.get_escapes(), 1, "the Esc went on");
}

/// How far the side panel's line is dragged right after a lost release, inside its limit (`SIDE_HIGH`).
const SIDE_NUDGE: f32 = 20.0;

/// After a drag whose release was lost, a drag of another splitter is the only one Esc puts back: the first one's line
/// stays where its own drag left it.
#[test]
fn after_a_lost_release_esc_puts_back_only_the_next_drag() {
    let (mut headless, harness) = open();
    let from = drag_first_line_held(&mut headless, &harness);
    headless.leave_window();
    headless.settle();

    headless.press(SIDE_DEFAULT + LINE / 2.0, SIDE_MID);
    headless.settle();
    headless.sweep(
        (SIDE_DEFAULT + LINE / 2.0, SIDE_MID),
        (SIDE_DEFAULT + SIDE_NUDGE + LINE / 2.0, SIDE_MID),
        DRAG_STEPS,
    );
    headless.settle();
    assert_eq!(
        harness.get_side_actual(),
        SIDE_DEFAULT + SIDE_NUDGE,
        "the second drag moved its line"
    );
    headless.press_key(Key::Escape);
    headless.settle();
    assert_eq!(
        harness.get_side_actual(),
        SIDE_DEFAULT,
        "Esc puts the second line back"
    );
    assert!(
        near(harness.get_percent_actual(), from + DRAG),
        "and leaves the first where its drag left it: {}",
        harness.get_percent_actual()
    );
}
