//! The Splitter's sizes in percent and its panes that close, off screen (`crates/dome-ui/ui/components/splitter/`), on
//! its test window `KitSplitterHarness`: a splitter across the window whose first pane keeps its share of the window as
//! the window is resized, step by step, without a `resized`; dragged, it keeps its new share; a double click and Enter
//! put it back at the default, 42 % of the window at that size; and End reaches a limit in percent, which follows the
//! window too. A side panel that Enter closes and opens again at the size it had, that the screen closes without a
//! `resized`, that a drag closes under half its minimum and opens back past it, where an arrow towards the closed
//! pane does nothing and the other one opens it at its minimum, and a double click at the default; and a first pane
//! that closes the same way at the other end.

use dome_ui_harness::design_system;
use dome_ui_harness::generated::KitSplitterHarness;
use dome_ui_headless::Headless;
use slint::ComponentHandle;
use slint::platform::Key;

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
/// Layout lengths are floats, and a share times a width is not a whole pixel.
const EPSILON: f32 = 0.5;
/// A share read back from a length divided by the total.
const SHARE_EPSILON: f32 = 0.001;

/// Two turns of the loop: a timer or a change handler is seen in the next one.
fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}

fn near(actual: f32, expected: f32) -> bool {
    (actual - expected).abs() <= EPSILON
}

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
        settle(headless);
        assert!(
            near(harness.get_percent_actual(), share * width as f32),
            "at {width} the first pane keeps {share} of the window: {}",
            harness.get_percent_actual()
        );
    }
}

#[test]
fn percent_sizes_follow_the_window() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitSplitterHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);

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

    // A drag gives it a new share, which `resized` reports as a length.
    let narrow = NARROWER[NARROWER.len() - 1] as f32;
    let from = SHARE * narrow;
    headless.press(from + LINE / 2.0, MID);
    settle(&mut headless);
    headless.sweep(
        (from + LINE / 2.0, MID),
        (from + DRAG + LINE / 2.0, MID),
        DRAG_STEPS,
    );
    settle(&mut headless);
    headless.release(from + DRAG + LINE / 2.0, MID);
    settle(&mut headless);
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

    // The window widens back: the new share follows it.
    resize_through(&mut headless, &harness, &WIDER, dragged);

    // A double click on the line puts it back at the default, 42 % of the window at this size.
    let at = harness.get_percent_actual();
    headless.double_click(at + INSIDE_HIT, MID);
    settle(&mut headless);
    assert!(
        near(harness.get_percent_actual(), SHARE * WIDTH as f32),
        "a double click: back to 42 %"
    );

    // The keyboard: End reaches the limit in percent, which follows the window; Enter puts it back at 42 % of the
    // window at its new size.
    headless.press_key(Key::Tab);
    settle(&mut headless);
    headless.press_key(Key::End);
    settle(&mut headless);
    assert!(
        near(harness.get_percent_actual(), MAX_SHARE * WIDTH as f32),
        "End: 75 % of the window"
    );
    resize_through(&mut headless, &harness, &NARROWER, MAX_SHARE);
    headless.press_key(Key::Return);
    settle(&mut headless);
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
    settle(headless);
    let mut at = from;
    for &(to, line, closed) in legs {
        headless.sweep(
            (at + LINE / 2.0, SIDE_MID),
            (to + LINE / 2.0, SIDE_MID),
            DRAG_STEPS,
        );
        settle(headless);
        assert_eq!(
            (harness.get_side_actual(), harness.get_side_collapsed()),
            (line, closed),
            "dragged to {to}"
        );
        at = to;
    }
    headless.release(at + LINE / 2.0, SIDE_MID);
    settle(headless);
}

#[test]
fn collapsible_panes_close_and_open() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitSplitterHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);

    assert_eq!(
        (harness.get_side_total(), harness.get_side_actual()),
        (SIDE_TOTAL, SIDE_DEFAULT),
        "the side panel at `side-panel`"
    );
    let side_y = harness.get_side_y();
    assert_eq!(side_y + 60.0, SIDE_MID, "the side splitter's middle");

    // Enter on the focused line closes the side panel, and opens it again at the size it had.
    headless.press_key(Key::Tab);
    headless.press_key(Key::Tab);
    settle(&mut headless);
    headless.press_key(Key::Return);
    settle(&mut headless);
    assert_eq!(
        (harness.get_side_actual(), harness.get_side_collapsed()),
        (SIDE_CLOSED, true),
        "Enter closes the side panel"
    );
    assert_eq!(harness.get_side_resizes(), 1, "closing says `resized`");
    headless.press_key(Key::Return);
    settle(&mut headless);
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
    settle(&mut headless);
    headless.press_key(Key::Return);
    settle(&mut headless);
    headless.press_key(Key::Return);
    settle(&mut headless);
    assert_eq!(
        (harness.get_side_actual(), harness.get_side_collapsed()),
        (SIDE_DEFAULT - STEP, false),
        "closed and opened, it is back at the size it had"
    );

    // Closed, the arrow towards the closed panel does nothing; the other one opens it at its minimum.
    headless.press_key(Key::Return);
    settle(&mut headless);
    let resizes = harness.get_side_resizes();
    headless.press_key(Key::RightArrow);
    settle(&mut headless);
    assert_eq!(
        (
            harness.get_side_actual(),
            harness.get_side_collapsed(),
            harness.get_side_resizes()
        ),
        (SIDE_CLOSED, true, resizes),
        "→ towards the closed panel does nothing"
    );
    headless.press_key(Key::LeftArrow);
    settle(&mut headless);
    assert_eq!(
        (harness.get_side_actual(), harness.get_side_collapsed()),
        (SIDE_HIGH, false),
        "← opens it at its minimum"
    );

    // The screen closes and opens it (a toolbar button) without `resized`.
    let resizes = harness.get_side_resizes();
    harness.set_side_collapsed(true);
    settle(&mut headless);
    assert_eq!(
        harness.get_side_actual(),
        SIDE_CLOSED,
        "the screen closes it"
    );
    harness.set_side_collapsed(false);
    settle(&mut headless);
    assert_eq!(
        (harness.get_side_actual(), harness.get_side_resizes()),
        (SIDE_HIGH, resizes),
        "and opens it, without `resized`"
    );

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

    // A double click on the closed line opens it at the default.
    headless.double_click(SIDE_CLOSED - LEFT_IN_HIT, SIDE_MID);
    settle(&mut headless);
    assert_eq!(
        (harness.get_side_actual(), harness.get_side_collapsed()),
        (SIDE_DEFAULT, false),
        "a double click opens it at the default"
    );

    // The first pane closes the same way, at the start: Enter, then a drag past half its minimum and back under it.
    headless.press_key(Key::Tab);
    settle(&mut headless);
    headless.press_key(Key::Return);
    settle(&mut headless);
    assert_eq!(
        (harness.get_stack_actual(), harness.get_stack_collapsed()),
        (0.0, true),
        "Enter closes the first pane: the line at the start"
    );
    let on_stack = |y: f32| (STACK_MID, STACK_TOP + y + LINE / 2.0);
    headless.press(on_stack(0.0).0, on_stack(0.0).1);
    settle(&mut headless);
    headless.sweep(on_stack(0.0), on_stack(STACK_OPEN_AT), DRAG_STEPS);
    settle(&mut headless);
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
    settle(&mut headless);
    headless.release(on_stack(STACK_CLOSE_AT).0, on_stack(STACK_CLOSE_AT).1);
    settle(&mut headless);
    assert_eq!(
        (harness.get_stack_actual(), harness.get_stack_collapsed()),
        (0.0, true),
        "under half its minimum it closes"
    );
    headless.press_key(Key::UpArrow);
    settle(&mut headless);
    assert!(
        harness.get_stack_collapsed(),
        "↑ towards the closed pane does nothing"
    );
    headless.press_key(Key::DownArrow);
    settle(&mut headless);
    assert_eq!(
        (harness.get_stack_actual(), harness.get_stack_collapsed()),
        (STACK_MIN, false),
        "↓ opens it at its minimum"
    );
}
