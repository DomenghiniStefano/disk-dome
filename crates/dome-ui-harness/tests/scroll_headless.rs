//! The ScrollBar off screen (`crates/dome-ui/ui/components/scroll-bar/scroll-bar.slint`), on its test window
//! `KitScrollHarness`: the arrows step and stop at the ends, and held repeat after `repeat-delay`, every
//! `repeat-interval`; a press on the track pages towards the pointer and, held, repeats until the thumb reaches it;
//! Shift+click and `jump` put the thumb under the pointer, ready to drag in the same press; the thumb drags; the wheel
//! over a bar scrolls along its axis; a change from the screen is not reported as the user's. By pixels: an `auto` bar
//! shows at rest, its thumb `scroll-thumb` thick and coloured, after the room of its hidden arrows, and widens to
//! `scroll-thumb-hover` under the pointer and while held, without moving; the track shows under the pointer and while
//! held; a disabled bar is faded and does nothing; a very long content keeps the thumb at `thumb-min`; the default bar
//! hides at rest, shows when the content moves or the pointer is over it, and fades only after its delay; `on-hover`
//! arrows appear under the pointer; after the pointer leaves, or a drag ends off the bar, the whole hovered look (wide
//! thumb, its colour, track, `on-hover` arrows) waits the delay, restarted by leaving again as by the content moving
//! again; an `auto` bar over content that fits is not drawn; an `always` bar over content that fits shows its track and
//! arrows and no thumb.

use std::time::Duration;

use dome_ui_harness::design_system;
use dome_ui_harness::generated::KitScrollHarness;
use dome_ui_headless::Headless;
use dome_ui_headless::waits::PAST_BASE;
use slint::ComponentHandle;
use slint::platform::Key;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;

// The harness's geometry, from the tokens it is built with (normal density).
/// `space-48`: the bars' first column and row.
const MARGIN: f32 = 48.0;
/// The lower row: `space-48` × 6.
const LOWER: f32 = 288.0;
/// A vertical bar's length, `dialog-sm` / 2; its content is five times as long.
const LENGTH: f32 = 200.0;
/// The horizontal bar's length, `dialog-sm` × 3 / 4; its content is three times as long.
const WIDE: f32 = 300.0;
/// `scrollbar`: the bar's thickness, and the side of each arrow's square.
const BAR: f32 = 10.0;
/// `scroll-step`: one `row`.
const STEP: f32 = 22.0;

// The bar with arrows (`crates/dome-ui/ui/components/scroll-bar/scroll-bar.slint`): its track is the length less two
// arrows, its thumb the track × visible / content.
const TRACK: f32 = LENGTH - 2.0 * BAR;
const THUMB: f32 = TRACK * LENGTH / (LENGTH * 5.0);
const TRAVEL: f32 = TRACK - THUMB;
const RANGE: f32 = LENGTH * 4.0;

/// Past `repeat-delay` (400 ms) and enough `repeat-interval`s (50 ms) for any page to reach the pointer.
const HOLD: Duration = Duration::from_millis(1500);
/// The default bar's `hide-delay` in the harness: three times `scrollbar-linger` (1000 ms).
const REST_HIDE_DELAY: Duration = Duration::from_millis(3000);
/// Past the default bar's delay and the fade.
const AFTER_LINGER: Duration = Duration::from_millis(3600);
/// A thumb drag as the real pointer sends it: a move every 6 px.
const DRAG_STEPS: u32 = 6;
/// A held arrow: still one step short of `repeat-delay` (400 ms); at 625 ms it has repeated at 400, 450, 500, 550 and
/// 600 (`repeat-interval`, 50 ms), six steps in all.
const SHORT_OF_REPEAT: Duration = Duration::from_millis(350);
const TO_FIVE_REPEATS: Duration = Duration::from_millis(275);
/// Short of the default bar's `hide-delay` (3000 ms) after it showed.
const SHORT_OF_LINGER: Duration = Duration::from_millis(2000);
/// The other bars keep `hide-delay` at `scrollbar-linger` (1000 ms): half of it, then past it and the fade.
const SHORT_OF_TOKEN_LINGER: Duration = Duration::from_millis(500);
const AFTER_TOKEN_LINGER: Duration = Duration::from_millis(1600);
/// `scroll-thumb` and `scroll-thumb-hover`: the thumb's thickness at rest and widened.
const THUMB_REST: usize = 6;
const THUMB_HOVER: usize = 8;
/// `scroll-thumb-min`: the shortest thumb.
const THUMB_MIN: f32 = 24.0;
/// The dark theme's `scroll-thumb` (`#e8eaec3d`) and `scroll-thumb-hover` (`#e8eaec66`): one ink at two alphas.
const THUMB_INK: [u8; 3] = [0xe8, 0xea, 0xec];
const THUMB_ALPHA: u8 = 0x3d;
const THUMB_HOVER_ALPHA: u8 = 0x66;
/// The on-hover bar's thumb at offset 0: after its (hidden) arrow's room, `scrollbar`, and 180 × 200 / 1000 = 36 long.
const HOVER_THUMB_START: f32 = BAR;
const HOVER_THUMB_END: f32 = BAR + 36.0;
/// The on-hover bar's left edge and its centre column.
const HOVER_X: f32 = MARGIN * 2.0;
const HOVER_CENTRE: usize = (HOVER_X + BAR / 2.0) as usize;
/// The middle row of its thumb at offset 0.
const HOVER_THUMB_ROW: f32 = LOWER + (HOVER_THUMB_START + HOVER_THUMB_END) / 2.0;

/// Lets `time` pass by the clock (`Headless::wait`), then lets what it started be seen.
fn wait(headless: &mut Headless, time: Duration) {
    headless.wait(time);
    headless.settle();
}

/// `ink` at `alpha` over `ground`, as the renderer blends it, within a rounding step or two.
fn blended(pixel: [u8; 4], ground: [u8; 4], ink: [u8; 3], alpha: u8) -> bool {
    let a = f32::from(alpha) / 255.0;
    (0..3).all(|channel| {
        let expected =
            f32::from(ground[channel]) + (f32::from(ink[channel]) - f32::from(ground[channel])) * a;
        (f32::from(pixel[channel]) - expected).abs() <= 2.0
    })
}

/// How many columns across a vertical bar at `x` are not the ground, along the row `y`.
fn lit_across(headless: &Headless, x: f32, y: f32, ground: [u8; 4]) -> usize {
    (0..BAR as usize)
        .filter(|column| headless.pixel(x as usize + column, y as usize) != ground)
        .count()
}

/// The window's point at `along` from the top of the bar with arrows, on its centre line.
fn on_arrows_bar(along: f32) -> (f32, f32) {
    (MARGIN + BAR / 2.0, MARGIN + along)
}

/// The offset that puts the thumb's start at `at` along the track (past the first arrow).
fn offset_for_thumb_at(at: f32) -> f32 {
    -RANGE * (at - BAR) / TRAVEL
}

fn open() -> (Headless, KitScrollHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitScrollHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

/// Takes the pointer off every bar.
fn leave(headless: &mut Headless) {
    headless.hover(MARGIN / 2.0, (HEIGHT - 10) as f32);
}

/// The window's ground, away from every bar, with the pointer there and every bar at rest.
fn rested_ground(headless: &mut Headless) -> [u8; 4] {
    leave(headless);
    wait(headless, AFTER_LINGER);
    headless.pixel(MARGIN as usize / 2, HEIGHT as usize - 10)
}

/// Whether the on-hover bar's thumb (`auto`) starts and ends where it should, two rows on each side of both ends.
fn thumb_ends(headless: &Headless, ground: [u8; 4]) -> (bool, bool, bool, bool) {
    (
        headless.pixel(HOVER_CENTRE, (LOWER + HOVER_THUMB_START - 2.0) as usize) == ground,
        headless.pixel(HOVER_CENTRE, (LOWER + HOVER_THUMB_START + 2.0) as usize) != ground,
        headless.pixel(HOVER_CENTRE, (LOWER + HOVER_THUMB_END - 2.0) as usize) != ground,
        headless.pixel(HOVER_CENTRE, (LOWER + HOVER_THUMB_END + 2.0) as usize) == ground,
    )
}

/// The on-hover bar's thumb, at its middle row.
fn hover_thumb(headless: &Headless) -> [u8; 4] {
    headless.pixel(HOVER_CENTRE, HOVER_THUMB_ROW as usize)
}

/// The on-hover bar's down arrow.
fn hover_arrow(headless: &Headless) -> [u8; 4] {
    headless.pixel(
        (HOVER_X + BAR / 2.0) as usize,
        (LOWER + LENGTH - BAR / 2.0) as usize,
    )
}

/// The default bar, on a row its thumb covers.
fn rest(headless: &Headless) -> [u8; 4] {
    headless.pixel((MARGIN + BAR / 2.0) as usize, LOWER as usize + 30)
}

/// The default bar's look: how thick its thumb is, and whether it is `scroll-thumb-hover`.
fn rest_thumb(headless: &Headless, ground: [u8; 4]) -> (usize, bool) {
    (
        lit_across(headless, MARGIN, LOWER + 30.0, ground),
        blended(rest(headless), ground, THUMB_INK, THUMB_HOVER_ALPHA),
    )
}

/// The default bar as its content's move left it: 50 px down, faded again.
fn move_rest_bar_and_let_it_fade(headless: &mut Headless, harness: &KitScrollHarness) {
    harness.set_rest_value(-50.0);
    wait(headless, AFTER_LINGER);
}

/// The track of the bar with arrows, clear of its thumb at offset 0.
fn track_spot(headless: &Headless) -> [u8; 4] {
    headless.pixel(MARGIN as usize + 1, (MARGIN + 150.0) as usize)
}

/// Where the thumb of the bar with arrows is grabbed at offset 0: its centre.
const GRIP: (f32, f32) = (MARGIN + BAR / 2.0, MARGIN + 28.0);
/// Off that bar, level with the grip.
const AWAY: (f32, f32) = (MARGIN + BAR * 4.0, GRIP.1);

/// Grabs the thumb of the bar with arrows and, still held, takes the pointer off the bar.
fn hold_the_thumb_off_the_bar(headless: &mut Headless) {
    headless.hover(MARGIN + BAR / 2.0, MARGIN + 150.0);
    wait(headless, PAST_BASE);
    headless.sweep((MARGIN + BAR / 2.0, MARGIN + 150.0), GRIP, DRAG_STEPS);
    headless.press(GRIP.0, GRIP.1);
    headless.settle();
    headless.sweep(GRIP, AWAY, DRAG_STEPS);
    wait(headless, PAST_BASE);
}

#[test]
fn the_harness_is_built_from_the_geometry_the_numbers_use() {
    let (_headless, harness) = open();

    assert_eq!(harness.get_margin(), MARGIN);
    assert_eq!(harness.get_lower(), LOWER);
    assert_eq!(harness.get_vertical_length(), LENGTH);
    assert_eq!(harness.get_horizontal_length(), WIDE);
    assert_eq!(harness.get_thickness(), BAR);
    assert_eq!(harness.get_step(), STEP);
    assert_eq!(
        harness.get_rest_hide_delay(),
        REST_HIDE_DELAY.as_millis() as i64
    );
}

#[test]
fn an_arrow_steps_and_stops_at_the_start() {
    let (mut headless, harness) = open();

    let (x, y) = on_arrows_bar(LENGTH - BAR / 2.0);
    headless.click(x, y);
    headless.settle();
    assert_eq!(harness.get_arrows_value(), -STEP, "the down arrow steps");
    let (x, y) = on_arrows_bar(BAR / 2.0);
    headless.click(x, y);
    headless.click(x, y);
    headless.settle();
    assert_eq!(
        harness.get_arrows_value(),
        0.0,
        "the up arrow stops at the start"
    );
}

#[test]
fn a_click_on_the_track_pages_towards_the_pointer() {
    let (mut headless, harness) = open();

    // Below the thumb: one visible length.
    let (x, y) = on_arrows_bar(150.0);
    headless.click(x, y);
    headless.settle();
    assert_eq!(
        harness.get_arrows_value(),
        -LENGTH,
        "a click on the track pages"
    );
}

/// From 0, pages end with the thumb at 46–82, 82–118, then 118–154, which covers 120.
#[test]
fn a_held_press_on_the_track_pages_until_the_thumb_reaches_the_pointer() {
    let (mut headless, harness) = open();

    let (x, y) = on_arrows_bar(120.0);
    headless.press(x, y);
    headless.settle();
    assert_eq!(
        harness.get_arrows_value(),
        -LENGTH,
        "a press pages once at once"
    );
    wait(&mut headless, HOLD);
    assert_eq!(
        harness.get_arrows_value(),
        -3.0 * LENGTH,
        "held, it pages until the thumb reaches the pointer, then stops"
    );
    headless.release(x, y);
    headless.settle();
}

#[test]
fn a_held_arrow_repeats_after_repeat_delay_every_repeat_interval() {
    let (mut headless, harness) = open();

    let (x, y) = on_arrows_bar(LENGTH - BAR / 2.0);
    headless.press(x, y);
    headless.settle();
    headless.wait(SHORT_OF_REPEAT);
    assert_eq!(
        harness.get_arrows_value(),
        -STEP,
        "a held arrow waits `repeat-delay` before it repeats"
    );
    headless.wait(TO_FIVE_REPEATS);
    assert_eq!(
        harness.get_arrows_value(),
        -6.0 * STEP,
        "then it steps every `repeat-interval`"
    );
    headless.release(x, y);
    headless.settle();
}

#[test]
fn shift_click_puts_the_thumb_under_the_pointer() {
    let (mut headless, harness) = open();

    // The thumb's centre comes under the pointer.
    let (x, y) = on_arrows_bar(100.0);
    headless.click_with(Key::Shift, x, y);
    headless.settle();
    let jumped = offset_for_thumb_at(100.0 - THUMB / 2.0);
    assert_eq!(
        harness.get_arrows_value(),
        jumped,
        "Shift+click centres the thumb there"
    );
}

#[test]
fn the_thumb_drags_with_the_pointer() {
    let (mut headless, harness) = open();
    // The thumb's centre at 100, put there by a Shift+click.
    let grabbed = on_arrows_bar(100.0);
    headless.click_with(Key::Shift, grabbed.0, grabbed.1);
    headless.settle();

    // Grabbed at its centre and moved 36 px down, its centre follows the pointer there.
    let (x, y) = on_arrows_bar(100.0 + 36.0);
    headless.drag(grabbed, (x, y), DRAG_STEPS);
    headless.settle();
    assert_eq!(
        harness.get_arrows_value(),
        offset_for_thumb_at(136.0 - THUMB / 2.0),
        "the thumb follows the pointer"
    );
}

#[test]
fn the_wheel_over_a_bar_scrolls_the_content() {
    let (mut headless, harness) = open();

    let (x, y) = on_arrows_bar(136.0);
    let before = harness.get_arrows_value();
    headless.wheel(x, y, -50.0);
    headless.settle();
    assert_eq!(
        harness.get_arrows_value(),
        before - 50.0,
        "the wheel over the bar scrolls"
    );
}

#[test]
fn a_change_from_the_screen_is_not_reported_as_the_users() {
    let (mut headless, harness) = open();
    // A move of the user's, so `scrolled` has something to count.
    let (x, y) = on_arrows_bar(136.0);
    headless.wheel(x, y, -50.0);
    headless.settle();

    let reported = harness.get_arrows_scrolled();
    assert!(reported > 0, "the user's moves were reported");
    harness.set_arrows_value(0.0);
    headless.settle();
    assert_eq!(
        harness.get_arrows_scrolled(),
        reported,
        "a screen's change is not reported"
    );
}

/// `track-click: jump`: a click at 250 of 300 brings the 100 px thumb's centre there, its end at the track's end.
#[test]
fn a_horizontal_bar_jumps_to_a_click_on_its_track() {
    let (mut headless, harness) = open();

    headless.click(MARGIN * 2.0 + 250.0, MARGIN + BAR / 2.0);
    headless.settle();
    assert_eq!(
        harness.get_wide_value(),
        -2.0 * WIDE,
        "the horizontal bar jumps to the end"
    );
}

#[test]
fn a_plain_vertical_wheel_scrolls_a_horizontal_bar() {
    let (mut headless, harness) = open();
    // At the end, by a jump, so there is room to scroll back.
    headless.click(MARGIN * 2.0 + 250.0, MARGIN + BAR / 2.0);
    headless.settle();

    headless.wheel(MARGIN * 2.0 + 150.0, MARGIN + BAR / 2.0, 60.0);
    headless.settle();
    assert_eq!(
        harness.get_wide_value(),
        -2.0 * WIDE + 60.0,
        "the wheel scrolls a horizontal bar"
    );
}

/// `jump` leaves the thumb grabbed by its centre: a press at 150 brings the thumb to 100–200 (half its 200 px travel);
/// 50 px further, without letting go, it is three quarters of the way.
#[test]
fn a_jumped_thumb_drags_on_in_the_same_press() {
    let (mut headless, harness) = open();

    let wide_y = MARGIN + BAR / 2.0;
    headless.press(MARGIN * 2.0 + 150.0, wide_y);
    headless.settle();
    assert_eq!(harness.get_wide_value(), -WIDE, "the press jumps half way");
    headless.sweep(
        (MARGIN * 2.0 + 150.0, wide_y),
        (MARGIN * 2.0 + 200.0, wide_y),
        DRAG_STEPS,
    );
    headless.release(MARGIN * 2.0 + 200.0, wide_y);
    headless.settle();
    assert_eq!(
        harness.get_wide_value(),
        -1.5 * WIDE,
        "the jumped thumb drags on in the same press"
    );
}

#[test]
fn a_disabled_bar_takes_no_click() {
    let (mut headless, harness) = open();

    headless.click(MARGIN * 3.0 + BAR / 2.0, LOWER + 150.0);
    headless.settle();
    assert_eq!(
        harness.get_disabled_value(),
        0.0,
        "a disabled bar does nothing"
    );
}

/// While its content overflows: a thumb `scroll-thumb` thick in `scroll-thumb`, starting after the room its hidden
/// arrow keeps.
#[test]
fn an_auto_bar_shows_its_thin_thumb_at_rest() {
    let (mut headless, _harness) = open();
    let ground = rested_ground(&mut headless);

    assert_eq!(
        lit_across(&headless, HOVER_X, HOVER_THUMB_ROW, ground),
        THUMB_REST,
        "an `auto` bar shows at rest, its thumb `scroll-thumb` thick"
    );
    let thumb_at_rest = hover_thumb(&headless);
    assert!(
        blended(thumb_at_rest, ground, THUMB_INK, THUMB_ALPHA),
        "the thumb at rest is `scroll-thumb`: {thumb_at_rest:?}"
    );
    assert_eq!(
        thumb_ends(&headless, ground),
        (true, true, true, true),
        "the hidden arrows keep their room: the thumb starts after it"
    );
}

#[test]
fn a_disabled_bar_is_faded() {
    let (mut headless, _harness) = open();
    let ground = rested_ground(&mut headless);
    let thumb_at_rest = hover_thumb(&headless);

    // Its thumb lies between the ground and an enabled one's.
    let faded = headless.pixel((MARGIN * 3.0 + BAR / 2.0) as usize, (LOWER + 20.0) as usize);
    assert!(
        faded != ground
            && faded != thumb_at_rest
            && (0..3).all(|channel| faded[channel] >= ground[channel]
                && faded[channel] <= thumb_at_rest[channel]),
        "a disabled bar is faded: {faded:?} between {ground:?} and {thumb_at_rest:?}"
    );
}

/// Over a content a hundred times as long the thumb would be 2 px.
#[test]
fn a_very_long_content_keeps_the_thumb_at_thumb_min() {
    let (mut headless, _harness) = open();
    let ground = rested_ground(&mut headless);

    let long_centre = (MARGIN * 5.0 + BAR / 2.0) as usize;
    let long_thumb = (0..LENGTH as usize)
        .filter(|along| headless.pixel(long_centre, LOWER as usize + along) != ground)
        .count() as f32;
    assert!(
        (long_thumb - THUMB_MIN).abs() <= 1.0,
        "the thumb is never shorter than `thumb-min`: {long_thumb}"
    );
}

/// It fades its `hide-delay` after the content moved, not before. Its thumb is 40 px (200 × 200 / 1000); 50 px down
/// a 800 px range it starts at 10.
#[test]
fn the_default_bar_shows_when_the_content_moves_and_fades_after_its_delay() {
    let (mut headless, harness) = open();
    let ground = rested_ground(&mut headless);

    assert_eq!(rest(&headless), ground, "the default bar is hidden at rest");
    harness.set_rest_value(-50.0);
    wait(&mut headless, PAST_BASE);
    assert_ne!(rest(&headless), ground, "it shows when the content moves");
    wait(&mut headless, SHORT_OF_LINGER);
    assert_ne!(rest(&headless), ground, "it stays until `hide-delay`");
    wait(&mut headless, AFTER_LINGER);
    assert_eq!(rest(&headless), ground, "and fades after the delay");
}

/// Content that moves again while the bar shows starts the wait afresh, past the first one's end.
#[test]
fn content_moving_again_restarts_the_default_bars_wait() {
    let (mut headless, harness) = open();
    let ground = rested_ground(&mut headless);

    harness.set_rest_value(-60.0);
    wait(&mut headless, SHORT_OF_LINGER);
    harness.set_rest_value(-50.0);
    wait(&mut headless, SHORT_OF_LINGER);
    assert_ne!(rest(&headless), ground, "moving again restarts the wait");
}

#[test]
fn the_default_bar_shows_under_the_pointer() {
    let (mut headless, harness) = open();
    let ground = rested_ground(&mut headless);
    move_rest_bar_and_let_it_fade(&mut headless, &harness);

    headless.hover(MARGIN + BAR / 2.0, LOWER + LENGTH / 2.0);
    wait(&mut headless, PAST_BASE);
    assert_ne!(
        rest(&headless),
        ground,
        "it shows while the pointer is over it"
    );
}

#[test]
fn the_default_bar_keeps_its_hovered_look_for_its_delay_after_the_pointer_leaves() {
    let (mut headless, harness) = open();
    let ground = rested_ground(&mut headless);
    move_rest_bar_and_let_it_fade(&mut headless, &harness);
    headless.hover(MARGIN + BAR / 2.0, LOWER + LENGTH / 2.0);
    wait(&mut headless, PAST_BASE);

    // It waits `hide-delay` again, its thumb still as under the pointer.
    leave(&mut headless);
    wait(&mut headless, SHORT_OF_LINGER);
    assert_eq!(
        rest_thumb(&headless, ground),
        (THUMB_HOVER, true),
        "it stays `hide-delay` after the pointer leaves, wide and `scroll-thumb-hover`"
    );
}

/// The pointer back changes nothing; leaving again starts the wait afresh, past the first one's end.
#[test]
fn leaving_the_default_bar_again_restarts_its_wait() {
    let (mut headless, harness) = open();
    let ground = rested_ground(&mut headless);
    move_rest_bar_and_let_it_fade(&mut headless, &harness);
    // A first visit: onto the bar, then away, short of the delay.
    headless.hover(MARGIN + BAR / 2.0, LOWER + LENGTH / 2.0);
    wait(&mut headless, PAST_BASE);
    leave(&mut headless);
    wait(&mut headless, SHORT_OF_LINGER);

    headless.hover(MARGIN + BAR / 2.0, LOWER + LENGTH / 2.0);
    wait(&mut headless, PAST_BASE);
    assert_eq!(
        rest_thumb(&headless, ground),
        (THUMB_HOVER, true),
        "back over it"
    );
    leave(&mut headless);
    wait(&mut headless, SHORT_OF_LINGER);
    assert_eq!(
        rest_thumb(&headless, ground),
        (THUMB_HOVER, true),
        "leaving again restarts the wait"
    );
    wait(&mut headless, AFTER_LINGER);
    assert_eq!(rest(&headless), ground, "then it fades");
}

#[test]
fn on_hover_arrows_appear_under_the_pointer() {
    let (mut headless, _harness) = open();
    let ground = rested_ground(&mut headless);

    assert_eq!(
        hover_arrow(&headless),
        ground,
        "on-hover arrows hide at rest"
    );
    headless.hover(HOVER_X + BAR / 2.0, LOWER + LENGTH / 2.0);
    wait(&mut headless, PAST_BASE);
    assert_ne!(
        hover_arrow(&headless),
        ground,
        "and appear under the pointer"
    );
}

#[test]
fn the_thumb_widens_under_the_pointer_without_moving() {
    let (mut headless, _harness) = open();
    let ground = rested_ground(&mut headless);

    headless.hover(HOVER_X + BAR / 2.0, LOWER + LENGTH / 2.0);
    wait(&mut headless, PAST_BASE);
    assert_eq!(
        lit_across(&headless, HOVER_X, HOVER_THUMB_ROW, ground),
        THUMB_HOVER,
        "under the pointer the thumb is `scroll-thumb-hover` thick"
    );
    let thumb_hovered = hover_thumb(&headless);
    assert!(
        blended(thumb_hovered, ground, THUMB_INK, THUMB_HOVER_ALPHA),
        "the hovered thumb is `scroll-thumb-hover`: {thumb_hovered:?}"
    );
    assert_eq!(
        thumb_ends(&headless, ground),
        (true, true, true, true),
        "the thumb does not move when the arrows appear"
    );
}

/// The whole hover look waits `hide-delay`, then goes: arrows, thumb width and colour.
#[test]
fn the_hovered_look_waits_hide_delay_after_the_pointer_leaves() {
    let (mut headless, _harness) = open();
    let ground = rested_ground(&mut headless);
    headless.hover(HOVER_X + BAR / 2.0, LOWER + LENGTH / 2.0);
    wait(&mut headless, PAST_BASE);

    leave(&mut headless);
    wait(&mut headless, SHORT_OF_TOKEN_LINGER);
    assert_ne!(hover_arrow(&headless), ground, "lingering, the arrows stay");
    assert_eq!(
        lit_across(&headless, HOVER_X, HOVER_THUMB_ROW, ground),
        THUMB_HOVER,
        "lingering, the thumb stays wide"
    );
    let thumb_lingering = hover_thumb(&headless);
    assert!(
        blended(thumb_lingering, ground, THUMB_INK, THUMB_HOVER_ALPHA),
        "and `scroll-thumb-hover`: {thumb_lingering:?}"
    );
    wait(&mut headless, AFTER_TOKEN_LINGER);
    assert_eq!(hover_arrow(&headless), ground, "then the arrows go");
    assert_eq!(
        lit_across(&headless, HOVER_X, HOVER_THUMB_ROW, ground),
        THUMB_REST,
        "the thumb thins"
    );
    let thumb_left = hover_thumb(&headless);
    assert!(
        blended(thumb_left, ground, THUMB_INK, THUMB_ALPHA),
        "and is `scroll-thumb` again: {thumb_left:?}"
    );
}

#[test]
fn the_track_shows_under_the_pointer() {
    let (mut headless, _harness) = open();
    let ground = rested_ground(&mut headless);

    assert_eq!(track_spot(&headless), ground, "no track at rest");
    headless.hover(MARGIN + BAR / 2.0, MARGIN + 150.0);
    wait(&mut headless, PAST_BASE);
    assert_ne!(
        track_spot(&headless),
        ground,
        "the track shows under the pointer"
    );
}

#[test]
fn a_thumb_held_off_the_bar_keeps_the_hovered_look() {
    let (mut headless, _harness) = open();
    let ground = rested_ground(&mut headless);

    hold_the_thumb_off_the_bar(&mut headless);
    assert_eq!(
        lit_across(&headless, MARGIN, GRIP.1, track_spot(&headless)),
        THUMB_HOVER,
        "held, the thumb stays `scroll-thumb-hover` thick off the bar"
    );
    assert_ne!(track_spot(&headless), ground, "and the track stays");
}

#[test]
fn the_track_lingers_after_a_drag_ends_off_the_bar() {
    let (mut headless, _harness) = open();
    let ground = rested_ground(&mut headless);
    hold_the_thumb_off_the_bar(&mut headless);

    headless.release(AWAY.0, AWAY.1);
    wait(&mut headless, SHORT_OF_TOKEN_LINGER);
    assert_ne!(
        track_spot(&headless),
        ground,
        "let go off the bar, the track lingers"
    );
    wait(&mut headless, AFTER_TOKEN_LINGER);
    assert_eq!(track_spot(&headless), ground, "then it goes");
}

/// Not at rest nor under the pointer, though it has arrows and a track.
#[test]
fn an_auto_bar_over_content_that_fits_is_not_drawn() {
    let (mut headless, _harness) = open();
    let ground = rested_ground(&mut headless);

    let fits_x = MARGIN * 6.0;
    let fits_drawn = |headless: &Headless| {
        (0..LENGTH as usize)
            .filter(|&along| lit_across(headless, fits_x, LOWER + along as f32, ground) > 0)
            .count()
    };
    assert_eq!(fits_drawn(&headless), 0, "`auto` over content that fits");
    headless.hover(fits_x + BAR / 2.0, LOWER + LENGTH / 2.0);
    wait(&mut headless, PAST_BASE);
    assert_eq!(fits_drawn(&headless), 0, "nor under the pointer");
}

#[test]
fn an_always_bar_over_content_that_fits_shows_its_track_and_arrows_and_no_thumb() {
    let (mut headless, _harness) = open();
    let ground = rested_ground(&mut headless);

    let track = |along: f32| {
        headless.pixel(
            (MARGIN * 4.0 + BAR / 2.0) as usize,
            (LOWER + along) as usize,
        )
    };
    assert_ne!(track(LENGTH / 2.0), ground, "an always bar shows its track");
    assert_eq!(track(LENGTH / 2.0), track(BAR * 3.0), "and no thumb on it");
    assert_ne!(
        track(BAR / 2.0),
        track(LENGTH / 2.0),
        "and its arrows, though nothing scrolls"
    );
}

/// Q99: under the pointer a bar with the default track shows it, faint, as Windows 11's widened overlay bar: the
/// horizontal bar's track, well past its thumb (100 of 300 px, at the start).
#[test]
fn a_widened_bar_shows_its_default_track() {
    let (mut headless, _harness) = open();
    let ground = rested_ground(&mut headless);
    let past_thumb = (MARGIN * 2.0 + WIDE * 5.0 / 6.0, MARGIN + BAR / 2.0);
    let spot = |headless: &Headless| headless.pixel(past_thumb.0 as usize, past_thumb.1 as usize);

    assert_eq!(spot(&headless), ground, "no track at rest");
    headless.hover(past_thumb.0, past_thumb.1);
    wait(&mut headless, PAST_BASE);
    assert_ne!(spot(&headless), ground, "a faint track while widened");
}

/// The thumb's length follows the content at once (its start jumps with it), only its thickness eases: twice the
/// visible length makes the thumb half the track in the next frame.
#[test]
fn the_thumbs_length_follows_the_content_at_once() {
    let (mut headless, harness) = open();
    let track = track_spot(&headless);
    let thumb_rows = |headless: &Headless| {
        (BAR as usize..(LENGTH - BAR) as usize)
            .filter(|along| {
                headless.pixel((MARGIN + BAR / 2.0) as usize, MARGIN as usize + along) != track
            })
            .count() as f32
    };
    assert!(
        (thumb_rows(&headless) - THUMB).abs() <= 2.0,
        "a fifth of the track"
    );

    harness.set_arrows_content(LENGTH * 2.0);
    headless.settle();
    let half = TRACK / 2.0;
    assert!(
        (thumb_rows(&headless) - half).abs() <= 2.0,
        "half the track in the next frame: {}",
        thumb_rows(&headless)
    );
}
