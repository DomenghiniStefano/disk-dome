//! The SegmentedControl off screen (`crates/dome-ui/ui/components/segmented-control/segmented-control.slint`), on its
//! test window `KitSegmentedHarness`: the arrow keys (↑ ↓ as ← →), Home and End skip a disabled segment and go round
//! the ends; each control is one Tab stop; a click on a disabled segment chooses nothing and resting on it says why; a
//! segment's shortcut shows in its tooltip; icon-only segments are square and say their text in the tooltip, at once on
//! keyboard focus, and Esc puts it away. Long labels in a narrow box give way and say their full text in the tooltip;
//! the control hugs its segments, or fills its layout's width split equally; `small` and `normal` take the controls'
//! heights. The Kit forces a hover or a press on the segment after the chosen one.

use std::time::Duration;

use dome_ui_harness::design_system;
use dome_ui_harness::generated::KitSegmentedHarness;
use dome_ui_headless::Headless;
use slint::ComponentHandle;
use slint::platform::Key;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// `Size.segment-inset`: the frame around the segments.
const INSET: f32 = 2.0;
/// An icon-only segment is square: `Size.control` (28 at normal density) less the inset above and below.
const ICON_SEGMENT: f32 = 28.0 - 2.0 * INSET;
/// Past `Motion.tooltip-delay` (500 ms), with a margin for a busy CI machine.
const AFTER_DELAY: Duration = Duration::from_millis(700);

/// Inside a segment, off its centred label: a pixel of the segment's own fill.
const FILL_PROBE: f32 = 8.0;

/// The centre of an icon-only segment, from the control's top.
fn icon_segment(index: u8) -> f32 {
    INSET + ICON_SEGMENT * f32::from(index) + ICON_SEGMENT / 2.0
}

/// Two turns of the loop: a timer or a change handler is seen in the next one.
fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}

/// `ControlLook.height` at normal density: `small` `control-sm`, the default `normal` `control`.
const SMALL_HEIGHT: f32 = 24.0;
const NORMAL_HEIGHT: f32 = 28.0;

#[test]
fn both_sizes_take_the_controls_heights() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitSegmentedHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);

    assert_eq!(
        harness.get_text_height(),
        NORMAL_HEIGHT,
        "`normal` is `control` tall"
    );
    assert_eq!(
        harness.get_small_height(),
        SMALL_HEIGHT,
        "`small` is `control-sm` tall"
    );
}

#[test]
fn segmented_widths_keyboard_pointer_and_tooltips() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitSegmentedHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);

    // Widths: long labels give way to their box; hugging stays narrower than the panel; filling takes it all.
    assert_eq!(
        harness.get_long_width(),
        harness.get_narrow_box(),
        "long labels give way to their box"
    );
    assert!(
        harness.get_hug_width() < harness.get_panel(),
        "a hugging control keeps its own width"
    );
    assert_eq!(
        harness.get_fill_width(),
        harness.get_panel(),
        "a filling control takes its layout's width"
    );
    // Filling, the two segments are equal: the chosen first one's fill ends at the middle.
    let half = (harness.get_panel() - 2.0 * INSET) / 2.0;
    let y = harness.get_fill_y() + INSET + 2.0;
    let pixel = |x: f32| headless.pixel(x as usize, y as usize);
    let chosen = pixel(INSET + FILL_PROBE);
    assert_eq!(
        pixel(INSET + half - 2.0),
        chosen,
        "the first segment reaches the middle"
    );
    assert_ne!(pixel(INSET + half + 2.0), chosen, "and stops there");

    // A cut label says its full text in the tooltip.
    headless.hover(INSET + FILL_PROBE, harness.get_long_y() + INSET + 4.0);
    settle(&mut headless);
    headless.advance(AFTER_DELAY);
    settle(&mut headless);
    assert_eq!(
        harness.get_long_tooltip(),
        0,
        "a cut label says its full text"
    );

    // A whole label with a shortcut says the shortcut (Tree, the last text segment): with neither it would say
    // nothing.
    headless.hover(
        harness.get_text_width() - INSET - FILL_PROBE,
        harness.get_text_y() + INSET + 4.0,
    );
    settle(&mut headless);
    headless.advance(AFTER_DELAY);
    settle(&mut headless);
    assert_eq!(
        harness.get_text_tooltip(),
        3,
        "a segment's shortcut shows in its tooltip"
    );

    // The keyboard on the text segments: Table, Both (disabled), Map, Tree.
    headless.click(INSET + 4.0, harness.get_text_y() + INSET + 4.0);
    assert_eq!(harness.get_text_current_index(), 0);
    headless.press_key(Key::RightArrow);
    assert_eq!(
        harness.get_text_current_index(),
        2,
        "→ skips the disabled segment"
    );
    headless.press_key(Key::LeftArrow);
    assert_eq!(harness.get_text_current_index(), 0, "← skips it too");
    headless.press_key(Key::LeftArrow);
    assert_eq!(
        harness.get_text_current_index(),
        3,
        "← on the first goes round"
    );
    headless.press_key(Key::RightArrow);
    assert_eq!(
        harness.get_text_current_index(),
        0,
        "→ on the last goes round"
    );
    headless.press_key(Key::End);
    assert_eq!(harness.get_text_current_index(), 3);
    headless.press_key(Key::Home);
    assert_eq!(harness.get_text_current_index(), 0);

    // Icon-only segments are square: three of them in the frame.
    assert_eq!(
        harness.get_icons_width(),
        3.0 * ICON_SEGMENT + 2.0 * INSET,
        "icon-only segments are square"
    );

    // A click on the disabled icon segment chooses nothing.
    let icons_y = harness.get_icons_y() + INSET + 4.0;
    headless.click(icon_segment(1), icons_y);
    settle(&mut headless);
    assert_eq!(harness.get_icons_current_index(), 0);
    assert_eq!(harness.get_icons_selections(), 0);

    // Resting on a disabled segment says why: «Both» is not icon-only and its label is whole, so only its `tooltip`
    // can make one show.
    headless.hover(
        harness.get_text_both_x() + FILL_PROBE,
        harness.get_text_y() + INSET + 4.0,
    );
    settle(&mut headless);
    headless.advance(AFTER_DELAY);
    settle(&mut headless);
    assert_eq!(harness.get_text_tooltip(), 1, "a disabled segment says why");

    // Resting on an icon-only segment shows its text.
    headless.hover(icon_segment(2), icons_y);
    settle(&mut headless);
    headless.advance(AFTER_DELAY);
    settle(&mut headless);
    assert_eq!(
        harness.get_icons_tooltip(),
        2,
        "an icon-only segment says its text"
    );

    // From the keyboard, the chosen segment's tooltip shows at once; Esc puts it away.
    headless.hover(icon_segment(0), harness.get_icons_y() + 200.0);
    headless.click(icon_segment(0), icons_y);
    headless.hover(icon_segment(0), harness.get_icons_y() + 200.0);
    settle(&mut headless);
    headless.press_key(Key::RightArrow);
    settle(&mut headless);
    assert_eq!(
        harness.get_icons_current_index(),
        2,
        "→ skips the disabled segment"
    );
    assert_eq!(harness.get_icons_selections(), 1);
    assert_eq!(
        harness.get_icons_tooltip(),
        2,
        "keyboard focus shows the tooltip"
    );
    headless.press_key(Key::Escape);
    settle(&mut headless);
    assert_eq!(harness.get_icons_tooltip(), -1, "Esc puts it away");

    // One Tab stop per control: Shift+Tab goes back to the text segments, whose arrows then answer; ↑ and ↓ choose as
    // ← and →.
    headless.press_key_with(Key::Shift, Key::Tab);
    headless.press_key(Key::RightArrow);
    assert_eq!(
        harness.get_text_current_index(),
        2,
        "Shift+Tab reaches the control before: one Tab stop each"
    );
    headless.press_key(Key::UpArrow);
    assert_eq!(
        harness.get_text_current_index(),
        0,
        "↑ chooses the previous segment"
    );
    headless.press_key(Key::DownArrow);
    assert_eq!(
        harness.get_text_current_index(),
        2,
        "↓ chooses the next segment"
    );
}

#[test]
fn the_kit_forces_the_segment_after_the_chosen_one() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitSegmentedHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);

    // Three equal segments filling the panel, the first chosen, the Kit's hover forced: it shows on the second only.
    let third = (harness.get_panel() - 2.0 * INSET) / 3.0;
    let y = harness.get_forced_y() + INSET + 2.0;
    let pixel = |index: f32| {
        let x = harness.get_forced_x() + INSET + third * index + FILL_PROBE;
        headless.pixel(x as usize, y as usize)
    };
    assert_ne!(
        pixel(1.0),
        pixel(2.0),
        "the forced hover is on the segment after the chosen one"
    );
}
