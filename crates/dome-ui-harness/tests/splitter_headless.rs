//! The Splitter's sizes in percent off screen (`crates/dome-ui/ui/components/splitter/`), on its test window
//! `KitSplitterHarness`: a splitter across the window whose first pane keeps its share of the window as the window is
//! resized, step by step, without a `resized`; dragged, it keeps its new share; a double click and Enter put it back at
//! the default, 42 % of the window at that size; and End reaches a limit in percent, which follows the window too.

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
