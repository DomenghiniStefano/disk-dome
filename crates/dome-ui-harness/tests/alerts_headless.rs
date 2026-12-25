//! InfoBar and Toast off screen (`crates/dome-ui/ui/components/notice/info-bar.slint`,
//! `crates/dome-ui/ui/components/notice/toast.slint`, `docs/slint.md` › Layers and collisions), on their test window
//! `KitAlertsHarness`: an info bar one line tall that grows when its text wraps, asks no more width than its minimum,
//! is filled with its kind's `-soft` colour (`control` when neutral) and shows its kind's icon in the kind's colour, or
//! the icon it is given, keeps its icon, action and
//! `x` on the first line, says its action and its `x` (as far from the right edge as from the top, and only when it can
//! be dismissed); a toast whose time follows the spec (reduced motion leaves it whole), placed in the corner above the
//! bar under it (narrower in a narrow area), fading in (at once under reduced motion), showing its kind's icon,
//! stopping its text after three lines and saying it whole in the tooltip, lining its row of actions up with the text,
//! closed by its `x`, Esc and its actions (each row action by its index), fading out as it goes (under the next one when
//! replaced, at once under reduced motion) while its buttons do nothing, letting the clicks beside its card through,
//! replaced by the next one, going by itself by the clock, stopping under the pointer and with the focus in it, giving
//! the focus back to the screen's return target when it goes with the focus in it (and leaving it alone otherwise),
//! reached by F6 (from a text field too) and left by F6 again or Esc (one Esc, even with its `x`'s tooltip showing),
//! and waiting hidden while a popup is open.
//!
//! `DISKDOME_KIT_SHOTS=<folder>` also saves the window with a toast, for a look.

use std::ops::Range;
use std::path::PathBuf;
use std::time::Duration;

use dome_ui_harness::design_system;
use dome_ui_harness::generated::{KitAlertsHarness, Theme};
use dome_ui_headless::Headless;
use slint::ComponentHandle;
use slint::platform::Key;
use support::bubble;

mod support;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;

/// An info bar with one line of text (`info-bar`: 32 at normal density).
const INFO_BAR: f32 = 32.0;
/// The `body` step's line (`docs/slint.md` › Typography): a wrapped info bar is at least half a line taller than one
/// line.
const BODY_LINE: f32 = 18.0;
/// The status bar under the toast's area (`statusbar`, `docs/slint.md` › Sizes and density, normal density).
const STATUS_BAR: f32 = 22.0;
/// The toast's width and its distance from the right edge and from the bar under it (`toast-w`, `notice-margin`,
/// `docs/slint.md` › Layers and collisions).
const TOAST_W: f32 = 360.0;
const NOTICE_MARGIN: f32 = 16.0;
/// Inside the card: its 1 px edge (`border-hairline`), `toast-pad-x` 10 and `toast-pad-y` 6, and the
/// first line as tall as the buttons on it (`control-sm`, 24 at normal density).
const EDGE: f32 = 1.0;
const PAD_X: f32 = 10.0;
const PAD_Y: f32 = 6.0;
const LINE_BOX: f32 = 24.0;
/// The close button (a `normal` `DismissButton`, `control-sm`, 24), and the gap before it (`label-gap`, 6).
const CLOSE: f32 = 24.0;
const GAP: f32 = 6.0;
/// The row of actions under the text: `toast-gap` 2 above it, `control-sm` tall; each action's word
/// lines up with the text, which starts after the 16 px icon and the gap (a `link` button's `button-pad-x-link`, 4, in
/// front).
const ROW_GAP: f32 = 2.0;
const ROW_START: f32 = 16.0 + GAP - 4.0;
/// A card with one line of text: its edges, its padding and the first line.
const ONE_LINE_CARD: f32 = 2.0 * EDGE + 2.0 * PAD_Y + LINE_BOX;

/// The kind's icon (`icon`, 16), after the info bar's side padding (`info-bar-pad-x`, `panel-pad` 8 at normal
/// density), centred on the first line.
const ICON: f32 = 16.0;
const INFO_BAR_PAD: f32 = 8.0;
/// The info bar's `x` (`control-sm`, 24) is as far from the right edge as from the top: (32 − 24) / 2.
const BUTTON_INSET: f32 = 4.0;
/// The toast's text sits in the middle of the first line's box: (24 − 18) / 2.
const TEXT_PAD: f32 = 3.0;
/// Its text stops after `toast-lines` (3) lines.
const TOAST_LINES: f32 = 3.0;
/// How far a drawn colour may be from the one computed, channel by channel (rounding of a blend).
const TOLERANCE: u8 = 3;
/// How far an icon's darkest-covered pixel may be from its colour: its 2 px strokes, scaled from Lucide's 24 grid to
/// 16 px, cover no pixel whole, so the best one still shows some of the ground (measured: 11 at most on `success`).
const ICON_TOLERANCE: u8 = 16;
/// How far the first ink of the row's action may be from the text's: two letters' own side bearings.
const BEARING: usize = 2;
/// Past `Motion.fast` (90 ms), so a hover colour has arrived.
const AFTER_FAST: Duration = Duration::from_millis(300);
/// Past `Motion.tooltip-delay` (500 ms), with a margin for a busy CI machine.
const AFTER_DELAY: Duration = Duration::from_millis(700);

/// A notice of a few words: 2.5 s + 14 × 60 ms = 3.34 s, under the minimum, so it stays 4 s (`ToastClock`).
const SHORT: &str = "Copied 3 items";
/// The toast's `x` name, which its tooltip says.
const CLOSE_LABEL: &str = "Close";
const MIN_TIME: Duration = Duration::from_millis(4000);
/// How far from the end of a notice's time the test looks: well inside it, and well past it, for a busy CI machine.
const MARGIN: Duration = Duration::from_millis(600);
/// Longer than `Motion.base` (140 ms), the card's fade and rise.
const FADE: Duration = Duration::from_millis(300);
/// Well inside `Motion.fast` (90 ms), the leaving fade.
const FADE_STEP: Duration = Duration::from_millis(30);
/// A point of the toast's area away from the card.
const NOWHERE_X: f32 = 100.0;

fn save_shot(headless: &Headless, name: &str) {
    let Some(folder) = std::env::var_os("DISKDOME_KIT_SHOTS") else {
        return;
    };
    let path = PathBuf::from(folder).join(format!("alerts-{name}.bmp"));
    std::fs::write(&path, headless.bmp()).expect("the shots folder is writable");
}

fn rgb(colour: slint::Color) -> [u8; 4] {
    [colour.red(), colour.green(), colour.blue(), 255]
}

/// A translucent `colour` laid over an opaque `ground`, as the renderer blends it.
fn over(colour: slint::Color, ground: slint::Color) -> [u8; 4] {
    let alpha = u32::from(colour.alpha());
    let mix = |top: u8, under: u8| {
        u8::try_from((u32::from(top) * alpha + u32::from(under) * (255 - alpha)) / 255)
            .unwrap_or(u8::MAX)
    };
    [
        mix(colour.red(), ground.red()),
        mix(colour.green(), ground.green()),
        mix(colour.blue(), ground.blue()),
        255,
    ]
}

fn near(got: [u8; 4], want: [u8; 4]) -> bool {
    near_within(got, want, TOLERANCE)
}

fn near_within(got: [u8; 4], want: [u8; 4], tolerance: u8) -> bool {
    got.iter()
        .zip(want)
        .all(|(&a, b)| a.abs_diff(b) <= tolerance)
}

/// Whether some pixel of the box is `colour`, within `ICON_TOLERANCE`: an icon's stroke.
fn holds(headless: &Headless, columns: Range<f32>, rows: Range<f32>, colour: [u8; 4]) -> bool {
    let rows = rows.start as usize..rows.end as usize;
    (columns.start as usize..columns.end as usize).any(|x| {
        rows.clone()
            .any(|y| near_within(headless.pixel(x, y), colour, ICON_TOLERANCE))
    })
}

/// Every pixel of a box, to see whether anything was drawn over it.
fn band(headless: &Headless, columns: Range<f32>, rows: Range<f32>) -> Vec<[u8; 4]> {
    let columns = columns.start as usize..columns.end as usize;
    (rows.start as usize..rows.end as usize)
        .flat_map(|y| columns.clone().map(move |x| (x, y)))
        .map(|(x, y)| headless.pixel(x, y))
        .collect()
}

/// Two turns of the loop: a timer or a change handler is seen in the next one.
fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}

fn show(harness: &KitAlertsHarness, text: &str, action: &str, rows: i32, sticky: bool) {
    harness.invoke_show_notice(text.into(), action.into(), rows, sticky);
}

/// The time a notice gets, by the toast's own clock.
fn time_of(harness: &KitAlertsHarness, text: &str, action: &str, sticky: bool) -> i64 {
    show(harness, text, action, 0, sticky);
    harness.get_toast_time()
}

/// One test: the headless platform is installed once per thread.
#[test]
fn info_bars_and_toasts() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitAlertsHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);

    // InfoBar: one line is `info-bar` tall; a long text wraps and grows the bar; the area starts under both.
    assert_eq!(harness.get_bar_height(), INFO_BAR);
    assert!(
        harness.get_long_bar_height() > INFO_BAR + BODY_LINE / 2.0,
        "a long text wraps and makes the bar taller ({})",
        harness.get_long_bar_height()
    );
    assert_eq!(harness.get_long_bar_y(), harness.get_bar_height());
    assert_eq!(
        harness.get_plain_bar_y(),
        harness.get_long_bar_y() + harness.get_long_bar_height()
    );
    assert_eq!(
        harness.get_success_bar_y(),
        harness.get_plain_bar_y() + INFO_BAR
    );
    assert_eq!(
        harness.get_neutral_bar_y(),
        harness.get_success_bar_y() + INFO_BAR
    );
    assert_eq!(
        harness.get_neutral_twin_y(),
        harness.get_neutral_bar_y() + INFO_BAR
    );
    assert_eq!(
        harness.get_area_y(),
        harness.get_neutral_twin_y() + INFO_BAR
    );
    assert_eq!(
        harness.get_bar_preferred_width(),
        harness.get_bar_min_width(),
        "its own preferred width is its minimum, so a long text wraps instead of widening what holds it"
    );
    assert_eq!(harness.get_status_y(), HEIGHT as f32 - STATUS_BAR);

    // The toast's time (`ToastClock`): 2.5 s + 60 ms a character, at least 4 s (8 s with an action), at most 10 s;
    // a sticky one stays until closed (0).
    let ten = "x".repeat(10);
    let hundred = "x".repeat(100);
    let two_hundred = "x".repeat(200);
    // 2.5 + 0.6 = 3.1 s: the minimum.
    assert_eq!(time_of(&harness, &ten, "", false), 4000);
    // 2.5 + 6 = 8.5 s.
    assert_eq!(time_of(&harness, &hundred, "", false), 8500);
    // 2.5 + 12 = 14.5 s: the maximum.
    assert_eq!(time_of(&harness, &two_hundred, "", false), 10000);
    // With an action: at least 8 s.
    assert_eq!(time_of(&harness, &ten, "Undo", false), 8000);
    assert_eq!(time_of(&harness, &hundred, "Undo", false), 8500);
    assert_eq!(time_of(&harness, &ten, "Show details", true), 0);
    // Each notice replaced the one before; closing says so.
    assert_eq!(harness.get_replacements(), 5);
    harness.invoke_close_notice();
    assert!(!harness.get_toast_open(), "close() puts the notice away");
    assert_eq!(harness.get_dismissals(), 1);

    // A sticky notice does not go by itself.
    show(&harness, SHORT, "", 0, true);
    settle(&mut headless);
    headless.wait(FADE);
    assert!(harness.get_toast_shown(), "a sticky notice stays");
    harness.invoke_close_notice();
    assert_eq!(harness.get_dismissals(), 2);

    // The keyboard focus in the toast stops its time: Tab reaches its `x` (the toast's buttons are the first stops; the
    // card of the notice just closed, still fading under it, is none), and the notice stays past its time; Enter on the
    // `x` closes it.
    show(&harness, SHORT, "", 0, false);
    settle(&mut headless);
    headless.press_key(Key::Tab);
    settle(&mut headless);
    headless.wait(MIN_TIME + MARGIN);
    assert!(
        harness.get_toast_shown(),
        "the focus in the toast stops its time"
    );
    headless.press_key(Key::Return);
    settle(&mut headless);
    assert!(
        !harness.get_toast_open(),
        "Enter on the x closes the notice"
    );
    assert_eq!(harness.get_dismissals(), 3);
    // It had the focus: the toast asks for it back, and the screen gives it to its return target.
    assert_eq!(harness.get_focus_returns(), 1);
    assert!(
        harness.get_back_focused(),
        "the focus goes back to the screen's return target"
    );

    // Esc from a button of the toast closes it, and the focus goes back. Tab goes round from «Back» to the toast.
    show(&harness, "Moved 3 items", "Undo", 0, false);
    settle(&mut headless);
    headless.press_key(Key::Tab);
    settle(&mut headless);
    assert!(!harness.get_back_focused());
    headless.press_key(Key::Escape);
    settle(&mut headless);
    assert!(!harness.get_toast_open(), "Esc closes the notice");
    assert_eq!(harness.get_dismissals(), 4);
    assert_eq!(harness.get_focus_returns(), 2);
    assert!(harness.get_back_focused(), "Esc gives the focus back");

    // A notice that never had the focus leaves it where it is.
    show(&harness, SHORT, "", 0, false);
    settle(&mut headless);
    harness.invoke_close_notice();
    settle(&mut headless);
    assert_eq!(
        harness.get_focus_returns(),
        2,
        "a notice without the focus does not ask for it back"
    );
    assert!(harness.get_back_focused());
    // Its leaving fade ends before the next notice comes in its place.
    headless.wait(FADE);

    // Placement (`docs/slint.md` › Layers and collisions): 360 wide, 16 px from the right edge and 16 px above the
    // status bar.
    show(&harness, "Moved 3 items", "Undo", 0, false);
    settle(&mut headless);
    let card_x = harness.get_card_x();
    let card_y = harness.get_card_y();
    let raised = harness.global::<Theme>().get_raised();
    let inside = (
        (card_x + EDGE + PAD_X / 2.0) as usize,
        (card_y + ONE_LINE_CARD / 2.0) as usize,
    );
    // It fades in (`animate-in`): its first frame is not the card yet.
    assert_ne!(
        headless.pixel(inside.0, inside.1),
        rgb(raised),
        "the card fades in"
    );
    headless.wait(FADE);
    assert_eq!(harness.get_card_width(), TOAST_W);
    assert_eq!(card_x, WIDTH as f32 - NOTICE_MARGIN - TOAST_W);
    assert_eq!(harness.get_card_height(), ONE_LINE_CARD);
    assert_eq!(
        card_y + harness.get_card_height(),
        harness.get_status_y() - NOTICE_MARGIN
    );
    // It is drawn: the level-1 fill inside its padding.
    assert_eq!(
        headless.pixel(inside.0, inside.1),
        rgb(raised),
        "the card is drawn in `raised`"
    );
    // The kind's icon in the kind's colour (the harness's notices are `success`), centred on the first line.
    let icon_x = card_x + EDGE + PAD_X;
    let icon_y = card_y + EDGE + PAD_Y + (LINE_BOX - ICON) / 2.0;
    assert!(
        holds(
            &headless,
            icon_x..icon_x + ICON,
            icon_y..icon_y + ICON,
            rgb(harness.global::<Theme>().get_success())
        ),
        "the card shows its kind's icon in its colour"
    );
    save_shot(&headless, "toast");

    // A click on Undo (left of the `x` and the gap) chooses it: the action is said and the notice goes.
    let first_line = card_y + EDGE + PAD_Y + LINE_BOX / 2.0;
    let close_x = card_x + TOAST_W - EDGE - PAD_X - CLOSE / 2.0;
    let undo_end = card_x + TOAST_W - EDGE - PAD_X - CLOSE - GAP;
    headless.click(undo_end - GAP, first_line);
    settle(&mut headless);
    assert_eq!(harness.get_action_clicks(), 1);
    assert_eq!(harness.get_actions(), 1);
    assert!(!harness.get_toast_open(), "an action closes the notice");

    // The `x` by the pointer.
    show(&harness, SHORT, "", 0, false);
    settle(&mut headless);
    headless.click(close_x, first_line);
    settle(&mut headless);
    assert!(!harness.get_toast_open(), "the x closes the notice");
    assert_eq!(harness.get_dismissals(), 6);
    // A click on Undo, then on the `x`, put the focus on them: both gave it back.
    assert_eq!(
        harness.get_focus_returns(),
        4,
        "a clicked button had the focus: it goes back"
    );

    // It fades out (`Motion.fast`): still drawn as it goes, two frames apart it differs, then the ground. For the user
    // it went at once (closed above): meanwhile a click on its `x` does nothing, and one beside its buttons reaches
    // what is under it.
    let surface = rgb(harness.global::<Theme>().get_surface());
    let leaving = headless.pixel(inside.0, inside.1);
    assert_ne!(leaving, surface, "the card is still drawn as it goes");
    headless.advance(FADE_STEP);
    headless.frame();
    let fading = headless.pixel(inside.0, inside.1);
    assert!(
        fading != leaving && fading != surface,
        "the card fades out ({leaving:?}, then {fading:?})"
    );
    headless.click(close_x, first_line);
    settle(&mut headless);
    assert_eq!(
        harness.get_dismissals(),
        6,
        "a fading card's x does nothing"
    );
    headless.click(inside.0 as f32, inside.1 as f32);
    settle(&mut headless);
    assert_eq!(
        harness.get_area_clicks(),
        1,
        "a click on a fading card reaches what is under it"
    );
    headless.wait(FADE);
    assert_eq!(
        headless.pixel(inside.0, inside.1),
        surface,
        "the card has gone"
    );

    // The row under the text: its first action, by the pointer.
    show(&harness, "Exported C.csv", "", 2, false);
    settle(&mut headless);
    assert_eq!(
        harness.get_card_height(),
        ONE_LINE_CARD + ROW_GAP + LINE_BOX
    );
    let row_y = harness.get_card_y() + EDGE + PAD_Y + LINE_BOX + ROW_GAP + LINE_BOX / 2.0;
    // Each action's word lines up with the text above it.
    headless.wait(FADE);
    let inner = (card_x + EDGE + PAD_X) as usize;
    let text_top = (harness.get_card_y() + EDGE + PAD_Y + TEXT_PAD) as usize;
    let text_start = headless
        .ink_columns(
            inner + ICON as usize..inner + TOAST_W as usize / 2,
            text_top..text_top + BODY_LINE as usize,
            rgb(raised),
        )
        .expect("the text is drawn")
        .0;
    let row_start = headless
        .ink_columns(
            inner..inner + TOAST_W as usize / 2,
            (row_y - BODY_LINE / 2.0) as usize..(row_y + BODY_LINE / 2.0) as usize,
            rgb(raised),
        )
        .expect("the row is drawn")
        .0;
    assert!(
        text_start.abs_diff(row_start) <= BEARING,
        "the row's actions line up with the text ({row_start} against {text_start})"
    );
    headless.click(card_x + EDGE + PAD_X + ROW_START + GAP, row_y);
    settle(&mut headless);
    assert_eq!(harness.get_row_clicks(), 1);
    assert_eq!(harness.get_last_row_index(), 0);
    assert_eq!(harness.get_actions(), 2);

    // The row's second action, by the keyboard: the `x`, then the row's two actions are the next Tab stops.
    show(&harness, "Exported C.csv", "", 2, false);
    settle(&mut headless);
    for _ in 0..3 {
        headless.press_key(Key::Tab);
        settle(&mut headless);
    }
    headless.press_key(Key::Return);
    settle(&mut headless);
    assert_eq!(harness.get_row_clicks(), 2);
    assert_eq!(
        harness.get_last_row_index(),
        1,
        "the row's second action says its index"
    );
    assert!(!harness.get_toast_open(), "a row action closes the notice");

    // One at a time: a new notice replaces the one shown.
    show(&harness, "First", "", 0, false);
    show(&harness, "Second", "", 0, false);
    settle(&mut headless);
    assert_eq!(harness.get_replacements(), 6);
    assert_eq!(harness.get_toast_text(), "Second");
    assert!(harness.get_toast_shown());
    harness.invoke_close_notice();
    assert_eq!(harness.get_dismissals(), 7);

    // Outside its card the toast takes no pointer event: a click beside it reaches the area under it.
    show(&harness, SHORT, "", 0, false);
    settle(&mut headless);
    headless.click(NOWHERE_X, harness.get_area_y() + NOTICE_MARGIN);
    settle(&mut headless);
    assert_eq!(
        harness.get_area_clicks(),
        2,
        "a click beside the card reaches what is under it"
    );
    assert!(harness.get_toast_shown(), "and leaves the notice");
    harness.invoke_close_notice();
    // In an area narrower than the card and its margins, the card is the area's width less the margins.
    assert_eq!(
        harness.get_narrow_card_width(),
        TOAST_W - 2.0 * NOTICE_MARGIN,
        "a narrow area gives the card its width less the margins"
    );

    // By the clock: a notice of a few words stays its 4 s, then goes by itself.
    show(&harness, SHORT, "", 0, false);
    settle(&mut headless);
    headless.wait(MIN_TIME - MARGIN);
    assert!(harness.get_toast_shown(), "the notice stays its time");
    headless.wait(MARGIN * 2);
    assert!(!harness.get_toast_open(), "the notice goes by itself");
    assert_eq!(harness.get_timeouts(), 1);

    // Under the pointer its time stops, and goes on from where it was when the pointer leaves: shown 2 s, hovered
    // past the whole time, then 2 s are left.
    let half = MIN_TIME / 2;
    let away_y = harness.get_area_y() + NOTICE_MARGIN;
    show(&harness, SHORT, "", 0, false);
    settle(&mut headless);
    headless.wait(half);
    headless.hover(
        harness.get_card_x() + TOAST_W / 2.0,
        harness.get_card_y() + harness.get_card_height() / 2.0,
    );
    headless.wait(half + MARGIN * 2);
    assert!(
        harness.get_toast_shown(),
        "the pointer over it stops its time"
    );
    headless.hover(NOWHERE_X, away_y);
    headless.wait(half - MARGIN);
    assert!(
        harness.get_toast_shown(),
        "its time goes on where it stopped"
    );
    headless.wait(MARGIN * 2);
    assert!(
        !harness.get_toast_open(),
        "the rest of its time, not the whole time again"
    );
    assert_eq!(harness.get_timeouts(), 2);

    // Held by a popup it hides and its time stands still; it comes back with its whole time: shown 2 s,
    // held 1 s, then 4 s again.
    show(&harness, SHORT, "", 0, false);
    settle(&mut headless);
    headless.wait(half);
    // Inside the card's left padding.
    let covered = (
        (harness.get_card_x() + EDGE + PAD_X / 2.0) as usize,
        (harness.get_card_y() + harness.get_card_height() / 2.0) as usize,
    );
    assert_eq!(headless.pixel(covered.0, covered.1), rgb(raised));
    harness.set_held(true);
    settle(&mut headless);
    assert!(
        harness.get_toast_open() && !harness.get_toast_shown(),
        "held, the notice waits hidden"
    );
    assert_eq!(
        headless.pixel(covered.0, covered.1),
        rgb(harness.global::<Theme>().get_surface()),
        "held, the card is not drawn"
    );
    headless.wait(Duration::from_millis(1000));
    harness.set_held(false);
    settle(&mut headless);
    headless.wait(MIN_TIME - MARGIN);
    assert!(
        harness.get_toast_shown(),
        "back from under a popup, the notice has its whole time"
    );
    headless.wait(MARGIN * 2);
    assert!(!harness.get_toast_open());
    assert_eq!(harness.get_timeouts(), 3);

    // A long text stops after three lines, and the tooltip over it says it whole (drawn above the card: no room
    // under it).
    let long = "Moved 214 items from Downloads to the Archive folder on drive Z: ".repeat(6);
    show(&harness, &long, "", 0, false);
    settle(&mut headless);
    headless.wait(FADE);
    let card_height = harness.get_card_height();
    assert!(
        card_height > ONE_LINE_CARD,
        "a long text wraps ({card_height})"
    );
    // `toast-lines` of the font's own lines, read from a one-line twin, in place of the first line's box.
    let line = harness.get_text_line_height();
    assert!(
        (card_height - (ONE_LINE_CARD - LINE_BOX + TOAST_LINES * line + 2.0 * TEXT_PAD)).abs()
            < 0.5,
        "the text stops after `toast-lines` ({card_height}, a line {line})"
    );
    let card_x = harness.get_card_x();
    let card_y = harness.get_card_y();
    let above = |headless: &Headless| {
        band(
            headless,
            card_x..card_x + TOAST_W,
            card_y - NOTICE_MARGIN..card_y - BUTTON_INSET,
        )
    };
    let before = above(&headless);
    headless.hover(
        card_x + EDGE + PAD_X + ICON + GAP + TOAST_W / 4.0,
        card_y + card_height / 2.0,
    );
    settle(&mut headless);
    headless.wait(AFTER_DELAY);
    settle(&mut headless);
    assert_ne!(
        above(&headless),
        before,
        "a cut text is said whole in its tooltip"
    );
    headless.hover(NOWHERE_X, away_y);
    settle(&mut headless);
    headless.wait(AFTER_FAST);

    // A newer notice takes its place at once, drawn over it, while it fades out: above the shorter card the long one
    // still shows, then goes.
    show(&harness, SHORT, "", 0, false);
    settle(&mut headless);
    let long_top = (
        (card_x + EDGE + PAD_X / 2.0) as usize,
        (card_y + EDGE + PAD_Y / 2.0) as usize,
    );
    assert!(
        harness.get_card_y() > card_y + PAD_Y,
        "the newer card is shorter"
    );
    assert_ne!(
        headless.pixel(long_top.0, long_top.1),
        surface,
        "a replaced notice fades out under the newer one"
    );
    headless.wait(FADE);
    assert_eq!(headless.pixel(long_top.0, long_top.1), surface, "and goes");
    harness.invoke_close_notice();
    settle(&mut headless);
    headless.wait(FADE);

    // Reduced motion leaves the reading time whole, and the card comes and goes at once, without its fades.
    harness.set_reduced(true);
    settle(&mut headless);
    assert_eq!(
        time_of(&harness, &hundred, "", false),
        8500,
        "reduced motion does not shorten the time"
    );
    settle(&mut headless);
    let card_x = harness.get_card_x();
    let card_y = harness.get_card_y();
    let reduced_inside = (
        (card_x + EDGE + PAD_X / 2.0) as usize,
        (card_y + harness.get_card_height() / 2.0) as usize,
    );
    assert_eq!(
        headless.pixel(reduced_inside.0, reduced_inside.1),
        rgb(raised),
        "under reduced motion the card is there at once"
    );
    harness.invoke_close_notice();
    settle(&mut headless);
    assert_eq!(
        headless.pixel(reduced_inside.0, reduced_inside.1),
        surface,
        "under reduced motion the card goes at once"
    );
    harness.set_reduced(false);
    settle(&mut headless);

    // The info bar's buttons, by the pointer: the `x` at the right end, the action just before it.
    let bar_middle = INFO_BAR / 2.0;
    // The `x`: `control-sm` (24) square, as far from the right edge as from the top ((32 − 24) / 2 = 4).
    let bar_close_x = WIDTH as f32 - 4.0 - LINE_BOX / 2.0;
    headless.click(bar_close_x, bar_middle);
    settle(&mut headless);
    assert_eq!(harness.get_bar_closes(), 1);
    let bar_action_end = WIDTH as f32 - 4.0 - LINE_BOX - GAP;
    headless.click(bar_action_end - GAP, bar_middle);
    settle(&mut headless);
    assert_eq!(harness.get_bar_actions(), 1);

    let theme = harness.global::<Theme>();
    let ground = theme.get_bg();
    // Each kind fills its bar with its `-soft` colour and shows its icon in its colour, on the first line.
    let long_y = harness.get_long_bar_y();
    let plain_y = harness.get_plain_bar_y();
    let success_y = harness.get_success_bar_y();
    for (kind, top, soft, ink) in [
        (
            "warning",
            0.0,
            theme.get_warning_soft(),
            theme.get_warning(),
        ),
        (
            "danger",
            long_y,
            theme.get_danger_soft(),
            theme.get_danger(),
        ),
        (
            "info",
            plain_y,
            theme.get_accent_soft(),
            theme.get_accent_text(),
        ),
        (
            "success",
            success_y,
            theme.get_success_soft(),
            theme.get_success(),
        ),
    ] {
        assert!(
            near(
                headless.pixel(WIDTH as usize / 2, top as usize + 1),
                over(soft, ground)
            ),
            "a {kind} bar is filled with its `-soft` colour"
        );
        let icon_y = top + (INFO_BAR - ICON) / 2.0;
        assert!(
            holds(
                &headless,
                INFO_BAR_PAD..INFO_BAR_PAD + ICON,
                icon_y..icon_y + ICON,
                rgb(ink)
            ),
            "a {kind} bar shows its icon in its colour on the first line"
        );
        // Lucide leaves a margin inside its 16 px box: the first ink is past the padding, in the box's first half.
        let ink_start = headless
            .ink_columns(
                0..(INFO_BAR_PAD + ICON) as usize,
                icon_y as usize..(icon_y + ICON) as usize,
                headless.pixel(WIDTH as usize / 2, top as usize + 1),
            )
            .map(|(first, _)| first as f32);
        assert!(
            ink_start.is_some_and(|x| (INFO_BAR_PAD..INFO_BAR_PAD + ICON / 2.0).contains(&x)),
            "a {kind} bar keeps `info-bar-pad-x` before its icon ({ink_start:?})"
        );
    }

    // A bar whose text wraps keeps its action and its `x` on the first line.
    let long_line = long_y + INFO_BAR / 2.0;
    headless.click(bar_close_x, long_line);
    settle(&mut headless);
    assert_eq!(
        harness.get_long_bar_closes(),
        1,
        "a wrapped bar's x is on its first line"
    );
    headless.click(bar_action_end - GAP, long_line);
    settle(&mut headless);
    assert_eq!(
        harness.get_long_bar_actions(),
        1,
        "a wrapped bar's action is on its first line"
    );

    // A bar that cannot be dismissed has no `x`.
    headless.click(bar_close_x, plain_y + INFO_BAR / 2.0);
    settle(&mut headless);
    assert_eq!(
        harness.get_plain_bar_closes(),
        0,
        "no x on a bar that cannot be dismissed"
    );

    // The warning bar's `x` sits as far from the right edge as from the top: its hover fill ends `BUTTON_INSET` from
    // both.
    let warning_fill = over(theme.get_warning_soft(), ground);
    headless.hover(bar_close_x, bar_middle);
    settle(&mut headless);
    headless.wait(AFTER_FAST);
    let right = WIDTH as f32 - BUTTON_INSET;
    let column = bar_close_x as usize;
    assert!(
        !near(
            headless.pixel(right as usize - 1, bar_middle as usize),
            warning_fill
        ) && near(
            headless.pixel(right as usize, bar_middle as usize),
            warning_fill
        ),
        "the x ends as far from the right edge as from the top"
    );
    assert!(
        !near(headless.pixel(column, BUTTON_INSET as usize), warning_fill)
            && near(
                headless.pixel(column, BUTTON_INSET as usize - 1),
                warning_fill
            ),
        "the x starts as far from the top as from the right edge"
    );

    // F6 (`docs/screens.md` § 6.2), handed to the toast by the screen's key handler. With no notice shown it is not
    // the toast's: from the wrapped bar's action (clicked above, so the focus is there) it goes on to the screen.
    let returns = harness.get_focus_returns();
    let action_clicks = harness.get_action_clicks();
    headless.press_key(Key::F6);
    settle(&mut headless);
    assert_eq!(
        harness.get_f6_passed_on(),
        1,
        "F6 with no notice shown is not the toast's"
    );
    assert_eq!(harness.get_focus_returns(), returns);
    assert!(!harness.get_back_focused());
    // With one, F6 moves the focus to its first button, the action: Enter chooses it, and the focus goes back. Shift+F6
    // is not the toast's.
    show(&harness, "Moved 3 items", "Undo", 0, false);
    settle(&mut headless);
    headless.press_key_with(Key::Shift, Key::F6);
    settle(&mut headless);
    assert_eq!(harness.get_f6_passed_on(), 2, "Shift+F6 is not the toast's");
    headless.press_key(Key::F6);
    settle(&mut headless);
    headless.press_key(Key::Return);
    settle(&mut headless);
    assert_eq!(
        harness.get_action_clicks(),
        action_clicks + 1,
        "F6 moves the focus to the notice's first button"
    );
    assert_eq!(harness.get_focus_returns(), returns + 1);
    assert!(harness.get_back_focused());
    // F6 again, from inside the notice, gives the focus back; the notice stays.
    show(&harness, "Moved 3 items", "Undo", 0, false);
    settle(&mut headless);
    headless.press_key(Key::F6);
    settle(&mut headless);
    assert!(
        !harness.get_back_focused(),
        "F6 takes the focus to the notice"
    );
    headless.press_key(Key::F6);
    settle(&mut headless);
    assert!(harness.get_back_focused(), "F6 again gives it back");
    assert!(harness.get_toast_shown(), "and leaves the notice");
    assert_eq!(harness.get_focus_returns(), returns + 2);
    // Esc there closes it and gives the focus back too.
    headless.press_key(Key::F6);
    settle(&mut headless);
    headless.press_key(Key::Escape);
    settle(&mut headless);
    assert!(
        !harness.get_toast_open(),
        "Esc closes the notice F6 reached"
    );
    assert!(harness.get_back_focused());
    assert_eq!(harness.get_focus_returns(), returns + 3);
    // From a text field being typed in, F6 is not typed: it reaches the screen's handler and the notice.
    headless.click(harness.get_field_centre_x(), harness.get_field_centre_y());
    settle(&mut headless);
    assert!(harness.get_field_focused(), "a click focuses the field");
    show(&harness, "Moved 3 items", "Undo", 0, false);
    settle(&mut headless);
    headless.press_key(Key::F6);
    settle(&mut headless);
    headless.press_key(Key::Return);
    settle(&mut headless);
    assert_eq!(
        harness.get_action_clicks(),
        action_clicks + 2,
        "F6 from a text field moves the focus to the notice"
    );
}

/// F6 on a notice without an action focuses its `x`, whose tooltip shows at once: one Esc still closes the notice,
/// takes the tooltip with it, and gives the focus back.
#[test]
fn esc_closes_a_toast_while_its_x_says_its_tooltip() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitAlertsHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    harness.set_close_label(CLOSE_LABEL.into());
    settle(&mut headless);

    // The screen's key handler hands F6 on from where the focus is: the field.
    headless.click(harness.get_field_centre_x(), harness.get_field_centre_y());
    show(&harness, SHORT, "", 0, true);
    settle(&mut headless);
    headless.press_key(Key::F6);
    settle(&mut headless);
    assert_eq!(
        bubble(&harness).as_deref(),
        Some(CLOSE_LABEL),
        "F6 focuses the x, which says its tooltip at once"
    );
    headless.press_key(Key::Escape);
    settle(&mut headless);
    assert!(!harness.get_toast_open(), "one Esc closes the notice");
    assert_eq!(bubble(&harness), None, "the tooltip goes with it");
    assert!(harness.get_back_focused(), "the focus goes back");
}

/// The alerts' test window shown off screen.
fn alerts() -> (Headless, KitAlertsHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitAlertsHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);
    (headless, harness)
}

/// The rows of a bar's icon, centred on its first line.
fn icon_rows(top: f32) -> Range<f32> {
    let icon_y = top + (INFO_BAR - ICON) / 2.0;
    icon_y..icon_y + ICON
}

/// A neutral bar is filled with `control`: plain context, no state colour.
#[test]
fn a_neutral_bar_is_filled_with_control() {
    let (headless, harness) = alerts();
    let theme = harness.global::<Theme>();
    let top = harness.get_neutral_bar_y();
    assert!(
        near(
            headless.pixel(WIDTH as usize / 2, top as usize + 1),
            rgb(theme.get_control())
        ),
        "a neutral bar is filled with `control`"
    );
}

/// A neutral bar's icon is `ink-muted`, never the accent.
#[test]
fn a_neutral_bar_draws_its_icon_in_ink_muted() {
    let (headless, harness) = alerts();
    let theme = harness.global::<Theme>();
    assert!(
        holds(
            &headless,
            INFO_BAR_PAD..INFO_BAR_PAD + ICON,
            icon_rows(harness.get_neutral_bar_y()),
            rgb(theme.get_ink_muted())
        ),
        "a neutral bar draws its icon in `ink-muted`"
    );
}

/// Given `filter`, a bar draws that icon, not the kind's own `info` its twin draws.
#[test]
fn a_bar_draws_the_icon_it_is_given() {
    let (headless, harness) = alerts();
    let icon = |top: f32| band(&headless, INFO_BAR_PAD..INFO_BAR_PAD + ICON, icon_rows(top));
    assert_ne!(
        icon(harness.get_neutral_bar_y()),
        icon(harness.get_neutral_twin_y()),
        "the given icon replaces the kind's own"
    );
}
