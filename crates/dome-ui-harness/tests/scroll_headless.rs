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
/// Past `Motion.base` (140 ms), the fade, with a margin for a busy CI machine.
const AFTER_FADE: Duration = Duration::from_millis(400);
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

/// Two turns of the loop: a timer or a change handler is seen in the next one.
fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}

/// Lets `time` pass by the clock (`Headless::wait`), then lets what it started be seen.
fn wait(headless: &mut Headless, time: Duration) {
    headless.wait(time);
    settle(headless);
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

/// One test: the headless platform is installed once per thread.
#[test]
fn scroll_bar_arrows_track_drag_wheel_and_visibility() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitScrollHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);

    // The geometry the numbers below are computed from.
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

    // The arrows step by `step` and stop at the start.
    let (x, y) = on_arrows_bar(LENGTH - BAR / 2.0);
    headless.click(x, y);
    settle(&mut headless);
    assert_eq!(harness.get_arrows_value(), -STEP, "the down arrow steps");
    let (x, y) = on_arrows_bar(BAR / 2.0);
    headless.click(x, y);
    headless.click(x, y);
    settle(&mut headless);
    assert_eq!(
        harness.get_arrows_value(),
        0.0,
        "the up arrow stops at the start"
    );

    // A click on the track below the thumb pages one visible length.
    let (x, y) = on_arrows_bar(150.0);
    headless.click(x, y);
    settle(&mut headless);
    assert_eq!(
        harness.get_arrows_value(),
        -LENGTH,
        "a click on the track pages"
    );

    // Held, it pages again after the delay until the thumb has passed the pointer: from 0, pages end with the
    // thumb at 46–82, 82–118, then 118–154, which covers 120.
    harness.set_arrows_value(0.0);
    settle(&mut headless);
    let (x, y) = on_arrows_bar(120.0);
    headless.press(x, y);
    settle(&mut headless);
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
    settle(&mut headless);

    // A held arrow steps at once, again only after `repeat-delay`, then every `repeat-interval`.
    harness.set_arrows_value(0.0);
    settle(&mut headless);
    let (x, y) = on_arrows_bar(LENGTH - BAR / 2.0);
    headless.press(x, y);
    settle(&mut headless);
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
    settle(&mut headless);

    // Shift+click jumps: the thumb's centre comes under the pointer.
    harness.set_arrows_value(0.0);
    settle(&mut headless);
    let (x, y) = on_arrows_bar(100.0);
    headless.click_with(Key::Shift, x, y);
    settle(&mut headless);
    let jumped = offset_for_thumb_at(100.0 - THUMB / 2.0);
    assert_eq!(
        harness.get_arrows_value(),
        jumped,
        "Shift+click centres the thumb there"
    );

    // The thumb drags: grabbed at its centre and moved 36 px down, its centre follows the pointer there.
    let grabbed = (x, y);
    let (x, y) = on_arrows_bar(100.0 + 36.0);
    headless.drag(grabbed, (x, y), DRAG_STEPS);
    settle(&mut headless);
    assert_eq!(
        harness.get_arrows_value(),
        offset_for_thumb_at(136.0 - THUMB / 2.0),
        "the thumb follows the pointer"
    );

    // The wheel over the bar scrolls the content.
    let before = harness.get_arrows_value();
    headless.wheel(x, y, -50.0);
    settle(&mut headless);
    assert_eq!(
        harness.get_arrows_value(),
        before - 50.0,
        "the wheel over the bar scrolls"
    );

    // A change from the screen is not the user's: `scrolled` stays as it was.
    let reported = harness.get_arrows_scrolled();
    assert!(reported > 0, "the user's moves were reported");
    harness.set_arrows_value(0.0);
    settle(&mut headless);
    assert_eq!(
        harness.get_arrows_scrolled(),
        reported,
        "a screen's change is not reported"
    );

    // The horizontal bar jumps (`track-click: jump`): a click at 250 of 300 brings the 100 px thumb's centre there,
    // its end at the track's end.
    headless.click(MARGIN * 2.0 + 250.0, MARGIN + BAR / 2.0);
    settle(&mut headless);
    assert_eq!(
        harness.get_wide_value(),
        -2.0 * WIDE,
        "the horizontal bar jumps to the end"
    );
    // A plain vertical wheel over a horizontal bar scrolls it.
    headless.wheel(MARGIN * 2.0 + 150.0, MARGIN + BAR / 2.0, 60.0);
    settle(&mut headless);
    assert_eq!(
        harness.get_wide_value(),
        -2.0 * WIDE + 60.0,
        "the wheel scrolls a horizontal bar"
    );
    // `jump` leaves the thumb grabbed by its centre: the same press drags it on. A press at 150 brings the thumb to
    // 100–200 (half its 200 px travel); 50 px further, without letting go, it is three quarters of the way.
    let wide_y = MARGIN + BAR / 2.0;
    headless.press(MARGIN * 2.0 + 150.0, wide_y);
    settle(&mut headless);
    assert_eq!(harness.get_wide_value(), -WIDE, "the press jumps half way");
    headless.sweep(
        (MARGIN * 2.0 + 150.0, wide_y),
        (MARGIN * 2.0 + 200.0, wide_y),
        DRAG_STEPS,
    );
    headless.release(MARGIN * 2.0 + 200.0, wide_y);
    settle(&mut headless);
    assert_eq!(
        harness.get_wide_value(),
        -1.5 * WIDE,
        "the jumped thumb drags on in the same press"
    );

    // A disabled bar takes no click.
    headless.click(MARGIN * 3.0 + BAR / 2.0, LOWER + 150.0);
    settle(&mut headless);
    assert_eq!(
        harness.get_disabled_value(),
        0.0,
        "a disabled bar does nothing"
    );

    // Pixels: the window's ground, away from every bar.
    headless.hover(MARGIN / 2.0, (HEIGHT - 10) as f32);
    wait(&mut headless, AFTER_LINGER);
    let ground = headless.pixel(MARGIN as usize / 2, HEIGHT as usize - 10);

    // The `on-hover` bar (`auto`) shows at rest while its content overflows: a thumb `scroll-thumb` thick in
    // `scroll-thumb`, starting after the room its hidden arrow keeps.
    let hover_x = MARGIN * 2.0;
    let hover_centre = (hover_x + BAR / 2.0) as usize;
    let thumb_row = LOWER + (HOVER_THUMB_START + HOVER_THUMB_END) / 2.0;
    let thumb_ends = |headless: &Headless| {
        (
            headless.pixel(hover_centre, (LOWER + HOVER_THUMB_START - 2.0) as usize) == ground,
            headless.pixel(hover_centre, (LOWER + HOVER_THUMB_START + 2.0) as usize) != ground,
            headless.pixel(hover_centre, (LOWER + HOVER_THUMB_END - 2.0) as usize) != ground,
            headless.pixel(hover_centre, (LOWER + HOVER_THUMB_END + 2.0) as usize) == ground,
        )
    };
    assert_eq!(
        lit_across(&headless, hover_x, thumb_row, ground),
        THUMB_REST,
        "an `auto` bar shows at rest, its thumb `scroll-thumb` thick"
    );
    let thumb_at_rest = headless.pixel(hover_centre, thumb_row as usize);
    assert!(
        blended(thumb_at_rest, ground, THUMB_INK, THUMB_ALPHA),
        "the thumb at rest is `scroll-thumb`: {thumb_at_rest:?}"
    );
    assert_eq!(
        thumb_ends(&headless),
        (true, true, true, true),
        "the hidden arrows keep their room: the thumb starts after it"
    );

    // A disabled bar is faded: its thumb lies between the ground and an enabled one's.
    let faded = headless.pixel((MARGIN * 3.0 + BAR / 2.0) as usize, (LOWER + 20.0) as usize);
    assert!(
        faded != ground
            && faded != thumb_at_rest
            && (0..3).all(|channel| faded[channel] >= ground[channel]
                && faded[channel] <= thumb_at_rest[channel]),
        "a disabled bar is faded: {faded:?} between {ground:?} and {thumb_at_rest:?}"
    );

    // Over a content a hundred times as long the thumb would be 2 px; it is held at `thumb-min`.
    let long_centre = (MARGIN * 5.0 + BAR / 2.0) as usize;
    let long_thumb = (0..LENGTH as usize)
        .filter(|along| headless.pixel(long_centre, LOWER as usize + along) != ground)
        .count() as f32;
    assert!(
        (long_thumb - THUMB_MIN).abs() <= 1.0,
        "the thumb is never shorter than `thumb-min`: {long_thumb}"
    );

    // The default bar is hidden at rest; it shows when the content moves, and fades its `hide-delay` later, not
    // before. Its thumb is 40 px (200 × 200 / 1000); 50 px down a 800 px range it starts at 10.
    let rest =
        |headless: &Headless| headless.pixel((MARGIN + BAR / 2.0) as usize, LOWER as usize + 30);
    assert_eq!(rest(&headless), ground, "the default bar is hidden at rest");
    harness.set_rest_value(-50.0);
    wait(&mut headless, AFTER_FADE);
    assert_ne!(rest(&headless), ground, "it shows when the content moves");
    wait(&mut headless, SHORT_OF_LINGER);
    assert_ne!(rest(&headless), ground, "it stays until `hide-delay`");
    wait(&mut headless, AFTER_LINGER);
    assert_eq!(rest(&headless), ground, "and fades after the delay");
    // Content that moves again while the bar shows starts the wait afresh, past the first one's end.
    harness.set_rest_value(-60.0);
    wait(&mut headless, SHORT_OF_LINGER);
    harness.set_rest_value(-50.0);
    wait(&mut headless, SHORT_OF_LINGER);
    assert_ne!(rest(&headless), ground, "moving again restarts the wait");
    wait(&mut headless, AFTER_LINGER);
    // The pointer over it shows it too.
    headless.hover(MARGIN + BAR / 2.0, LOWER + LENGTH / 2.0);
    wait(&mut headless, AFTER_FADE);
    assert_ne!(
        rest(&headless),
        ground,
        "it shows while the pointer is over it"
    );
    // Once the pointer has left, it waits `hide-delay` again, its thumb still as under the pointer.
    let rest_thumb = |headless: &Headless| {
        (
            lit_across(headless, MARGIN, LOWER + 30.0, ground),
            blended(rest(headless), ground, THUMB_INK, THUMB_HOVER_ALPHA),
        )
    };
    headless.hover(MARGIN / 2.0, (HEIGHT - 10) as f32);
    wait(&mut headless, SHORT_OF_LINGER);
    assert_eq!(
        rest_thumb(&headless),
        (THUMB_HOVER, true),
        "it stays `hide-delay` after the pointer leaves, wide and `scroll-thumb-hover`"
    );
    // The pointer back changes nothing; leaving again starts the wait afresh, past the first one's end.
    headless.hover(MARGIN + BAR / 2.0, LOWER + LENGTH / 2.0);
    wait(&mut headless, AFTER_FADE);
    assert_eq!(rest_thumb(&headless), (THUMB_HOVER, true), "back over it");
    headless.hover(MARGIN / 2.0, (HEIGHT - 10) as f32);
    wait(&mut headless, SHORT_OF_LINGER);
    assert_eq!(
        rest_thumb(&headless),
        (THUMB_HOVER, true),
        "leaving again restarts the wait"
    );
    wait(&mut headless, AFTER_LINGER);
    assert_eq!(rest(&headless), ground, "then it fades");

    // `on-hover` arrows are hidden at rest and appear under the pointer.
    let arrow = |headless: &Headless| {
        headless.pixel(
            (MARGIN * 2.0 + BAR / 2.0) as usize,
            (LOWER + LENGTH - BAR / 2.0) as usize,
        )
    };
    assert_eq!(arrow(&headless), ground, "on-hover arrows hide at rest");
    headless.hover(MARGIN * 2.0 + BAR / 2.0, LOWER + LENGTH / 2.0);
    wait(&mut headless, AFTER_FADE);
    assert_ne!(arrow(&headless), ground, "and appear under the pointer");
    // Under the pointer the thumb widens to `scroll-thumb-hover` in `scroll-thumb-hover`, and stays where it was.
    assert_eq!(
        lit_across(&headless, hover_x, thumb_row, ground),
        THUMB_HOVER,
        "under the pointer the thumb is `scroll-thumb-hover` thick"
    );
    let thumb_hovered = headless.pixel(hover_centre, thumb_row as usize);
    assert!(
        blended(thumb_hovered, ground, THUMB_INK, THUMB_HOVER_ALPHA),
        "the hovered thumb is `scroll-thumb-hover`: {thumb_hovered:?}"
    );
    assert_eq!(
        thumb_ends(&headless),
        (true, true, true, true),
        "the thumb does not move when the arrows appear"
    );
    // The pointer gone, the whole hover look waits `hide-delay`, then goes: arrows, thumb width and colour.
    headless.hover(MARGIN / 2.0, (HEIGHT - 10) as f32);
    wait(&mut headless, SHORT_OF_TOKEN_LINGER);
    assert_ne!(arrow(&headless), ground, "lingering, the arrows stay");
    assert_eq!(
        lit_across(&headless, hover_x, thumb_row, ground),
        THUMB_HOVER,
        "lingering, the thumb stays wide"
    );
    let thumb_lingering = headless.pixel(hover_centre, thumb_row as usize);
    assert!(
        blended(thumb_lingering, ground, THUMB_INK, THUMB_HOVER_ALPHA),
        "and `scroll-thumb-hover`: {thumb_lingering:?}"
    );
    wait(&mut headless, AFTER_TOKEN_LINGER);
    assert_eq!(arrow(&headless), ground, "then the arrows go");
    assert_eq!(
        lit_across(&headless, hover_x, thumb_row, ground),
        THUMB_REST,
        "the thumb thins"
    );
    let thumb_left = headless.pixel(hover_centre, thumb_row as usize);
    assert!(
        blended(thumb_left, ground, THUMB_INK, THUMB_ALPHA),
        "and is `scroll-thumb` again: {thumb_left:?}"
    );

    // The track shows under the pointer, and while the thumb is held with the pointer gone off the bar.
    let track_spot =
        |headless: &Headless| headless.pixel(MARGIN as usize + 1, (MARGIN + 150.0) as usize);
    assert_eq!(track_spot(&headless), ground, "no track at rest");
    headless.hover(MARGIN + BAR / 2.0, MARGIN + 150.0);
    wait(&mut headless, AFTER_FADE);
    assert_ne!(
        track_spot(&headless),
        ground,
        "the track shows under the pointer"
    );
    let grip = (MARGIN + BAR / 2.0, MARGIN + 28.0);
    headless.sweep((MARGIN + BAR / 2.0, MARGIN + 150.0), grip, DRAG_STEPS);
    headless.press(grip.0, grip.1);
    settle(&mut headless);
    let away = (MARGIN + BAR * 4.0, grip.1);
    headless.sweep(grip, away, DRAG_STEPS);
    wait(&mut headless, AFTER_FADE);
    assert_eq!(
        lit_across(&headless, MARGIN, grip.1, track_spot(&headless)),
        THUMB_HOVER,
        "held, the thumb stays `scroll-thumb-hover` thick off the bar"
    );
    assert_ne!(track_spot(&headless), ground, "and the track stays");
    headless.release(away.0, away.1);
    wait(&mut headless, SHORT_OF_TOKEN_LINGER);
    assert_ne!(
        track_spot(&headless),
        ground,
        "let go off the bar, the track lingers"
    );
    wait(&mut headless, AFTER_TOKEN_LINGER);
    assert_eq!(track_spot(&headless), ground, "then it goes");

    // An `auto` bar over content that fits is not drawn, at rest or under the pointer, though it has arrows and a track.
    let fits_x = MARGIN * 6.0;
    let fits_drawn = |headless: &Headless| {
        (0..LENGTH as usize)
            .filter(|&along| lit_across(headless, fits_x, LOWER + along as f32, ground) > 0)
            .count()
    };
    assert_eq!(fits_drawn(&headless), 0, "`auto` over content that fits");
    headless.hover(fits_x + BAR / 2.0, LOWER + LENGTH / 2.0);
    wait(&mut headless, AFTER_FADE);
    assert_eq!(fits_drawn(&headless), 0, "nor under the pointer");

    // An `always` bar over content that fits: its track shows, with no thumb on it.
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
