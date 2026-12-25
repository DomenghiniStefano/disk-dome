//! The ToolBar's vertical bars off screen (`crates/dome-ui/ui/components/tool-bar/`), on its test window
//! `KitToolBarHarness`: a vertical bar `toolbar` wide whose icon-only items stack from `panel-pad`, centred on its
//! width, `tool-gap` apart, with a separator lying across it; shorter, its last items fold into «⋯» (a separator never
//! ending the column), whose menu opens beside the bar and chooses a folded item.

use std::time::Duration;

use dome_ui_harness::design_system;
use dome_ui_harness::generated::KitToolBarHarness;
use dome_ui_headless::Headless;
use slint::ComponentHandle;
use slint::platform::Key;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;

/// `toolbar`: a vertical bar's width (`docs/slint.md` › Sizes and density).
const TOOLBAR: f32 = 36.0;
/// `panel-pad`, `tool-gap`, `group-gap`.
const PAD: f32 = 8.0;
const GAP: f32 = 4.0;
const GROUP: f32 = 8.0;
/// An icon-only button or toggle is a square `control` (28).
const CONTROL: f32 = 28.0;
/// The line of a separator (`border-hairline`) and its length across the bar (`toolbar-separator-h`).
const LINE: f32 = 1.0;
const SEPARATOR_LENGTH: f32 = 16.0;
/// The items' middles down the bar: Up, Panel (`tool-gap` after it), the separator (`group-gap` and the line), Filters
/// (no gap after a separator), Export.
const UP_Y: f32 = PAD + CONTROL / 2.0;
const PANEL_Y: f32 = PAD + CONTROL + GAP + CONTROL / 2.0;
const SEPARATOR_Y: f32 = PAD + 2.0 * CONTROL + GAP + GROUP / 2.0;
const FILTERS_Y: f32 = PAD + 2.0 * CONTROL + GAP + GROUP + LINE + CONTROL / 2.0;
const MIDDLE_X: f32 = TOOLBAR / 2.0;
/// 120 tall: 104 for the items; two (60) with the «⋯» (4 + 28) fit, and three would end on the separator.
const SHORT: f32 = 120.0;
/// The «⋯» after Up and Panel: `tool-gap` after them.
const MORE_Y: f32 = PAD + 2.0 * CONTROL + GAP + GAP + CONTROL / 2.0;
/// Probes for the «⋯» menu: beside the bar it covers this point; under the bar it covers nothing.
const BESIDE: (f32, f32) = (TOOLBAR + 40.0, MORE_Y + 20.0);
const UNDER: (f32, f32) = (MIDDLE_X, SHORT + 40.0);
/// Longer than `Motion.base` (140 ms), the menu's fade.
const FADE: Duration = Duration::from_millis(250);
/// Past a closed menu's exit fade (`Motion.fast`, 90 ms), with a margin.
const MENU_FADE: Duration = Duration::from_millis(150);
/// The dark theme's `line`.
const LINE_COLOUR: [u8; 4] = [0x28, 0x2a, 0x2d, 0xff];

/// Two turns of the loop: a timer or a change handler is seen in the next one.
fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}

#[test]
fn a_vertical_bar_stacks_and_folds() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitToolBarHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);

    // `toolbar` wide; at the window's height every item shows.
    assert_eq!(
        harness.get_column_width(),
        TOOLBAR,
        "a vertical bar is `toolbar` wide"
    );
    assert_eq!(harness.get_column_shown(), 5, "every item shows");
    assert!(!harness.get_column_overflowing(), "no «⋯»");

    // The items stack from `panel-pad`, centred on the bar's width: a click on each middle reaches it.
    headless.click(MIDDLE_X, UP_Y);
    settle(&mut headless);
    assert_eq!(harness.get_last_id().as_str(), "up", "Up is first");
    headless.click(MIDDLE_X, PANEL_Y);
    settle(&mut headless);
    assert_eq!(
        (harness.get_last_id().as_str(), harness.get_last_checked()),
        ("panel", true),
        "the toggle is `tool-gap` under it"
    );
    headless.click(MIDDLE_X, FILTERS_Y);
    settle(&mut headless);
    assert_eq!(
        harness.get_last_id().as_str(),
        "filters",
        "Filters right after the separator"
    );

    // The separator lies across the bar: a 16 × 1 `line` centred on its width, `group-gap` / 2 after Panel.
    headless.hover(WIDTH as f32 / 2.0, HEIGHT as f32 / 2.0);
    settle(&mut headless);
    let row = SEPARATOR_Y as usize;
    let lines: Vec<usize> = (0..TOOLBAR as usize)
        .filter(|&x| headless.pixel(x, row) == LINE_COLOUR)
        .collect();
    let left = ((TOOLBAR - SEPARATOR_LENGTH) / 2.0) as usize;
    assert_eq!(
        lines,
        (left..left + SEPARATOR_LENGTH as usize).collect::<Vec<_>>(),
        "the separator's line across the bar"
    );
    assert!(
        (0..TOOLBAR as usize).all(|x| headless.pixel(x, row - 1) != LINE_COLOUR
            && headless.pixel(x, row + 1) != LINE_COLOUR),
        "1 px tall"
    );

    // Shorter, the last items fold; the separator does not end the column.
    harness.set_column_height(SHORT);
    settle(&mut headless);
    assert_eq!(
        harness.get_column_shown(),
        2,
        "Up and Panel show, the rest fold"
    );
    assert!(harness.get_column_overflowing(), "the «⋯» shows");

    // The «⋯» opens its menu beside the bar, not under it; ↓ and Enter choose the first folded item.
    let before = (
        headless.pixel(BESIDE.0 as usize, BESIDE.1 as usize),
        headless.pixel(UNDER.0 as usize, UNDER.1 as usize),
    );
    headless.click(MIDDLE_X, MORE_Y);
    settle(&mut headless);
    headless.wait(FADE);
    settle(&mut headless);
    let open = (
        headless.pixel(BESIDE.0 as usize, BESIDE.1 as usize),
        headless.pixel(UNDER.0 as usize, UNDER.1 as usize),
    );
    assert!(
        open.0 != before.0 && open.1 == before.1,
        "a vertical bar's menu opens beside it"
    );
    let activations = harness.get_activations();
    headless.press_key(Key::DownArrow);
    settle(&mut headless);
    headless.press_key(Key::Return);
    headless.wait(MENU_FADE);
    assert_eq!(
        (harness.get_last_id().as_str(), harness.get_activations()),
        ("filters", activations + 1),
        "a folded item is chosen from the «⋯» menu"
    );
}
