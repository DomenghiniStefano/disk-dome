//! Badge, Kbd, Chip and Breadcrumb off screen (`crates/dome-ui/ui/components/badge/badge.slint`,
//! `crates/dome-ui/ui/components/kbd/kbd.slint`, `crates/dome-ui/ui/components/chip/chip.slint`,
//! `crates/dome-ui/ui/components/breadcrumb/breadcrumb.slint`), on their test window `KitTextBitsHarness`: a badge's
//! height and icon, square one-letter key caps and a shortcut's gaps; a filter chip in `control`, `control-hover` under
//! the pointer, that opens with a click, Enter or Space and goes with its `x` (whose ink changes under the pointer and
//! which says its name in a tooltip), Delete or Backspace; a toggle chip that flips by click, Space and Enter and is
//! `accent-soft` when on; a swatch in its category's or age bucket's data colour; a long chip that gives way down to `chip-min-w` and says its text; a path that asks its whole
//! width and no more, goes to a segment by pointer, Tab, Enter and Space, never to where you are (which Tab goes past),
//! shows a segment's tooltip on keyboard focus and puts it away on Esc, folds in the middle or from the start as it narrows, goes
//! through the «…» menu by keyboard, cuts its last name down to `breadcrumb-min-w` and says it in its tooltip. Then a
//! long badge that gives way and says its text, a key name never cut, and a badge on a button that leaves the click to
//! the button.

use std::time::Duration;

use dome_ui_harness::design_system;
use dome_ui_harness::generated::{KitTextBitsHarness, Theme};
use dome_ui_headless::Headless;
use slint::ComponentHandle;
use slint::platform::Key;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// `Size.control-sm` at normal density: a chip and a breadcrumb segment.
const CONTROL_SM: f32 = 24.0;
/// `badge-h` (`crates/dome-ui/ui/components/badge/badge.slint`).
const BADGE: f32 = 16.0;
/// A badge's leading icon adds `icon-sm` (12) and `badge-gap` (2).
const BADGE_ICON_LEAD: f32 = 12.0 + 2.0;
/// `kbd-h`: the caption's 16 px line (`Type.line`) and two 1 px edges (`crates/dome-ui/ui/components/kbd/kbd.slint`); a
/// one-letter key is as wide.
const KEY: f32 = 16.0 + 2.0 * 1.0;
/// `kbd-gap` between the caps of a shortcut.
const KEY_GAP: f32 = 4.0;
/// The `x` adds `label-gap` (6), its 16 px hit area and the inset that centres it on the chip's end
/// ((24 − 16) / 2 = 4), in place of the right `chip-pad-x` (8).
const REMOVE_LEAD: f32 = 6.0 + 16.0 + 4.0 - 8.0;
/// The `x`'s centre from the chip's right edge: the inset and half the hit area.
const REMOVE_CENTRE: f32 = 4.0 + 8.0;
/// A swatch adds `chip-swatch` (8) and `label-gap` (6).
const SWATCH_LEAD: f32 = 8.0 + 6.0;
/// Six segments: the whole path at the window's width, folded at a narrower one, and the last name alone and cut.
const SEGMENTS: i32 = 6;
const NARROW: f32 = 220.0;
const TINY: f32 = 60.0;
/// `chip-min-w` and `breadcrumb-min-w`: how far a long chip and a path's last segment give way.
const CHIP_MIN_W: f32 = 48.0;
const BREADCRUMB_MIN_W: f32 = 48.0;
/// Inside a chip's `chip-pad-x` (8), left of its text: the fill alone.
const CHIP_FILL_X: f32 = 3.0;
/// Half the `x`'s 12 px icon, and a point of its 16 px hit area off the icon's strokes.
const X_HALF: f32 = 6.0;
const X_CORNER: f32 = 7.0;
/// A path's segment ends `breadcrumb-pad-x` (4) after its text: a point inside the last one's padding.
const LAST_END: f32 = 2.0;
/// With the fold from the start, the «…» (`control-sm`, 24) comes first, then the last segment's 12 px separator and
/// its `breadcrumb-pad-x` (4): a point inside its name.
const START_LAST_X: f32 = 24.0 + 12.0 + 4.0 + 4.0;
/// Past `Motion.fast` (90 ms), a fill's fade.
const AFTER_FAST: Duration = Duration::from_millis(200);
/// Past `Motion.tooltip-delay` (500 ms), with a margin for a busy CI machine.
const AFTER_DELAY: Duration = Duration::from_millis(700);
/// Longer than `Motion.base` (140 ms), the menu's fade.
const FADE: Duration = Duration::from_millis(250);
/// Past a closed menu's exit fade (`Motion.fast`, 90 ms), with a margin: its popup is gone and a choice made in it has
/// arrived.
const MENU_FADE: Duration = Duration::from_millis(150);

/// Two turns of the loop: a timer or a change handler is seen in the next one.
fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}

fn rgb(colour: slint::Color) -> [u8; 4] {
    [colour.red(), colour.green(), colour.blue(), colour.alpha()]
}

/// `colour` laid over `ground` by its alpha, channel by channel.
fn over(colour: slint::Color, ground: [u8; 4]) -> [u8; 4] {
    let alpha = f32::from(colour.alpha()) / 255.0;
    let mix = |top: u8, under: u8| {
        (f32::from(top) * alpha + f32::from(under) * (1.0 - alpha)).round() as u8
    };
    [
        mix(colour.red(), ground[0]),
        mix(colour.green(), ground[1]),
        mix(colour.blue(), ground[2]),
        0xff,
    ]
}

/// How many pixels of the window are `raised`: a tooltip's bubble adds some.
fn raised_pixels(headless: &Headless, raised: [u8; 4]) -> usize {
    let (width, height) = headless.size();
    (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .filter(|&(x, y)| headless.pixel(x, y) == raised)
        .count()
}

/// The strongest ink in a square around `(x, y)`: the largest channel distance from the square's corner, its fill.
fn ink_peak(headless: &Headless, x: f32, y: f32) -> u8 {
    let fill = headless.pixel((x + X_CORNER) as usize, (y - X_CORNER) as usize);
    let half = X_HALF as i32;
    (-half..=half)
        .flat_map(|dy| (-half..=half).map(move |dx| (dx, dy)))
        .map(|(dx, dy)| {
            let pixel = headless.pixel((x as i32 + dx) as usize, (y as i32 + dy) as usize);
            (0..3)
                .map(|c| pixel[c].abs_diff(fill[c]))
                .max()
                .unwrap_or(0)
        })
        .max()
        .unwrap_or(0)
}

/// The middle of a chip's swatch from the chip's start: `chip-pad-x` (8) and half the 8 px `chip-swatch`.
const SWATCH_MIDDLE: f32 = 8.0 + 4.0;
/// `Data.colour(video, base)` and `Data.age(y1)` (`crates/dome-ui/ui/tokens/data.slint`).
const VIDEO_BASE: [u8; 4] = [0xd9, 0x70, 0x4f, 0xff];
const AGE_Y1: [u8; 4] = [0x8e, 0x64, 0x45, 0xff];

/// A chip given a category or an age bucket draws that one's data colour in its swatch.
#[test]
fn a_chips_swatch_is_its_categorys_or_its_ages_colour() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitTextBitsHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);
    let middle = (harness.get_chips_y() + CONTROL_SM / 2.0) as usize;
    assert_eq!(
        headless.pixel((harness.get_swatch_x() + SWATCH_MIDDLE) as usize, middle),
        VIDEO_BASE,
        "a `category` swatch: the category's base colour"
    );
    assert_eq!(
        headless.pixel((harness.get_age_x() + SWATCH_MIDDLE) as usize, middle),
        AGE_Y1,
        "an `age` swatch: the bucket's colour"
    );
}

/// One test: the headless platform is installed once per thread.
#[test]
fn badge_kbd_chip_and_breadcrumb() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitTextBitsHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);
    let theme = harness.global::<Theme>();
    let raised = rgb(theme.get_raised());
    let (width, height) = headless.size();
    let ground = headless.pixel(width - 2, height - 2);

    // Badge: its height, and a leading icon.
    assert_eq!(
        harness.get_badge_height(),
        BADGE,
        "a badge is `badge-h` tall"
    );
    assert_eq!(
        harness.get_badge_icon_width() - harness.get_badge_width(),
        BADGE_ICON_LEAD,
        "a badge's icon"
    );

    // Kbd: one letter is square, a long name widens the cap, a shortcut's caps sit `kbd-gap` apart.
    assert_eq!(
        (harness.get_key_width(), harness.get_key_height()),
        (KEY, KEY),
        "a one-letter key cap is square"
    );
    assert!(
        harness.get_long_key_width() > KEY,
        "a long key name widens its cap"
    );
    assert_eq!(
        harness.get_group_width(),
        harness.get_ctrl_width() + harness.get_shift_width() + KEY + 2.0 * KEY_GAP,
        "a shortcut's caps"
    );

    // Chip: the `x` and the swatch, then what each part does.
    assert_eq!(
        harness.get_filter_height(),
        CONTROL_SM,
        "a chip is `control-sm` tall"
    );
    assert_eq!(
        harness.get_filter_width() - harness.get_toggle_width(),
        REMOVE_LEAD,
        "a filter chip's `x`; a toggle chip has none"
    );
    assert_eq!(
        harness.get_swatch_width() - harness.get_toggle_width(),
        SWATCH_LEAD,
        "a toggle chip's swatch"
    );
    let chip_y = harness.get_chips_y() + CONTROL_SM / 2.0;
    let fill_x = harness.get_filter_x() + CHIP_FILL_X;
    assert_eq!(
        headless.pixel(fill_x as usize, chip_y as usize),
        rgb(theme.get_control()),
        "a chip is filled with `control`"
    );
    let x_centre = harness.get_filter_x() + harness.get_filter_width() - REMOVE_CENTRE;
    let calm_ink = ink_peak(&headless, x_centre, chip_y);
    headless.hover(fill_x, chip_y);
    settle(&mut headless);
    headless.wait(AFTER_FAST);
    assert_eq!(
        headless.pixel(fill_x as usize, chip_y as usize),
        rgb(theme.get_control_hover()),
        "`control-hover` under the pointer"
    );
    let calm_tooltips = raised_pixels(&headless, raised);
    headless.hover(x_centre, chip_y);
    settle(&mut headless);
    headless.wait(AFTER_FAST);
    assert!(
        ink_peak(&headless, x_centre, chip_y) > calm_ink,
        "the `x`'s ink grows stronger under the pointer"
    );
    headless.wait(AFTER_DELAY);
    settle(&mut headless);
    assert!(
        raised_pixels(&headless, raised) > calm_tooltips,
        "the `x` says its name in a tooltip"
    );
    headless.click(harness.get_filter_x() + 4.0, chip_y);
    settle(&mut headless);
    assert_eq!(harness.get_clicks(), 1, "a click on a filter chip opens it");
    headless.click(
        harness.get_filter_x() + harness.get_filter_width() - REMOVE_CENTRE,
        chip_y,
    );
    settle(&mut headless);
    assert_eq!(harness.get_removals(), 1, "the `x` removes the chip");
    assert_eq!(harness.get_clicks(), 1, "the `x` does not open the filter");
    // The click gave the chip the focus; the `x` did not take it.
    headless.press_key(Key::Delete);
    settle(&mut headless);
    assert_eq!(harness.get_removals(), 2, "Delete removes a focused chip");
    headless.press_key(Key::Backspace);
    settle(&mut headless);
    assert_eq!(
        harness.get_removals(),
        3,
        "Backspace removes a focused chip"
    );
    headless.press_key(Key::Return);
    settle(&mut headless);
    assert_eq!(harness.get_clicks(), 2, "Enter opens a focused filter chip");
    headless.press_key(Key::Space);
    settle(&mut headless);
    assert_eq!(harness.get_clicks(), 3, "Space opens a focused filter chip");

    headless.click(harness.get_toggle_x() + 4.0, chip_y);
    settle(&mut headless);
    assert!(
        harness.get_toggle_checked(),
        "a click turns a toggle chip on"
    );
    assert!(
        harness.get_last_toggled(),
        "`toggled` carries the new state"
    );
    headless.wait(AFTER_FAST);
    let on = headless.pixel(
        (harness.get_toggle_x() + CHIP_FILL_X) as usize,
        chip_y as usize,
    );
    let soft = over(theme.get_accent_soft(), ground);
    assert!(
        on.iter()
            .zip(soft.iter())
            .all(|(got, want)| got.abs_diff(*want) <= 2),
        "an on toggle chip is filled with `accent-soft` ({on:?} against {soft:?})"
    );
    headless.press_key(Key::Space);
    settle(&mut headless);
    assert!(!harness.get_toggle_checked(), "Space turns it off");
    headless.press_key(Key::Return);
    settle(&mut headless);
    assert!(harness.get_toggle_checked(), "Enter turns it on");
    headless.press_key(Key::Delete);
    settle(&mut headless);
    assert_eq!(harness.get_flips(), 3, "every flip says `toggled` once");
    assert_eq!(harness.get_removals(), 3, "a toggle chip is not removable");

    // A long chip gives way to its box, cuts its text and says it whole in the tooltip.
    assert_eq!(
        harness.get_long_width(),
        harness.get_narrow_box(),
        "a long chip gives way to its box"
    );
    assert!(harness.get_long_cut(), "its text is cut");
    headless.hover(4.0, harness.get_long_y() + CONTROL_SM / 2.0);
    settle(&mut headless);
    headless.wait(AFTER_DELAY);
    settle(&mut headless);
    assert!(
        harness.get_long_tooltip(),
        "a cut chip says its text in the tooltip"
    );
    assert_eq!(
        harness.get_tiny_chip_width(),
        CHIP_MIN_W,
        "a long chip gives way down to `chip-min-w`, and no further"
    );

    // Breadcrumb: the whole path fits the window's width.
    assert_eq!(
        harness.get_crumb_height(),
        CONTROL_SM,
        "a breadcrumb is `control-sm` tall"
    );
    assert_eq!(harness.get_middle_first(), 0, "the whole path shows");
    assert!(!harness.get_middle_collapsed(), "nothing is folded");
    assert!(!harness.get_start_collapsed(), "nothing is folded");

    // In a wider row the path asks for its whole width and no more.
    assert_eq!(harness.get_free_first(), 0, "the whole path shows");
    let free_width = harness.get_free_width();
    assert!(
        free_width < WIDTH as f32,
        "it never asks for more than the whole path ({free_width})"
    );
    // A click goes to a segment; Tab reaches the next one, whose tooltip shows on keyboard focus and Esc puts away;
    // Enter and Space go there; where you are is not a button.
    let free_y = harness.get_free_y() + CONTROL_SM / 2.0;
    headless.click(4.0, free_y);
    settle(&mut headless);
    assert_eq!((harness.get_free_index(), harness.get_free_count()), (0, 1));
    // The segment's hover fill settled first: `state-hover` over the dark `bg` blends to `raised`, so a fill mid-fade
    // would change the count.
    headless.wait(AFTER_FAST);
    settle(&mut headless);
    let calm = raised_pixels(&headless, raised);
    headless.press_key(Key::Tab);
    settle(&mut headless);
    headless.wait(AFTER_DELAY);
    settle(&mut headless);
    assert!(
        raised_pixels(&headless, raised) > calm,
        "a segment's tooltip shows on keyboard focus"
    );
    headless.press_key(Key::Escape);
    settle(&mut headless);
    headless.wait(FADE);
    settle(&mut headless);
    assert_eq!(
        raised_pixels(&headless, raised),
        calm,
        "Esc puts the tooltip away"
    );
    headless.press_key(Key::Return);
    settle(&mut headless);
    assert_eq!(
        (harness.get_free_index(), harness.get_free_count()),
        (1, 2),
        "Tab goes through the segments, Enter goes"
    );
    headless.press_key(Key::Space);
    settle(&mut headless);
    assert_eq!(
        (harness.get_free_index(), harness.get_free_count()),
        (1, 3),
        "Space goes"
    );
    // Tab on to the second-to-last segment, then once more: the focus is past the path, on the next control (the
    // filter chip), not on the last segment.
    for _ in 2..SEGMENTS - 1 {
        headless.press_key(Key::Tab);
        settle(&mut headless);
    }
    headless.press_key(Key::Return);
    settle(&mut headless);
    assert_eq!(
        (harness.get_free_index(), harness.get_free_count()),
        (SEGMENTS - 2, 4),
        "Tab reaches the segment before the last"
    );
    let chip_clicks = harness.get_clicks();
    headless.press_key(Key::Tab);
    settle(&mut headless);
    headless.press_key(Key::Return);
    settle(&mut headless);
    assert_eq!(
        harness.get_clicks(),
        chip_clicks + 1,
        "where you are, the last segment, is not a Tab stop"
    );
    headless.click(free_width - LAST_END, free_y);
    settle(&mut headless);
    assert_eq!(
        harness.get_free_count(),
        4,
        "where you are, the last segment, is not a button"
    );

    // Narrower, it folds: in the middle after the first segment, or from the start; the last one stays.
    harness.set_crumb_width(NARROW);
    settle(&mut headless);
    let first = harness.get_middle_first();
    assert!(harness.get_middle_collapsed(), "a narrow path folds");
    assert!(
        (2..SEGMENTS).contains(&first),
        "the middle folds after the first segment, the last stays: {first}"
    );
    assert!(harness.get_start_collapsed(), "a narrow path folds");
    assert!(
        (1..SEGMENTS).contains(&harness.get_start_first()),
        "the start folds, the last stays"
    );
    assert!(
        harness.get_start_first() <= first,
        "without the first segment, as many or more of the last fit"
    );
    assert!(!harness.get_middle_last_cut(), "the last name fits");

    // A click on the first segment goes there.
    headless.click(4.0, CONTROL_SM / 2.0);
    settle(&mut headless);
    assert_eq!(
        (harness.get_crumb_index(), harness.get_crumb_count()),
        (0, 1),
        "a click on a segment goes there"
    );

    // The keyboard reaches the «…» after the first segment; ↓ opens its menu on the first folded segment, the
    // second of the path, and Enter goes there.
    headless.press_key(Key::Tab);
    settle(&mut headless);
    headless.press_key(Key::DownArrow);
    settle(&mut headless);
    headless.wait(FADE);
    settle(&mut headless);
    headless.press_key(Key::Return);
    headless.wait(MENU_FADE);
    assert_eq!(
        (harness.get_crumb_index(), harness.get_crumb_count()),
        (1, 2),
        "the «…» menu goes to a folded segment"
    );

    // Tiny: only the last segment stays after the fold, and its name is cut.
    harness.set_crumb_width(TINY);
    settle(&mut headless);
    assert_eq!(
        harness.get_middle_first(),
        SEGMENTS - 1,
        "only the last segment stays"
    );
    assert!(harness.get_middle_last_cut(), "the last name is cut");
    assert_eq!(harness.get_start_first(), SEGMENTS - 1);
    // A click on the free path takes the focus and the keyboard mode from the «…», whose tooltip would show.
    headless.click(4.0, free_y);
    settle(&mut headless);
    headless.wait(AFTER_DELAY);
    let calm = raised_pixels(&headless, raised);
    headless.hover(START_LAST_X, harness.get_start_y() + CONTROL_SM / 2.0);
    settle(&mut headless);
    headless.wait(AFTER_DELAY);
    settle(&mut headless);
    assert!(
        raised_pixels(&headless, raised) > calm,
        "the cut last name is said whole in its tooltip"
    );
    // Alone and long in a box too narrow for anything: it gives way down to `breadcrumb-min-w`, its name cut.
    assert_eq!(
        harness.get_lone_width(),
        BREADCRUMB_MIN_W,
        "the last segment gives way down to `breadcrumb-min-w`"
    );
    assert!(harness.get_lone_cut(), "and its name is cut");

    // A long badge gives way to its box and says its whole text in the tooltip.
    assert_eq!(
        harness.get_badge_long_width(),
        harness.get_narrow_box(),
        "a long badge gives way to its box"
    );
    headless.hover(4.0, harness.get_badge_long_y() + BADGE / 2.0);
    settle(&mut headless);
    headless.wait(AFTER_DELAY);
    settle(&mut headless);
    assert!(
        harness.get_badge_long_tooltip(),
        "a cut badge says its text in the tooltip"
    );

    // A key name is never cut: in a box narrower than any cap, the cap keeps its name's width.
    assert_eq!(
        harness.get_tiny_key_width(),
        harness.get_long_key_width(),
        "a key name is never cut"
    );

    // A badge with nothing to say takes no click: a click on it reaches the button under it.
    headless.click(
        harness.get_over_x() + harness.get_over_width() / 2.0,
        harness.get_over_y() + harness.get_over_height() / 2.0,
    );
    settle(&mut headless);
    assert_eq!(
        harness.get_button_clicks(),
        1,
        "a click on the badge reaches the button"
    );
}
