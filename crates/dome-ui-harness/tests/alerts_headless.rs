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
//! and waiting hidden while a popup is open. Both copy: a drag over the text and Ctrl+C copy the words dragged over,
//! the right-click menu (Shift+F10 from the text) copies the whole notice, a bar's title with its text; a bar's text
//! is a Tab stop before its buttons and the copy area none; a toast stays while its text is selected or its menu open.
//!
//! `DISKDOME_KIT_SHOTS=<folder>` also saves the window with a toast, for a look.

use std::ops::Range;
use std::time::Duration;

dome_ui_harness::test_window!("kit-alerts-harness");

use crate::generated::{KitAlertsHarness, Theme};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{bubble, named, only, press_button};
use dome_ui_headless::pixels::{near_within, over, rgba};
use dome_ui_headless::waits::{PAST_BASE, PAST_FAST, PAST_TOOLTIP_DELAY};
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::ComponentHandle;
use slint::platform::Key;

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

/// A notice of a few words: 2.5 s + 14 × 60 ms = 3.34 s, under the minimum, so it stays 4 s (`ToastClock`).
const SHORT: &str = "Copied 3 items";
/// The toast's `x` name, which its tooltip says.
const CLOSE_LABEL: &str = "Close";
const MIN_TIME: Duration = Duration::from_millis(4000);
/// How far from the end of a notice's time the test looks: well inside it, and well past it.
const MARGIN: Duration = Duration::from_millis(600);
/// Well inside `Motion.fast` (90 ms), the leaving fade.
const FADE_STEP: Duration = Duration::from_millis(30);
/// A point of the toast's area away from the card.
const NOWHERE_X: f32 = 100.0;

/// The prefix of this test's shots (`Headless::save_shot`).
const SHOTS: &str = "alerts";

/// The middle of a one-line bar.
const BAR_MIDDLE: f32 = INFO_BAR / 2.0;
/// The bar's `x`: `control-sm` (24) square, as far from the right edge as from the top ((32 − 24) / 2 = 4).
const BAR_CLOSE_X: f32 = WIDTH as f32 - 4.0 - LINE_BOX / 2.0;
/// Where the bar's action ends: before its `x` and the gap.
const BAR_ACTION_END: f32 = WIDTH as f32 - 4.0 - LINE_BOX - GAP;

/// Whether a drawn pixel is the blended colour `want`, within `TOLERANCE`.
fn fills(got: [u8; 4], want: [u8; 4]) -> bool {
    near_within(got, want, TOLERANCE)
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
    headless.pixels_in(
        columns.start as usize..columns.end as usize,
        rows.start as usize..rows.end as usize,
    )
}

fn show(harness: &KitAlertsHarness, text: &str, action: &str, rows: i32, sticky: bool) {
    harness.invoke_show_notice(text.into(), action.into(), rows, sticky);
}

/// The time a notice gets, by the toast's own clock.
fn time_of(harness: &KitAlertsHarness, text: &str, action: &str, sticky: bool) -> i64 {
    show(harness, text, action, 0, sticky);
    harness.get_toast_time()
}

/// The alerts' test window shown off screen.
fn alerts() -> (Headless, KitAlertsHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitAlertsHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

/// The middle of the shown card's first line.
fn first_line(harness: &KitAlertsHarness) -> f32 {
    harness.get_card_y() + EDGE + PAD_Y + LINE_BOX / 2.0
}

/// The middle of the shown card's `x`.
fn close_x(harness: &KitAlertsHarness) -> f32 {
    harness.get_card_x() + TOAST_W - EDGE - PAD_X - CLOSE / 2.0
}

/// A point inside the left padding of a one-line card.
fn inside_card(harness: &KitAlertsHarness) -> (usize, usize) {
    (
        (harness.get_card_x() + EDGE + PAD_X / 2.0) as usize,
        (harness.get_card_y() + ONE_LINE_CARD / 2.0) as usize,
    )
}

/// The middle of the row of actions under a one-line text.
fn row_middle(harness: &KitAlertsHarness) -> f32 {
    harness.get_card_y() + EDGE + PAD_Y + LINE_BOX + ROW_GAP + LINE_BOX / 2.0
}

/// Shows and closes `count` notices: the dismissals a later count starts from.
fn dismiss_notices(harness: &KitAlertsHarness, count: usize) {
    for _ in 0..count {
        show(harness, SHORT, "", 0, true);
        harness.invoke_close_notice();
    }
}

/// Lets `count` notices go by the clock: the timeouts a later count starts from.
fn let_notices_time_out(headless: &mut Headless, harness: &KitAlertsHarness, count: usize) {
    for _ in 0..count {
        show(harness, SHORT, "", 0, false);
        headless.settle();
        headless.wait(MIN_TIME + MARGIN);
    }
}

/// From «Back», Tab goes round to the toast: its text, then its first button.
fn tab_to_first_button(headless: &mut Headless) {
    for _ in 0..2 {
        headless.press_key(Key::Tab);
        headless.settle();
    }
}

/// A notice closed by Enter on its `x`, reached by Tab: the focus ends on «Back».
fn close_by_enter_on_the_x(headless: &mut Headless, harness: &KitAlertsHarness) {
    show(harness, SHORT, "", 0, false);
    headless.settle();
    tab_to_first_button(headless);
    headless.press_key(Key::Return);
    headless.settle();
}

/// A notice closed by Esc from one of its buttons, reached by Tab: the focus ends on «Back».
fn close_by_esc(headless: &mut Headless, harness: &KitAlertsHarness) {
    show(harness, "Moved 3 items", "Undo", 0, false);
    headless.settle();
    tab_to_first_button(headless);
    headless.press_key(Key::Escape);
    headless.settle();
}

/// A click on the action right of the text (Undo, left of the `x` and the gap).
fn click_undo(headless: &mut Headless, harness: &KitAlertsHarness) {
    show(harness, "Moved 3 items", "Undo", 0, false);
    headless.settle();
    headless.wait(PAST_BASE);
    let undo_end = harness.get_card_x() + TOAST_W - EDGE - PAD_X - CLOSE - GAP;
    headless.click(undo_end - GAP, first_line(harness));
    headless.settle();
}

/// A click on the first action of the row under the text.
fn click_first_row_action(headless: &mut Headless, harness: &KitAlertsHarness) {
    show(harness, "Exported C.csv", "", 2, false);
    headless.settle();
    headless.wait(PAST_BASE);
    headless.click(
        harness.get_card_x() + EDGE + PAD_X + ROW_START + GAP,
        row_middle(harness),
    );
    headless.settle();
}

/// A click on the wrapped bar's action, which leaves the focus there.
fn focus_the_long_bars_action(headless: &mut Headless, harness: &KitAlertsHarness) {
    headless.click(
        BAR_ACTION_END - GAP,
        harness.get_long_bar_y() + INFO_BAR / 2.0,
    );
    headless.settle();
}

/// A notice reached by F6 and its action chosen by Enter: the focus ends on «Back».
fn choose_the_action_by_f6(headless: &mut Headless, harness: &KitAlertsHarness) {
    show(harness, "Moved 3 items", "Undo", 0, false);
    headless.settle();
    headless.press_key(Key::F6);
    headless.settle();
    headless.press_key(Key::Return);
    headless.settle();
}

/// A notice reached by F6 and left by F6 again: it stays.
fn reach_and_leave_by_f6(headless: &mut Headless, harness: &KitAlertsHarness) {
    show(harness, "Moved 3 items", "Undo", 0, false);
    headless.settle();
    headless.press_key(Key::F6);
    headless.settle();
    headless.press_key(Key::F6);
    headless.settle();
}

#[test]
fn an_info_bar_is_one_line_tall_and_a_long_text_grows_its_bar() {
    let (_headless, harness) = alerts();
    // One line is `info-bar` tall; a long text wraps and grows the bar; the area starts under both.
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
    // Then the bar with a title, the row of one-line bars side by side, then the area.
    assert_eq!(
        harness.get_titled_bar_y(),
        harness.get_neutral_twin_y() + INFO_BAR
    );
    assert_eq!(
        harness.get_side_bars_y(),
        harness.get_titled_bar_y() + INFO_BAR
    );
    assert_eq!(harness.get_area_y(), harness.get_side_bars_y() + INFO_BAR);
}

/// An info bar given its own icon names it by its `icon-label` (the neutral bar's funnel is «Filter»), not by the kind's
/// word, which its twin with the kind's own icon keeps.
#[test]
fn a_bars_own_icon_is_said_by_its_own_name() {
    let (_headless, harness) = alerts();
    assert_eq!(
        named(&harness, "Filter", AccessibleRole::Image).len(),
        1,
        "the funnel is «Filter»"
    );
}

#[test]
fn an_info_bar_asks_no_more_width_than_its_minimum() {
    let (_headless, harness) = alerts();
    assert_eq!(
        harness.get_bar_preferred_width(),
        harness.get_bar_min_width(),
        "its own preferred width is its minimum, so a long text wraps instead of widening what holds it"
    );
}

#[test]
fn a_notices_time_follows_its_length_and_its_action() {
    let (_headless, harness) = alerts();
    // `ToastClock`: 2.5 s + 60 ms a character, at least 4 s (8 s with an action), at most 10 s; a sticky one stays
    // until closed (0).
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
}

#[test]
fn a_new_notice_replaces_the_one_shown() {
    let (mut headless, harness) = alerts();
    // Six notices, each in place of the one before; closing says so.
    for _ in 0..6 {
        show(&harness, SHORT, "", 0, false);
    }
    assert_eq!(harness.get_replacements(), 5);
    harness.invoke_close_notice();
    assert!(!harness.get_toast_open(), "close() puts the notice away");
    assert_eq!(harness.get_dismissals(), 1);

    // One at a time. The five dismissals more are where the count below starts from.
    dismiss_notices(&harness, 5);
    show(&harness, "First", "", 0, false);
    show(&harness, "Second", "", 0, false);
    headless.settle();
    assert_eq!(harness.get_replacements(), 6);
    assert_eq!(harness.get_toast_text(), "Second");
    assert!(harness.get_toast_shown());
    harness.invoke_close_notice();
    assert_eq!(harness.get_dismissals(), 7);
}

#[test]
fn a_sticky_notice_does_not_go_by_itself() {
    let (mut headless, harness) = alerts();
    dismiss_notices(&harness, 1);
    show(&harness, SHORT, "", 0, true);
    headless.settle();
    headless.wait(PAST_BASE);
    assert!(harness.get_toast_shown(), "a sticky notice stays");
    harness.invoke_close_notice();
    assert_eq!(harness.get_dismissals(), 2);
}

/// The toast's text and buttons are the first Tab stops; the card of a notice just closed, still fading, is none.
#[test]
fn the_focus_in_the_toast_stops_its_time_and_enter_on_its_x_gives_it_back() {
    let (mut headless, harness) = alerts();
    dismiss_notices(&harness, 2);
    show(&harness, SHORT, "", 0, false);
    headless.settle();
    tab_to_first_button(&mut headless);
    headless.wait(MIN_TIME + MARGIN);
    assert!(
        harness.get_toast_shown(),
        "the focus in the toast stops its time"
    );
    headless.press_key(Key::Return);
    headless.settle();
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
}

#[test]
fn esc_from_a_button_of_the_toast_closes_it_and_gives_the_focus_back() {
    let (mut headless, harness) = alerts();
    // A first notice closed from its `x` leaves the focus on «Back», from which Tab goes round to the toast.
    dismiss_notices(&harness, 2);
    close_by_enter_on_the_x(&mut headless, &harness);
    show(&harness, "Moved 3 items", "Undo", 0, false);
    headless.settle();
    tab_to_first_button(&mut headless);
    assert!(!harness.get_back_focused());
    headless.press_key(Key::Escape);
    headless.settle();
    assert!(!harness.get_toast_open(), "Esc closes the notice");
    assert_eq!(harness.get_dismissals(), 4);
    assert_eq!(harness.get_focus_returns(), 2);
    assert!(harness.get_back_focused(), "Esc gives the focus back");
}

#[test]
fn a_notice_that_never_had_the_focus_leaves_it_where_it_is() {
    let (mut headless, harness) = alerts();
    // Two notices closed with the focus in them leave it on «Back», and give the count below.
    close_by_enter_on_the_x(&mut headless, &harness);
    close_by_esc(&mut headless, &harness);
    show(&harness, SHORT, "", 0, false);
    headless.settle();
    harness.invoke_close_notice();
    headless.settle();
    assert_eq!(
        harness.get_focus_returns(),
        2,
        "a notice without the focus does not ask for it back"
    );
    assert!(harness.get_back_focused());
}

#[test]
fn the_card_sits_in_the_corner_above_the_status_bar() {
    let (mut headless, harness) = alerts();
    assert_eq!(harness.get_status_y(), HEIGHT as f32 - STATUS_BAR);
    show(&harness, "Moved 3 items", "Undo", 0, false);
    headless.settle();
    let card_x = harness.get_card_x();
    let card_y = harness.get_card_y();
    headless.wait(PAST_BASE);
    // `docs/slint.md` › Layers and collisions: 360 wide, 16 px from the right edge and 16 px above the status bar.
    assert_eq!(harness.get_card_width(), TOAST_W);
    assert_eq!(card_x, WIDTH as f32 - NOTICE_MARGIN - TOAST_W);
    assert_eq!(harness.get_card_height(), ONE_LINE_CARD);
    assert_eq!(
        card_y + harness.get_card_height(),
        harness.get_status_y() - NOTICE_MARGIN
    );
}

#[test]
fn the_card_fades_in() {
    let (mut headless, harness) = alerts();
    show(&harness, "Moved 3 items", "Undo", 0, false);
    headless.settle();
    let raised = harness.global::<Theme>().get_raised();
    let inside = inside_card(&harness);
    // It fades in (`animate-in`): its first frame is not the card yet.
    assert_ne!(
        headless.pixel(inside.0, inside.1),
        rgba(raised),
        "the card fades in"
    );
    headless.wait(PAST_BASE);
    // It is drawn: the level-1 fill inside its padding.
    assert_eq!(
        headless.pixel(inside.0, inside.1),
        rgba(raised),
        "the card is drawn in `raised`"
    );
}

#[test]
fn the_card_shows_its_kinds_icon_in_its_colour() {
    let (mut headless, harness) = alerts();
    show(&harness, "Moved 3 items", "Undo", 0, false);
    headless.settle();
    headless.wait(PAST_BASE);
    // The harness's notices are `success`; the icon is centred on the first line.
    let icon_x = harness.get_card_x() + EDGE + PAD_X;
    let icon_y = harness.get_card_y() + EDGE + PAD_Y + (LINE_BOX - ICON) / 2.0;
    assert!(
        holds(
            &headless,
            icon_x..icon_x + ICON,
            icon_y..icon_y + ICON,
            rgba(harness.global::<Theme>().get_success())
        ),
        "the card shows its kind's icon in its colour"
    );
    headless.save_shot(SHOTS, "toast");
}

#[test]
fn a_click_on_the_action_chooses_it_and_closes_the_notice() {
    let (mut headless, harness) = alerts();
    click_undo(&mut headless, &harness);
    assert_eq!(harness.get_action_clicks(), 1);
    assert_eq!(harness.get_actions(), 1);
    assert!(!harness.get_toast_open(), "an action closes the notice");
}

#[test]
fn a_click_on_the_x_closes_the_notice_and_a_clicked_button_gives_the_focus_back() {
    let (mut headless, harness) = alerts();
    // The dismissals and the focus returns the counts below start from: three notices closed without the focus, two
    // with it, and one by its action.
    dismiss_notices(&harness, 3);
    close_by_enter_on_the_x(&mut headless, &harness);
    close_by_esc(&mut headless, &harness);
    click_undo(&mut headless, &harness);
    show(&harness, SHORT, "", 0, false);
    headless.settle();
    headless.click(close_x(&harness), first_line(&harness));
    headless.settle();
    assert!(!harness.get_toast_open(), "the x closes the notice");
    assert_eq!(harness.get_dismissals(), 6);
    // A click on Undo, then on the `x`, put the focus on them: both gave it back.
    assert_eq!(
        harness.get_focus_returns(),
        4,
        "a clicked button had the focus: it goes back"
    );
}

/// It fades out over `Motion.fast`; for the user it went at once, so meanwhile a click on its `x` does nothing, and
/// one beside its buttons reaches what is under it.
#[test]
fn a_closed_card_fades_out_while_it_answers_no_click() {
    let (mut headless, harness) = alerts();
    dismiss_notices(&harness, 5);
    headless.settle();
    headless.wait(PAST_BASE);
    show(&harness, SHORT, "", 0, false);
    headless.settle();
    let close_x = close_x(&harness);
    let first_line = first_line(&harness);
    let inside = inside_card(&harness);
    headless.click(close_x, first_line);
    headless.settle();

    // Still drawn as it goes, two frames apart it differs, then the ground.
    let surface = rgba(harness.global::<Theme>().get_surface());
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
    headless.settle();
    assert_eq!(
        harness.get_dismissals(),
        6,
        "a fading card's x does nothing"
    );
    headless.click(inside.0 as f32, inside.1 as f32);
    headless.settle();
    assert_eq!(
        harness.get_area_clicks(),
        1,
        "a click on a fading card reaches what is under it"
    );
    headless.wait(PAST_BASE);
    assert_eq!(
        headless.pixel(inside.0, inside.1),
        surface,
        "the card has gone"
    );
}

#[test]
fn a_row_of_actions_sits_under_the_text_and_lines_up_with_it() {
    let (mut headless, harness) = alerts();
    let raised = harness.global::<Theme>().get_raised();
    show(&harness, "Exported C.csv", "", 2, false);
    headless.settle();
    assert_eq!(
        harness.get_card_height(),
        ONE_LINE_CARD + ROW_GAP + LINE_BOX
    );
    let row_y = row_middle(&harness);
    // Each action's word lines up with the text above it.
    headless.wait(PAST_BASE);
    let inner = (harness.get_card_x() + EDGE + PAD_X) as usize;
    let text_top = (harness.get_card_y() + EDGE + PAD_Y + TEXT_PAD) as usize;
    let text_start = headless
        .ink_columns(
            inner + ICON as usize..inner + TOAST_W as usize / 2,
            text_top..text_top + BODY_LINE as usize,
            rgba(raised),
        )
        .expect("the text is drawn")
        .0;
    let row_start = headless
        .ink_columns(
            inner..inner + TOAST_W as usize / 2,
            (row_y - BODY_LINE / 2.0) as usize..(row_y + BODY_LINE / 2.0) as usize,
            rgba(raised),
        )
        .expect("the row is drawn")
        .0;
    assert!(
        text_start.abs_diff(row_start) <= BEARING,
        "the row's actions line up with the text ({row_start} against {text_start})"
    );
}

#[test]
fn a_click_on_a_row_action_says_its_index() {
    let (mut headless, harness) = alerts();
    // The action the count below starts from; its card has faded before the next notice.
    click_undo(&mut headless, &harness);
    headless.wait(PAST_BASE);
    click_first_row_action(&mut headless, &harness);
    assert_eq!(harness.get_row_clicks(), 1);
    assert_eq!(harness.get_last_row_index(), 0);
    assert_eq!(harness.get_actions(), 2);
}

/// By the keyboard: the text, the `x`, then the row's two actions are the next Tab stops.
#[test]
fn a_rows_second_action_is_chosen_by_keyboard() {
    let (mut headless, harness) = alerts();
    // A click on the row's first action leaves the focus on «Back», and gives the count below.
    click_first_row_action(&mut headless, &harness);
    show(&harness, "Exported C.csv", "", 2, false);
    headless.settle();
    for _ in 0..4 {
        headless.press_key(Key::Tab);
        headless.settle();
    }
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(harness.get_row_clicks(), 2);
    assert_eq!(
        harness.get_last_row_index(),
        1,
        "the row's second action says its index"
    );
    assert!(!harness.get_toast_open(), "a row action closes the notice");
}

#[test]
fn a_click_beside_the_card_reaches_what_is_under_it() {
    let (mut headless, harness) = alerts();
    let beside_y = harness.get_area_y() + NOTICE_MARGIN;
    // A first click on the area, with no notice: the count below starts from it.
    headless.click(NOWHERE_X, beside_y);
    headless.settle();
    show(&harness, SHORT, "", 0, false);
    headless.settle();
    headless.click(NOWHERE_X, beside_y);
    headless.settle();
    assert_eq!(
        harness.get_area_clicks(),
        2,
        "a click beside the card reaches what is under it"
    );
    assert!(harness.get_toast_shown(), "and leaves the notice");
}

#[test]
fn a_narrow_area_gives_the_card_its_width_less_the_margins() {
    let (_headless, harness) = alerts();
    assert_eq!(
        harness.get_narrow_card_width(),
        TOAST_W - 2.0 * NOTICE_MARGIN,
        "a narrow area gives the card its width less the margins"
    );
}

#[test]
fn a_notice_goes_by_itself_after_its_time() {
    let (mut headless, harness) = alerts();
    // A notice of a few words stays its 4 s.
    show(&harness, SHORT, "", 0, false);
    headless.settle();
    headless.wait(MIN_TIME - MARGIN);
    assert!(harness.get_toast_shown(), "the notice stays its time");
    headless.wait(MARGIN * 2);
    assert!(!harness.get_toast_open(), "the notice goes by itself");
    assert_eq!(harness.get_timeouts(), 1);
}

/// Shown 2 s, hovered past the whole time, then 2 s are left.
#[test]
fn the_pointer_over_the_card_stops_its_time() {
    let (mut headless, harness) = alerts();
    let_notices_time_out(&mut headless, &harness, 1);
    let half = MIN_TIME / 2;
    let away_y = harness.get_area_y() + NOTICE_MARGIN;
    show(&harness, SHORT, "", 0, false);
    headless.settle();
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
}

/// A row of actions takes reaching as much as the action beside the text: 3.1 s of reading, raised to 8 s.
#[test]
fn a_row_of_actions_gives_the_notice_the_time_to_reach_them() {
    let (_headless, harness) = alerts();
    show(&harness, &"x".repeat(10), "", 1, false);
    assert_eq!(harness.get_toast_time(), 8000);
}

/// Shown 2 s, the window inactive past the whole time, then 2 s are left; the card stays drawn meanwhile.
#[test]
fn a_paused_notice_stays_drawn_and_its_time_stands_still() {
    let (mut headless, harness) = alerts();
    let raised = harness.global::<Theme>().get_raised();
    let half = MIN_TIME / 2;
    show(&harness, SHORT, "", 0, false);
    headless.settle();
    headless.wait(half);
    harness.set_paused(true);
    headless.settle();
    headless.wait(MIN_TIME + MARGIN);
    assert!(harness.get_toast_shown(), "paused, its time stands still");
    // Inside the card's left padding.
    assert_eq!(
        headless.pixel(
            (harness.get_card_x() + EDGE + PAD_X / 2.0) as usize,
            (harness.get_card_y() + harness.get_card_height() / 2.0) as usize,
        ),
        rgba(raised),
        "paused, the card stays drawn"
    );
    harness.set_paused(false);
    headless.settle();
    headless.wait(half - MARGIN);
    assert!(harness.get_toast_shown(), "active again, its time goes on");
    headless.wait(MARGIN * 2);
    assert!(
        !harness.get_toast_open(),
        "it goes when the rest of its time is up"
    );
}

/// Shown 2 s, held 1 s, then 4 s again.
#[test]
fn a_held_notice_waits_hidden_and_comes_back_with_its_whole_time() {
    let (mut headless, harness) = alerts();
    let_notices_time_out(&mut headless, &harness, 2);
    let raised = harness.global::<Theme>().get_raised();
    show(&harness, SHORT, "", 0, false);
    headless.settle();
    headless.wait(MIN_TIME / 2);
    // Inside the card's left padding.
    let covered = (
        (harness.get_card_x() + EDGE + PAD_X / 2.0) as usize,
        (harness.get_card_y() + harness.get_card_height() / 2.0) as usize,
    );
    assert_eq!(headless.pixel(covered.0, covered.1), rgba(raised));
    harness.set_held(true);
    headless.settle();
    assert!(
        harness.get_toast_open() && !harness.get_toast_shown(),
        "held, the notice waits hidden"
    );
    assert_eq!(
        headless.pixel(covered.0, covered.1),
        rgba(harness.global::<Theme>().get_surface()),
        "held, the card is not drawn"
    );
    headless.wait(Duration::from_millis(1000));
    harness.set_held(false);
    headless.settle();
    headless.wait(MIN_TIME - MARGIN);
    assert!(
        harness.get_toast_shown(),
        "back from under a popup, the notice has its whole time"
    );
    headless.wait(MARGIN * 2);
    assert!(!harness.get_toast_open());
    assert_eq!(harness.get_timeouts(), 3);
}

/// A text far longer than three lines.
fn long_text() -> String {
    "Moved 214 items from Downloads to the Archive folder on drive Z: ".repeat(6)
}

#[test]
fn a_long_text_stops_after_three_lines() {
    let (mut headless, harness) = alerts();
    show(&harness, &long_text(), "", 0, false);
    headless.settle();
    headless.wait(PAST_BASE);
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
}

/// The tooltip is drawn above the card: no room under it.
#[test]
fn a_cut_text_is_said_whole_in_its_tooltip() {
    let (mut headless, harness) = alerts();
    show(&harness, &long_text(), "", 0, false);
    headless.settle();
    headless.wait(PAST_BASE);
    let card_height = harness.get_card_height();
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
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert_ne!(
        above(&headless),
        before,
        "a cut text is said whole in its tooltip"
    );
}

/// The newer notice takes its place at once, drawn over it: above the shorter card the long one still shows, then goes.
#[test]
fn a_replaced_notice_fades_out_under_the_newer_one() {
    let (mut headless, harness) = alerts();
    let surface = rgba(harness.global::<Theme>().get_surface());
    show(&harness, &long_text(), "", 0, false);
    headless.settle();
    headless.wait(PAST_BASE);
    let card_x = harness.get_card_x();
    let card_y = harness.get_card_y();
    show(&harness, SHORT, "", 0, false);
    headless.settle();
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
    headless.wait(PAST_BASE);
    assert_eq!(headless.pixel(long_top.0, long_top.1), surface, "and goes");
}

#[test]
fn reduced_motion_leaves_the_reading_time_whole() {
    let (mut headless, harness) = alerts();
    let hundred = "x".repeat(100);
    harness.set_reduced(true);
    headless.settle();
    assert_eq!(
        time_of(&harness, &hundred, "", false),
        8500,
        "reduced motion does not shorten the time"
    );
}

#[test]
fn under_reduced_motion_the_card_comes_and_goes_at_once() {
    let (mut headless, harness) = alerts();
    harness.set_reduced(true);
    headless.settle();
    let raised = harness.global::<Theme>().get_raised();
    let surface = rgba(harness.global::<Theme>().get_surface());
    show(&harness, &"x".repeat(100), "", 0, false);
    headless.settle();
    let card_x = harness.get_card_x();
    let card_y = harness.get_card_y();
    let reduced_inside = (
        (card_x + EDGE + PAD_X / 2.0) as usize,
        (card_y + harness.get_card_height() / 2.0) as usize,
    );
    assert_eq!(
        headless.pixel(reduced_inside.0, reduced_inside.1),
        rgba(raised),
        "under reduced motion the card is there at once"
    );
    harness.invoke_close_notice();
    headless.settle();
    assert_eq!(
        headless.pixel(reduced_inside.0, reduced_inside.1),
        surface,
        "under reduced motion the card goes at once"
    );
}

/// The `x` at the right end, the action just before it.
#[test]
fn an_info_bars_x_and_action_answer_a_click() {
    let (mut headless, harness) = alerts();
    headless.click(BAR_CLOSE_X, BAR_MIDDLE);
    headless.settle();
    assert_eq!(harness.get_bar_closes(), 1);
    headless.click(BAR_ACTION_END - GAP, BAR_MIDDLE);
    headless.settle();
    assert_eq!(harness.get_bar_actions(), 1);
}

#[test]
fn each_kind_fills_its_bar_and_shows_its_icon_in_its_colour() {
    let (headless, harness) = alerts();
    let theme = harness.global::<Theme>();
    let ground = theme.get_bg();
    // The `-soft` colour fills the bar; the icon sits on the first line.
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
            fills(
                headless.pixel(WIDTH as usize / 2, top as usize + 1),
                over(rgba(soft), rgba(ground))
            ),
            "a {kind} bar is filled with its `-soft` colour"
        );
        let icon_y = top + (INFO_BAR - ICON) / 2.0;
        assert!(
            holds(
                &headless,
                INFO_BAR_PAD..INFO_BAR_PAD + ICON,
                icon_y..icon_y + ICON,
                rgba(ink)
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
}

#[test]
fn a_wrapped_bar_keeps_its_action_and_its_x_on_the_first_line() {
    let (mut headless, harness) = alerts();
    let long_line = harness.get_long_bar_y() + INFO_BAR / 2.0;
    headless.click(BAR_CLOSE_X, long_line);
    headless.settle();
    assert_eq!(
        harness.get_long_bar_closes(),
        1,
        "a wrapped bar's x is on its first line"
    );
    headless.click(BAR_ACTION_END - GAP, long_line);
    headless.settle();
    assert_eq!(
        harness.get_long_bar_actions(),
        1,
        "a wrapped bar's action is on its first line"
    );
}

#[test]
fn a_bar_that_cannot_be_dismissed_has_no_x() {
    let (mut headless, harness) = alerts();
    headless.click(BAR_CLOSE_X, harness.get_plain_bar_y() + INFO_BAR / 2.0);
    headless.settle();
    assert_eq!(
        harness.get_plain_bar_closes(),
        0,
        "no x on a bar that cannot be dismissed"
    );
}

/// Its hover fill ends `BUTTON_INSET` from both edges.
#[test]
fn a_bars_x_sits_as_far_from_the_right_edge_as_from_the_top() {
    let (mut headless, harness) = alerts();
    let bar_middle = BAR_MIDDLE;
    let theme = harness.global::<Theme>();
    let warning_fill = over(rgba(theme.get_warning_soft()), rgba(theme.get_bg()));
    headless.hover(BAR_CLOSE_X, bar_middle);
    headless.settle();
    headless.wait(PAST_FAST);
    let right = WIDTH as f32 - BUTTON_INSET;
    let column = BAR_CLOSE_X as usize;
    assert!(
        !fills(
            headless.pixel(right as usize - 1, bar_middle as usize),
            warning_fill
        ) && fills(
            headless.pixel(right as usize, bar_middle as usize),
            warning_fill
        ),
        "the x ends as far from the right edge as from the top"
    );
    assert!(
        !fills(headless.pixel(column, BUTTON_INSET as usize), warning_fill)
            && fills(
                headless.pixel(column, BUTTON_INSET as usize - 1),
                warning_fill
            ),
        "the x starts as far from the top as from the right edge"
    );
}

/// F6 (`docs/screens.md` § 6.2) is handed to the toast by the screen's key handler; with no notice shown, or with
/// Shift, it is not the toast's.
#[test]
fn f6_that_is_not_the_toasts_goes_on_to_the_screen() {
    let (mut headless, harness) = alerts();
    // The screen's handler hears the keys from where the focus is: the wrapped bar's action.
    focus_the_long_bars_action(&mut headless, &harness);
    let returns = harness.get_focus_returns();
    headless.press_key(Key::F6);
    headless.settle();
    assert_eq!(
        harness.get_f6_passed_on(),
        1,
        "F6 with no notice shown is not the toast's"
    );
    assert_eq!(harness.get_focus_returns(), returns);
    assert!(!harness.get_back_focused());
    show(&harness, "Moved 3 items", "Undo", 0, false);
    headless.settle();
    headless.press_key_with(Key::Shift, Key::F6);
    headless.settle();
    assert_eq!(harness.get_f6_passed_on(), 2, "Shift+F6 is not the toast's");
}

/// The first button is the action: Enter chooses it, and the focus goes back.
#[test]
fn f6_moves_the_focus_to_the_notices_first_button() {
    let (mut headless, harness) = alerts();
    focus_the_long_bars_action(&mut headless, &harness);
    let returns = harness.get_focus_returns();
    let action_clicks = harness.get_action_clicks();
    show(&harness, "Moved 3 items", "Undo", 0, false);
    headless.settle();
    headless.press_key(Key::F6);
    headless.settle();
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(
        harness.get_action_clicks(),
        action_clicks + 1,
        "F6 moves the focus to the notice's first button"
    );
    assert_eq!(harness.get_focus_returns(), returns + 1);
    assert!(harness.get_back_focused());
}

#[test]
fn f6_again_from_inside_the_notice_gives_the_focus_back_and_leaves_it() {
    let (mut headless, harness) = alerts();
    focus_the_long_bars_action(&mut headless, &harness);
    let returns = harness.get_focus_returns();
    // A first notice reached by F6 leaves the focus on «Back», and counts one return.
    choose_the_action_by_f6(&mut headless, &harness);
    show(&harness, "Moved 3 items", "Undo", 0, false);
    headless.settle();
    headless.press_key(Key::F6);
    headless.settle();
    assert!(
        !harness.get_back_focused(),
        "F6 takes the focus to the notice"
    );
    headless.press_key(Key::F6);
    headless.settle();
    assert!(harness.get_back_focused(), "F6 again gives it back");
    assert!(harness.get_toast_shown(), "and leaves the notice");
    assert_eq!(harness.get_focus_returns(), returns + 2);
}

#[test]
fn esc_closes_the_notice_f6_reached_and_gives_the_focus_back() {
    let (mut headless, harness) = alerts();
    focus_the_long_bars_action(&mut headless, &harness);
    let returns = harness.get_focus_returns();
    // Two returns first, and the second notice still shown with the focus back on «Back».
    choose_the_action_by_f6(&mut headless, &harness);
    reach_and_leave_by_f6(&mut headless, &harness);
    headless.press_key(Key::F6);
    headless.settle();
    headless.press_key(Key::Escape);
    headless.settle();
    assert!(
        !harness.get_toast_open(),
        "Esc closes the notice F6 reached"
    );
    assert!(harness.get_back_focused());
    assert_eq!(harness.get_focus_returns(), returns + 3);
}

/// F6 is not typed into the field: it reaches the screen's handler and the notice.
#[test]
fn f6_from_a_text_field_moves_the_focus_to_the_notice() {
    let (mut headless, harness) = alerts();
    focus_the_long_bars_action(&mut headless, &harness);
    let action_clicks = harness.get_action_clicks();
    // The first action click the count below starts from.
    choose_the_action_by_f6(&mut headless, &harness);
    headless.click(harness.get_field_centre_x(), harness.get_field_centre_y());
    headless.settle();
    assert!(harness.get_field_focused(), "a click focuses the field");
    show(&harness, "Moved 3 items", "Undo", 0, false);
    headless.settle();
    headless.press_key(Key::F6);
    headless.settle();
    headless.press_key(Key::Return);
    headless.settle();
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
    headless.settle();

    // The screen's key handler hands F6 on from where the focus is: the field.
    headless.click(harness.get_field_centre_x(), harness.get_field_centre_y());
    show(&harness, SHORT, "", 0, true);
    headless.settle();
    headless.press_key(Key::F6);
    headless.settle();
    assert_eq!(
        bubble(&harness).as_deref(),
        Some(CLOSE_LABEL),
        "F6 focuses the x, which says its tooltip at once"
    );
    headless.press_key(Key::Escape);
    headless.settle();
    assert!(!harness.get_toast_open(), "one Esc closes the notice");
    assert_eq!(bubble(&harness), None, "the tooltip goes with it");
    assert!(harness.get_back_focused(), "the focus goes back");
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
        fills(
            headless.pixel(WIDTH as usize / 2, top as usize + 1),
            rgba(theme.get_control())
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
            rgba(theme.get_ink_muted())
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

/// Two actions sit on the bar's first line, the second `label-gap` after the first.
#[test]
fn a_bars_second_action_sits_after_the_first_on_its_first_line() {
    let (_headless, harness) = alerts();
    let first = only(&harness, "Try again", AccessibleRole::Button);
    let second = only(&harness, "Open the log", AccessibleRole::Button);
    let (first_at, first_size) = (first.absolute_position(), first.size());
    let second_at = second.absolute_position();
    assert_eq!(
        first_at.y,
        harness.get_side_bars_y() + BUTTON_INSET,
        "the first action is centred on the first line"
    );
    assert_eq!(
        second_at.y, first_at.y,
        "the second action on the same line"
    );
    assert_eq!(
        second_at.x - (first_at.x + first_size.width),
        GAP,
        "`label-gap` after the first"
    );
}

#[test]
fn a_click_on_a_bars_second_action_says_the_second() {
    let (mut headless, harness) = alerts();
    press_button(&mut headless, &harness, "Open the log");
    assert_eq!(harness.get_second_of_two_clicks(), 1);
    assert_eq!(harness.get_first_of_two_clicks(), 0, "not the first");
}

/// The two «Install» buttons, the one with an icon first.
fn install_buttons(harness: &KitAlertsHarness) -> Vec<ElementHandle> {
    let mut buttons = named(harness, "Install", AccessibleRole::Button);
    assert_eq!(buttons.len(), 2, "the bar with an icon and its twin");
    buttons.sort_by(|a, b| a.absolute_position().x.total_cmp(&b.absolute_position().x));
    buttons
}

/// § 6.10: «Install the service» is the bar's `primary` action.
#[test]
fn a_bars_action_takes_the_variant_it_is_given() {
    let (headless, harness) = alerts();
    let accent = rgba(harness.global::<Theme>().get_accent());
    let button = &install_buttons(&harness)[1];
    let (at, size) = (button.absolute_position(), button.size());
    // Inside its left padding, half way down: the fill.
    assert!(
        fills(
            headless.pixel((at.x + 2.0) as usize, (at.y + size.height / 2.0) as usize),
            accent
        ),
        "a `primary` action is filled with `accent`"
    );
}

#[test]
fn a_bars_action_draws_the_icon_it_is_given() {
    let (_headless, harness) = alerts();
    let buttons = install_buttons(&harness);
    assert!(
        buttons[0].size().width > buttons[1].size().width,
        "the icon before the words widens the button"
    );
}

/// Q46: a success bar draws `circle-check`, as the twin given that icon does.
#[test]
fn a_success_bar_draws_circle_check() {
    let (headless, harness) = alerts();
    let columns = INFO_BAR_PAD..INFO_BAR_PAD + ICON;
    assert_eq!(
        band(
            &headless,
            columns.clone(),
            icon_rows(harness.get_success_bar_y())
        ),
        band(&headless, columns, icon_rows(harness.get_side_bars_y())),
        "the kind's icon is `circle-check`"
    );
}

/// Where a one-line bar's text starts: after its side padding, its icon and the gap.
const BAR_TEXT_X: f32 = INFO_BAR_PAD + ICON + GAP;
/// The harness's texts: the plain bar's and the start of the long bar's.
const PLAIN_TEXT: &str = "E: is exFAT: scanning it folder by folder.";
const LONG_TEXT_START: &str = "The path is longer";
/// What «Copy the text» copies from the bar with a title: «title: text», as a screen reader hears it.
const TITLED_COPY: &str = "Slow mode: The scan reads the folders one by one.";
/// The steps of a drag across a line of text.
const DRAG_STEPS: u32 = 10;

/// Where the toast's text starts: after the card's edge and padding, its icon and the gap.
fn toast_text_x(harness: &KitAlertsHarness) -> f32 {
    harness.get_card_x() + EDGE + PAD_X + ICON + GAP
}

/// Chooses «Copy the text», the copy menu's one item, by the keys, and lets the menu fade: its choice runs after.
fn choose_copy(headless: &mut Headless) {
    headless.key(Key::DownArrow);
    headless.key(Key::Return);
    headless.wait(PAST_FAST);
}

/// A drag across the toast's one line of text, from its first letter to the `x`, the pointer then away from the card.
fn select_the_toasts_text(headless: &mut Headless, harness: &KitAlertsHarness) {
    show(harness, SHORT, "", 0, false);
    headless.settle();
    headless.wait(PAST_BASE);
    let y = first_line(harness);
    headless.drag(
        (toast_text_x(harness) + 1.0, y),
        (close_x(harness) - CLOSE, y),
        DRAG_STEPS,
    );
    headless.hover(NOWHERE_X, y);
    headless.settle();
}

#[test]
fn ctrl_c_copies_the_text_dragged_over_in_a_bar() {
    let (mut headless, harness) = alerts();
    let y = harness.get_plain_bar_y() + BAR_MIDDLE;
    headless.drag(
        (BAR_TEXT_X + 1.0, y),
        (WIDTH as f32 - INFO_BAR_PAD, y),
        DRAG_STEPS,
    );
    headless.press_text_with(Key::Control, "c");
    headless.settle();
    assert_eq!(
        headless.clipboard().as_deref(),
        Some(PLAIN_TEXT),
        "the words dragged over go to the clipboard"
    );
}

/// The menu copies the whole notice: the title with the text.
#[test]
fn a_bars_copy_menu_copies_its_title_and_text() {
    let (mut headless, harness) = alerts();
    headless.right_click(WIDTH as f32 / 2.0, harness.get_titled_bar_y() + BAR_MIDDLE);
    headless.settle();
    choose_copy(&mut headless);
    assert_eq!(headless.clipboard().as_deref(), Some(TITLED_COPY));
}

/// From the keyboard: Shift+F10 in the text opens the same menu (the Menu key too, `ContextMenu`).
#[test]
fn shift_f10_from_a_bars_text_opens_its_copy_menu() {
    let (mut headless, harness) = alerts();
    headless.click(BAR_TEXT_X + 4.0, harness.get_plain_bar_y() + BAR_MIDDLE);
    headless.settle();
    headless.press_key_with(Key::Shift, Key::F10);
    headless.settle();
    choose_copy(&mut headless);
    assert_eq!(headless.clipboard().as_deref(), Some(PLAIN_TEXT));
}

/// A bar's text is a Tab stop before its action and its `x`; the copy area around it is none, so the next Tab after
/// the `x` is the next bar's text, where Ctrl+A and Ctrl+C copy it.
#[test]
fn tab_goes_from_a_bars_text_to_its_buttons_then_to_the_next_bars_text() {
    let (mut headless, harness) = alerts();
    // The first bar, at the top.
    headless.click(BAR_TEXT_X + 4.0, BAR_MIDDLE);
    headless.settle();
    for _ in 0..3 {
        headless.press_key(Key::Tab);
        headless.settle();
    }
    headless.press_text_with(Key::Control, "a");
    headless.press_text_with(Key::Control, "c");
    headless.settle();
    let copied = headless.clipboard().unwrap_or_default();
    assert!(
        copied.starts_with(LONG_TEXT_START),
        "the third Tab reaches the next bar's text, not its copy area: {copied:?}"
    );
    assert_eq!(harness.get_bar_actions(), 0, "Tab chose nothing");
}

#[test]
fn ctrl_c_copies_the_text_dragged_over_in_a_toast() {
    let (mut headless, harness) = alerts();
    select_the_toasts_text(&mut headless, &harness);
    headless.press_text_with(Key::Control, "c");
    headless.settle();
    assert_eq!(headless.clipboard().as_deref(), Some(SHORT));
}

/// While its words are selected the notice stays, the pointer away from it, so they can be copied.
#[test]
fn a_selection_in_a_toasts_text_stops_its_time() {
    let (mut headless, harness) = alerts();
    select_the_toasts_text(&mut headless, &harness);
    headless.wait(MIN_TIME + MARGIN);
    assert!(
        harness.get_toast_shown(),
        "the selection stops the notice's time"
    );
}

/// While its copy menu is open the notice stays; «Copy the text» copies it whole.
#[test]
fn a_toasts_copy_menu_stops_its_time_and_copies_its_text() {
    let (mut headless, harness) = alerts();
    show(&harness, SHORT, "", 0, false);
    headless.settle();
    headless.wait(PAST_BASE);
    let y = first_line(&harness);
    headless.right_click(toast_text_x(&harness) + 4.0, y);
    headless.settle();
    headless.hover(NOWHERE_X, y);
    headless.wait(MIN_TIME + MARGIN);
    assert!(
        harness.get_toast_shown(),
        "the open menu stops the notice's time"
    );
    choose_copy(&mut headless);
    assert_eq!(headless.clipboard().as_deref(), Some(SHORT));
}
