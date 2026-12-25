//! The Button off screen (`crates/dome-ui/ui/components/button/button.slint`), on its test window `KitButtonHarness`:
//! the minimum width, a label too long for its box (cut, with its full text in the tooltip) and never below the
//! minimum, the full width with the content in its centre, the leading and the trailing icon, the square icon-only
//! button, Enter and Space, a button out of the Tab order that a click does not focus, one drawn as focused for the
//! control that keeps the focus, and a link that hugs its word.

use std::time::Duration;

use dome_ui_harness::design_system;
use dome_ui_harness::generated::KitButtonHarness;
use dome_ui_headless::Headless;
use slint::ComponentHandle;
use slint::platform::Key;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// `Size.button-min-w`.
const MIN_WIDTH: f32 = 64.0;
/// The trailing icon adds the icon (16 at normal density), `label-gap` (6), and takes the 2 px the padding loses on
/// the side with an icon (`button-pad-x` 10 → `button-pad-x-icon` 8).
const ICON_END: f32 = 16.0 + 6.0 - 2.0;
/// A link's two sides are `button-pad-x-link` (4) where a button's are `button-pad-x` (10).
const LINK_PAD_LOSS: f32 = 2.0 * (10.0 - 4.0);
/// `Size.control` at normal density: an icon-only button is that square.
const CONTROL: f32 = 28.0;
/// `Size.control-hero` and `Size.button-hero-min-w`: the hero button's height and its minimum width.
const HERO_HEIGHT: f32 = 40.0;
const HERO_MIN_WIDTH: f32 = 160.0;
/// How far the centred content's middle may sit from the button's: a glyph's side bearings.
const CENTRE_TOLERANCE: f32 = 2.0;
/// Longer than `Motion.tooltip-delay`, 500 ms, with a margin.
const TOOLTIP_WAIT: Duration = Duration::from_millis(700);

/// Two turns of the loop: a change handler is seen in the next one.
fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}

/// One test: the headless platform is installed once per thread.
#[test]
fn button_widths_and_overflow() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitButtonHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.frame();

    assert_eq!(
        harness.get_short_width(),
        MIN_WIDTH,
        "a short label keeps the minimum width"
    );
    assert_eq!(
        harness.get_long_width(),
        harness.get_narrow_box(),
        "a long label gives way to its box"
    );
    assert_eq!(
        harness.get_fill_width(),
        harness.get_fill_box(),
        "a full-width button takes its layout's width"
    );
    assert_eq!(
        harness.get_end_width() - harness.get_plain_width(),
        ICON_END,
        "the trailing icon"
    );
    assert_eq!(
        harness.get_lead_width() - harness.get_plain_width(),
        ICON_END,
        "the leading icon"
    );
    assert_eq!(
        (harness.get_square_width(), harness.get_square_height()),
        (CONTROL, CONTROL),
        "an icon-only button is square"
    );
    assert_eq!(
        harness.get_tiny_width(),
        MIN_WIDTH,
        "short of room, a button with text gives way down to the minimum, not below"
    );

    // Wider than its content, the content stays together in the centre: its ink's middle is the button's.
    let (fill_x, fill_y) = (harness.get_fill_x(), harness.get_fill_y());
    let rows = (fill_y + 4.0) as usize..(fill_y + CONTROL - 4.0) as usize;
    let ground = headless.pixel(fill_x as usize + 2, (fill_y + CONTROL / 2.0) as usize);
    let (first, last) = headless
        .ink_columns(
            fill_x as usize..(fill_x + harness.get_fill_box()) as usize,
            rows,
            ground,
        )
        .expect("the label is drawn");
    let middle = (first + last) as f32 / 2.0;
    assert!(
        (middle - (fill_x + harness.get_fill_box() / 2.0)).abs() <= CENTRE_TOLERANCE,
        "the content sits in the centre, its middle at {middle}"
    );

    // The cut label's full text is in the tooltip.
    let y = harness.get_long_y() + 4.0;
    headless.hover(10.0, y);
    headless.frame();
    headless.advance(TOOLTIP_WAIT);
    headless.frame();
    headless.frame();
    assert!(
        harness.get_long_tooltip(),
        "a cut label says its full text in the tooltip"
    );

    // The hero button: taller than a `large` one, and a short label still gets its minimum width.
    assert_eq!(
        harness.get_hero_height(),
        HERO_HEIGHT,
        "the hero button is 40 px tall"
    );
    assert!(
        harness.get_hero_width() >= HERO_MIN_WIDTH,
        "a short hero label keeps the hero minimum width, got {}",
        harness.get_hero_width()
    );

    // An icon-only button with no tooltip of its own says its accessible label, after the delay.
    headless.hover(
        harness.get_square_x() + CONTROL / 2.0,
        harness.get_square_y() + CONTROL / 2.0,
    );
    headless.frame();
    headless.advance(TOOLTIP_WAIT);
    headless.frame();
    headless.frame();
    assert!(
        harness.get_square_tooltip(),
        "an icon-only button says its accessible label as tooltip"
    );
    headless.hover(0.0, HEIGHT as f32 - 1.0);
    settle(&mut headless);

    // Keyboard: Tab skips the button that is out of the Tab order and reaches the next; Enter and Space activate it.
    headless.press_key(Key::Tab);
    settle(&mut headless);
    assert!(
        !harness.get_skip_focused(),
        "Tab skips a button that is not focusable"
    );
    assert!(harness.get_short_focused(), "Tab reaches the next button");
    headless.press_key(Key::Return);
    settle(&mut headless);
    assert_eq!(harness.get_short_clicks(), 1, "Enter activates it");
    headless.press_key(Key::Space);
    settle(&mut headless);
    assert_eq!(harness.get_short_clicks(), 2, "Space activates it");

    // A click on the button out of the Tab order runs it and takes no focus.
    headless.click(10.0, CONTROL / 2.0);
    settle(&mut headless);
    assert_eq!(harness.get_skip_clicks(), 1, "a click runs it");
    assert!(!harness.get_skip_focused(), "a click takes no focus");

    // Its control keeps the focus and has its keys on it: drawn as the keyboard's, its tooltip shows at once.
    harness.set_hold(true);
    settle(&mut headless);
    assert!(
        harness.get_held_tooltip(),
        "focused by its control, it says its tooltip at once"
    );
}

/// A link hugs its word: `button-pad-x-link` (4) each side instead of `button-pad-x` (10), and no minimum width.
#[test]
fn a_link_hugs_its_word() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitButtonHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.frame();

    assert_eq!(
        harness.get_plain_width() - harness.get_link_width(),
        LINK_PAD_LOSS,
        "a link's padding is tighter than a button's, the same label"
    );
    assert!(
        harness.get_short_link_width() < MIN_WIDTH,
        "a short link is narrower than a button's minimum, got {}",
        harness.get_short_link_width()
    );
}
