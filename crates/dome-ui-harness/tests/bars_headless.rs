//! The Splitter, ToolBar, PanelHeader and StatusBar off screen (`crates/dome-ui/ui/components/splitter/`, `tool-bar/`,
//! `panel-header/`, `status-bar/`), on their test window `KitBarsHarness`: a 1 px `line` splitter, `ink-faint` hovered
//! or dragged, dragged past both panes' limits and back, moved by the keyboard, restored by Enter and a double click
//! inside its hit area, kept inside a shrinking total (the first pane keeping its minimum when both do not fit); a
//! vertical one dragged along y within its first pane's limits, which a click does not focus, faded, deaf to the
//! pointer and skipped by Tab when disabled; a toolbar whose separator is a centred `line` with `group-gap` / 2 after it
//! (the status bar's 1 px of `line` with `statusbar-gap` after it, both at the pixels), whose last items fold
//! into «⋯» as it narrows, a separator never ending the row, a folded toggle flipped and a folded button chosen from
//! the menu by keyboard; a panel header whose options menu always shows, lines up on its button's right edge, and whose
//! child leads; a status bar whose right group sits at its end, whose separator is a centred `line`, whose `first`
//! texts shorten before the `later` one, the rest whole, whose tooltip opens above it, and whose button item has the
//! hover and press fills, a click, Enter, Space and a Tab stop; and a toolbar whose children sit `group-gap` after its
//! items, `tool-gap` apart and centred, give way before the item folds, and whose app menu follows the folded item. A
//! disabled status button item is faded, no Tab stop, deaf to a screen reader's press and still says its tooltip; a
//! status bar is a `content-info` landmark and a text item a text. A focused status button item draws its ring inside
//! itself, and the «Live» dot is `status-dot` round in `success`.

use crate::generated::{KitBarsHarness, Theme};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{bubble, only};
use dome_ui_headless::lengths::near;
use dome_ui_headless::pixels::{self, rgba};
use dome_ui_headless::waits::{PAST_BASE, PAST_FAST, PAST_TOOLTIP_DELAY};
use i_slint_backend_testing::{AccessibleRole, ElementQuery};
use slint::ComponentHandle;
use slint::platform::Key;

dome_ui_harness::test_window!("kit-bars-harness");

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;

/// The splitter's box: `dialog-lg` wide, the side panel `side-panel` (300) wide at first.
const TOTAL: f32 = 680.0;
const START: f32 = 300.0;
/// The line (`border-hairline`).
const LINE: f32 = 1.0;
/// The first pane's limits: at least `table-min` (120), and at least the total less the line and the side panel's
/// `side-panel-max` (480): 199; at most the total less the line and `side-panel-min` (266): 413.
const LOW: f32 = TOTAL - LINE - 480.0;
const HIGH: f32 = TOTAL - LINE - SIDE_MIN;
/// `side-panel-min`: the side panel's columns at their narrowest and the scroll bar (72 + 72 + 56 + 56 + 10).
const SIDE_MIN: f32 = 266.0;
/// Double click and Enter: the side panel back to `side-panel` (300).
const DEFAULT: f32 = TOTAL - 300.0 - LINE;
/// `splitter-step`.
const STEP: f32 = 16.0;
/// Half of the splitter's height, `treemap-min` (120).
const SPLIT_MID: f32 = 60.0;

/// `toolbar`, `tabbar` and `statusbar` at normal density (`docs/slint.md` › Sizes and density).
const TOOLBAR: f32 = 36.0;
const TABBAR: f32 = 28.0;
const STATUSBAR: f32 = 22.0;
/// `panel-pad`, `tool-gap`, `group-gap` (`docs/slint.md` › Spacing, `docs/slint.md` › Sizes and density).
const PAD: f32 = 8.0;
const GAP: f32 = 4.0;
const GROUP: f32 = 8.0;
/// A short text button is `button-min-w` wide (`crates/dome-ui/ui/components/button/button.slint`); «⋯» is a square
/// `control` (28), `control-sm` (24) in a panel header.
const BUTTON: f32 = 64.0;
const MORE: f32 = 28.0;
const MORE_SM: f32 = 24.0;
/// A separator: `group-gap` and the line, with no `tool-gap` around it.
const SEPARATOR: f32 = GROUP + LINE;
/// Alpha and Beta with the «⋯» after them: 8 + 64 + (4 + 64) + 4 + 28 + 8 (the gap to the children) = 188; with the
/// separator (9) too it would be 197. So 190 shows two items.
const BAR_TWO: f32 = 2.0 * PAD + BUTTON + GAP + BUTTON + GAP + MORE + GROUP + 2.0;
/// Narrower than the first item with the «⋯»: nothing shows but the «⋯».
const BAR_NONE: f32 = 60.0;
/// A status bar separator: `statusbar-gap` (4) on each side of the line.
const SEPARATOR_STATUS: f32 = 2.0 * 4.0 + LINE;
/// The panel header is `side-panel` (300) wide; its «⋯» sits at its end.
const HEADER: f32 = 300.0;
/// `Opacity.disabled`: a disabled control fades whole.
const DISABLED: f32 = 0.40;
/// How far a computed opacity may round from it.
const OPACITY_EPSILON: f32 = 0.01;
/// More Tabs than the window has stops, so the focus goes round it more than once.
const TAB_ROUND: usize = 24;
/// `statusbar-item-min-w`: how short a status text gets.
const ITEM_MIN: f32 = 48.0;
/// A splitter drag as the real pointer sends it: ten moves along each leg, a frame after each.
const DRAG_STEPS: u32 = 10;
/// A double click this far right of the line is inside the 6 px hit area (`splitter-hit`, from 2.5 px before the
/// line to 3.5 px after its start), this far is outside it.
const INSIDE_HIT: f32 = 3.0;
const OUTSIDE_HIT: f32 = 5.0;
/// The vertical splitter: `dialog-lg` + `space-8` from the left, `side-panel-min` wide, `treemap-min` tall; its first
/// pane `space-32` at first, `space-48` by default, kept within `space-24` (`min-before`) and `bar-w` (`max-before`).
const V_X: f32 = 688.0;
const V_MID: f32 = V_X + SIDE_MIN / 2.0;
const V_START: f32 = 32.0;
const V_LOW: f32 = 24.0;
const V_HIGH: f32 = 56.0;
/// Both minimums do not fit in 300 (120 + 1 + 266): the first pane keeps its own, `table-min`.
const CRAMPED: f32 = 300.0;
const TABLE_MIN: f32 = 120.0;
/// The toolbar's separator line at the window's width: after Alpha and Beta and `group-gap` / 2; `toolbar-separator-h`
/// (16) of the 36 px bar, from 10 to 26.
const SEPARATOR_LINE_X: f32 = PAD + BUTTON + GAP + BUTTON + GROUP / 2.0;
const SEPARATOR_TOP: f32 = 10.0;
/// The status bar's separator line: `statusbar-gap` after its start; `statusbar-separator-h` (12) of the 22 px bar,
/// from 5 to 17.
const STATUS_GAP: f32 = 4.0;
const STATUS_SEPARATOR_TOP: f32 = 5.0;
/// The «Live» dot: `status-dot` (6) round, `statusbar-pad-x` (4) in from its item's start, centred on the bar, in
/// `success`.
const DOT: usize = 6;
const STATUS_PAD: f32 = 4.0;
/// Into the «Live» item, past its rounded corner and before its dot's end.
const INTO_LIVE: f32 = 10.0;
/// Below the status bar, past where a ring drawn outside it would reach (`focus-gap` 1 + `border-focus` 2).
const BELOW_RING: f32 = 6.0;
/// The panel header's options menu, at least `menu-min` (200) wide: aligned on the «⋯»'s right edge (300 − 8 = 292) it
/// covers 92–292, so 40 px left of that edge; aligned on its left edge it would cover 40 px right of it too.
const HEADER_MORE_END: f32 = HEADER - PAD;
const MENU_PROBE: f32 = 40.0;
/// The toolbar with children: its row is One (64), `tool-gap` and the «⋯» (28), as the app menu keeps the «⋯»; its
/// children a wide one (`bar-w` 56 to `side-panel` 300, `control-sm` tall) and a fixed one (`bar-w`, `control` tall).
const KIDS_ROW: f32 = BUTTON + GAP + MORE;
const CHILD_MIN: f32 = 56.0;
/// 380: the children give way (the wide one 200), the item stays. 236: the wide one at its minimum, the item still
/// there. 232: then the item folds.
const KIDS_GIVING: f32 = 380.0;
const KIDS_TIGHT: f32 = 2.0 * PAD + KIDS_ROW + GROUP + CHILD_MIN + GAP + CHILD_MIN;
const KIDS_FOLDED: f32 = KIDS_TIGHT - 4.0;

/// Drags the splitter's line from `from` to each of `to` in turn, as a user moves along each leg, then lets go at the
/// last one.
fn drag(headless: &mut Headless, from: f32, to: &[f32]) {
    let on_line = |x: f32| (x + LINE / 2.0, SPLIT_MID);
    headless.press(on_line(from).0, SPLIT_MID);
    headless.settle();
    let mut at = from;
    for &x in to {
        headless.sweep(on_line(at), on_line(x), DRAG_STEPS);
        headless.settle();
        at = x;
    }
    headless.release(on_line(at).0, SPLIT_MID);
    headless.settle();
}

/// The bars' test window shown off screen.
fn open() -> (Headless, KitBarsHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitBarsHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

/// A pixel across the first splitter's middle.
fn line_at(headless: &Headless, x: f32) -> [u8; 4] {
    headless.pixel(x as usize, SPLIT_MID as usize)
}

/// Where the pointer holds the vertical splitter's line when it is at `y`.
fn on_v(y: f32) -> (f32, f32) {
    (V_MID, y + LINE / 2.0)
}

fn bar_mid(harness: &KitBarsHarness) -> f32 {
    harness.get_bar_y() + TOOLBAR / 2.0
}

/// The toolbar's ground, read above its separator.
fn bar_ground(headless: &Headless, harness: &KitBarsHarness) -> [u8; 4] {
    headless.pixel(
        SEPARATOR_LINE_X as usize,
        (harness.get_bar_y() + 2.0) as usize,
    )
}

/// The toolbar narrowed to two items, then a click on Beta. Alpha is clicked first: the activation the counts start
/// from.
fn click_beta_in_the_narrowed_bar(headless: &mut Headless, harness: &KitBarsHarness) {
    let bar_mid = bar_mid(harness);
    headless.click(PAD + BUTTON / 2.0, bar_mid);
    headless.settle();
    harness.set_bar_width(BAR_TWO);
    headless.settle();
    headless.click(PAD + BUTTON + GAP + BUTTON / 2.0, bar_mid);
    headless.settle();
}

/// From Beta, → to the «⋯», ↓ to open it on Gamma and Enter to flip it.
fn flip_gamma_from_the_overflow_menu(headless: &mut Headless) {
    headless.press_key(Key::RightArrow);
    headless.settle();
    headless.press_key(Key::DownArrow);
    headless.settle();
    headless.wait(PAST_BASE);
    headless.settle();
    headless.press_key(Key::Return);
    headless.wait(PAST_FAST);
}

/// A click on the panel header's «⋯», and its menu's fade.
fn open_the_header_menu(headless: &mut Headless, harness: &KitBarsHarness) {
    headless.click(
        HEADER - PAD - MORE_SM / 2.0,
        harness.get_header_y() + TABBAR / 2.0,
    );
    headless.settle();
    headless.wait(PAST_BASE);
    headless.settle();
}

fn status_mid(harness: &KitBarsHarness) -> f32 {
    harness.get_status_y() + STATUSBAR / 2.0
}

/// The column of the status bar's first separator line.
fn status_line_x(harness: &KitBarsHarness) -> usize {
    (harness.get_separator_x() + STATUS_GAP + LINE / 2.0) as usize
}

/// The status bar's ground, read above its first separator.
fn status_ground(headless: &Headless, harness: &KitBarsHarness) -> [u8; 4] {
    headless.pixel(
        status_line_x(harness),
        (harness.get_status_y() + 1.0) as usize,
    )
}

/// The status bar narrowed until the `first` text is at its minimum and the `later` one has given way by 30. Returns
/// the widths the `first`, `later` and `never` texts had whole.
fn shorten_the_status_bar(headless: &mut Headless, harness: &KitBarsHarness) -> (f32, f32, f32) {
    let natural = harness.get_status_natural();
    let first = harness.get_first_width();
    let later = harness.get_later_width();
    let never = harness.get_never_width();
    harness.set_status_width(natural - (first - ITEM_MIN) - 30.0);
    headless.settle();
    (first, later, never)
}

/// Where the status bar's button starts once shortened, after the two texts and their separators.
fn live_x(later: f32) -> f32 {
    PAD + ITEM_MIN + SEPARATOR_STATUS + (later - 30.0) + SEPARATOR_STATUS
}

/// The pixel of the status button's fill, at its start.
fn live_fill(headless: &Headless, harness: &KitBarsHarness, live_x: f32) -> [u8; 4] {
    headless.pixel(live_x.ceil() as usize + 1, status_mid(harness) as usize)
}

#[test]
fn at_rest_the_splitter_is_a_1_px_line_beside_the_side_panel() {
    let (headless, harness) = open();
    let line = rgba(harness.global::<Theme>().get_line());
    // The harness's constants are the spec's.
    assert_eq!(harness.get_split_total(), TOTAL, "the splitter's box");
    assert_eq!(
        harness.get_split_actual(),
        START,
        "the side panel at `side-panel`"
    );
    assert_eq!(
        line_at(&headless, START),
        line,
        "at rest the splitter is a 1 px `line`"
    );
    assert_ne!(line_at(&headless, START + LINE), line, "1 px wide");
}

#[test]
fn a_drag_moves_the_splitter_with_the_pointer_and_says_resized() {
    let (mut headless, harness) = open();
    headless.press(START + LINE / 2.0, SPLIT_MID);
    headless.settle();
    headless.sweep(
        (START + LINE / 2.0, SPLIT_MID),
        (START + 50.0 + LINE / 2.0, SPLIT_MID),
        DRAG_STEPS,
    );
    headless.settle();
    assert!(
        harness.get_split_dragging(),
        "the pointer holds the splitter"
    );
    assert_eq!(
        harness.get_split_actual(),
        START + 50.0,
        "it follows the pointer"
    );
    headless.release(START + 50.0 + LINE / 2.0, SPLIT_MID);
    headless.settle();
    assert!(!harness.get_split_dragging(), "let go");
    assert_eq!(
        harness.get_last_resize(),
        START + 50.0,
        "`resized` says where"
    );
}

/// Past the side panel's minimum it stops, and coming back it follows the pointer again from where it was held.
#[test]
fn a_drag_back_from_past_a_limit_follows_the_pointer_again() {
    let (mut headless, harness) = open();
    drag(&mut headless, START, &[START + 50.0]);
    drag(&mut headless, START + 50.0, &[TOTAL - 20.0, START + 100.0]);
    assert_eq!(
        harness.get_split_actual(),
        START + 100.0,
        "back under the pointer after the limit"
    );
}

/// Held with the pointer gone past the limit, the line stays `ink-faint`; let go off it, it is `line` again, and
/// `ink-faint` once more under the pointer.
#[test]
fn the_line_is_ink_faint_while_dragged_or_hovered() {
    let (mut headless, harness) = open();
    let line = rgba(harness.global::<Theme>().get_line());
    let ink_faint = rgba(harness.global::<Theme>().get_ink_faint());
    drag(&mut headless, START, &[START + 100.0]);
    headless.press(START + 100.0 + LINE / 2.0, SPLIT_MID);
    headless.settle();
    headless.sweep(
        (START + 100.0 + LINE / 2.0, SPLIT_MID),
        (TOTAL - 20.0, SPLIT_MID),
        DRAG_STEPS,
    );
    headless.wait(PAST_FAST);
    assert_eq!(
        line_at(&headless, HIGH),
        ink_faint,
        "dragged, the line is `ink-faint`"
    );
    headless.release(TOTAL - 20.0, SPLIT_MID);
    headless.settle();
    assert_eq!(
        harness.get_split_actual(),
        HIGH,
        "the side panel keeps `side-panel-min`"
    );
    headless.wait(PAST_FAST);
    assert_eq!(line_at(&headless, HIGH), line, "let go, it is `line` again");
    headless.hover(HIGH + LINE / 2.0, SPLIT_MID);
    headless.wait(PAST_FAST);
    assert_eq!(
        line_at(&headless, HIGH),
        ink_faint,
        "hovered, the line is `ink-faint`"
    );
}

#[test]
fn a_drag_stops_at_the_side_panels_maximum() {
    let (mut headless, harness) = open();
    drag(&mut headless, START, &[TOTAL - 20.0]);
    drag(&mut headless, HIGH, &[20.0]);
    assert_eq!(
        harness.get_split_actual(),
        LOW,
        "the side panel stops at `side-panel-max`"
    );
}

/// The splitter is the first Tab stop.
#[test]
fn the_keyboard_moves_the_splitter_and_enter_restores_the_default() {
    let (mut headless, harness) = open();
    drag(&mut headless, START, &[20.0]);
    let before = harness.get_resizes();
    headless.press_key(Key::Tab);
    headless.settle();
    headless.press_key(Key::RightArrow);
    headless.settle();
    assert_eq!(
        harness.get_split_actual(),
        LOW + STEP,
        "→ moves it by `splitter-step`"
    );
    headless.press_key(Key::End);
    headless.settle();
    assert_eq!(harness.get_split_actual(), HIGH, "End: the far limit");
    headless.press_key(Key::Home);
    headless.settle();
    assert_eq!(harness.get_split_actual(), LOW, "Home: the near limit");
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(
        harness.get_split_actual(),
        DEFAULT,
        "Enter restores the default"
    );
    assert_eq!(
        harness.get_resizes(),
        before + 4,
        "every move says `resized` once"
    );
}

/// Only inside the hit area, `splitter-hit` around the line.
#[test]
fn a_double_click_restores_the_default() {
    let (mut headless, harness) = open();
    // To the near limit, away from the default.
    headless.press_key(Key::Tab);
    headless.settle();
    headless.press_key(Key::Home);
    headless.settle();
    headless.double_click(LOW + OUTSIDE_HIT, SPLIT_MID);
    headless.settle();
    assert_eq!(
        harness.get_split_actual(),
        LOW,
        "outside the hit area a double click does nothing"
    );
    headless.double_click(LOW + INSIDE_HIT, SPLIT_MID);
    headless.settle();
    assert_eq!(
        harness.get_split_actual(),
        DEFAULT,
        "a double click restores the default"
    );
}

/// ↓ then still goes to the first splitter, which ignores it.
#[test]
fn a_click_does_not_focus_a_splitter() {
    let (mut headless, harness) = open();
    // The first splitter has the focus.
    headless.press_key(Key::Tab);
    headless.settle();
    headless.click(V_MID, V_START + LINE / 2.0);
    headless.settle();
    headless.press_key(Key::DownArrow);
    headless.settle();
    assert_eq!(
        harness.get_vsplit_actual(),
        V_START,
        "a click does not take the focus"
    );
    headless.press_key(Key::Home);
    headless.settle();
    assert_eq!(
        harness.get_split_actual(),
        LOW,
        "the first splitter kept it"
    );
}

#[test]
fn tab_reaches_a_vertical_splitter_and_the_arrows_move_it() {
    let (mut headless, harness) = open();
    // To the first splitter, then on to the vertical one.
    headless.press_key(Key::Tab);
    headless.settle();
    headless.press_key(Key::Tab);
    headless.settle();
    headless.press_key(Key::DownArrow);
    headless.settle();
    assert_eq!(
        harness.get_vsplit_actual(),
        V_START + STEP,
        "↓ moves a vertical splitter by `splitter-step`"
    );
    headless.press_key(Key::UpArrow);
    headless.settle();
    assert_eq!(harness.get_vsplit_actual(), V_START, "↑ moves it back");
}

#[test]
fn a_vertical_splitter_drags_along_y_within_its_first_panes_limits() {
    let (mut headless, harness) = open();
    headless.press(on_v(V_START).0, on_v(V_START).1);
    headless.settle();
    headless.sweep(on_v(V_START), on_v(V_START + 12.0), DRAG_STEPS);
    headless.settle();
    assert_eq!(
        harness.get_vsplit_actual(),
        V_START + 12.0,
        "a vertical splitter follows the pointer along y"
    );
    headless.sweep(on_v(V_START + 12.0), on_v(110.0), DRAG_STEPS);
    headless.settle();
    assert_eq!(
        harness.get_vsplit_actual(),
        V_HIGH,
        "the first pane stops at `max-before`"
    );
    headless.sweep(on_v(110.0), on_v(2.0), DRAG_STEPS);
    headless.settle();
    assert_eq!(harness.get_vsplit_actual(), V_LOW, "and at `min-before`");
    headless.release(on_v(2.0).0, on_v(2.0).1);
    headless.settle();
}

#[test]
fn a_disabled_splitter_is_faded_and_takes_no_focus_and_no_pointer() {
    let (mut headless, harness) = open();
    let line = rgba(harness.global::<Theme>().get_line());
    // The vertical splitter at its near limit, and the focus on the first one, so that the next Tab would reach it.
    headless.drag(on_v(V_START), on_v(2.0), DRAG_STEPS);
    headless.settle();
    headless.press_key(Key::Tab);
    headless.settle();
    let v_line = |headless: &Headless| headless.pixel(V_MID as usize, V_LOW as usize);
    headless.hover(V_MID, SPLIT_MID + 40.0);
    headless.wait(PAST_FAST);
    assert_eq!(v_line(&headless), line, "the enabled line at rest");
    harness.set_vsplit_enabled(false);
    headless.settle();
    let faded = v_line(&headless);
    assert!(
        faded != line && (0..3).all(|channel| faded[channel] < line[channel]),
        "a disabled splitter is faded: {faded:?}"
    );
    // Before the drag, which would hand the focus to a splitter that still took it.
    headless.press_key(Key::Tab);
    headless.settle();
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(
        (harness.get_last_id().as_str(), harness.get_activations()),
        ("alpha", 1),
        "Tab goes past a disabled splitter, to the toolbar's Alpha"
    );
    headless.drag(on_v(V_LOW), on_v(V_LOW + 20.0), DRAG_STEPS);
    headless.settle();
    assert_eq!(
        harness.get_vsplit_actual(),
        V_LOW,
        "a disabled splitter takes no pointer"
    );
}

/// The screen sets it without `resized`; a smaller total keeps the side panel's minimum, and the position comes back
/// when the room does.
#[test]
fn a_position_set_by_the_screen_survives_a_shrinking_total() {
    let (mut headless, harness) = open();
    let before = harness.get_resizes();
    harness.set_split_position(START);
    headless.settle();
    assert_eq!(
        harness.get_split_actual(),
        START,
        "the screen sets the position"
    );
    harness.set_split_total(500.0);
    headless.settle();
    assert_eq!(
        harness.get_split_actual(),
        500.0 - LINE - SIDE_MIN,
        "a smaller total keeps `side-panel-min`"
    );
    assert_eq!(
        harness.get_split_position(),
        START,
        "the position itself is kept"
    );
    harness.set_split_total(TOTAL);
    headless.settle();
    assert_eq!(
        harness.get_split_actual(),
        START,
        "and comes back with the room"
    );
    harness.set_split_total(CRAMPED);
    headless.settle();
    assert_eq!(
        harness.get_split_actual(),
        TABLE_MIN,
        "when both minimums do not fit, the first pane keeps its own"
    );
    harness.set_split_total(TOTAL);
    headless.settle();
    assert_eq!(
        harness.get_resizes(),
        before,
        "no `resized` for the screen's changes"
    );
}

#[test]
fn a_wide_toolbar_is_toolbar_tall_and_shows_every_item() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_bar_height(),
        TOOLBAR,
        "a toolbar is `toolbar` tall"
    );
    assert_eq!(harness.get_bar_shown(), 5, "every item shows");
    assert!(!harness.get_bar_overflowing(), "no «⋯»");
}

/// The separator item is a `BarSeparator`: a 1 × 16 `line` centred on the bar, `group-gap` / 2 after Beta.
#[test]
fn a_toolbars_separator_is_a_centred_1_px_line() {
    let (headless, harness) = open();
    let line = rgba(harness.global::<Theme>().get_line());
    let bar_y = harness.get_bar_y();
    let separator =
        |dx: f32, y: f32| headless.pixel((SEPARATOR_LINE_X + dx) as usize, (bar_y + y) as usize);
    let bar_ground = bar_ground(&headless, &harness);
    assert_eq!(separator(0.0, TOOLBAR / 2.0), line, "the separator's line");
    assert_eq!(
        (
            separator(0.0, SEPARATOR_TOP - 1.0),
            separator(0.0, TOOLBAR - SEPARATOR_TOP),
            separator(-1.0, TOOLBAR / 2.0),
            separator(1.0, TOOLBAR / 2.0),
        ),
        (bar_ground, bar_ground, bar_ground, bar_ground),
        "16 px tall, centred, 1 px wide"
    );
    assert_eq!(separator(0.0, SEPARATOR_TOP), line, "from its top");
}

/// Read by the hover fill of the toggle that follows, which starts `group-gap` / 2 past the line.
#[test]
fn a_toolbars_separator_has_half_a_group_gap_after_it() {
    let (mut headless, harness) = open();
    let bar_mid = bar_mid(&harness);
    let bar_ground = bar_ground(&headless, &harness);
    let toggle_x = SEPARATOR_LINE_X + GROUP / 2.0 + LINE;
    headless.hover(toggle_x + BUTTON / 2.0, bar_mid);
    headless.wait(PAST_FAST);
    let fill_start = (1..BUTTON as usize)
        .find(|&dx| headless.pixel(SEPARATOR_LINE_X as usize + dx, bar_mid as usize) != bar_ground);
    assert_eq!(
        fill_start,
        Some((LINE + GROUP / 2.0) as usize),
        "`group-gap` / 2 of room after the toolbar's separator"
    );
}

/// The separator does not end the row.
#[test]
fn a_narrower_toolbar_folds_its_last_items() {
    let (mut headless, harness) = open();
    harness.set_bar_width(BAR_TWO);
    headless.settle();
    assert_eq!(
        harness.get_bar_shown(),
        2,
        "Alpha and Beta show, the rest fold"
    );
    assert!(harness.get_bar_overflowing(), "the «⋯» shows");
}

/// → reaches the «⋯» (the walk skips the folded items), ↓ opens it on Gamma, the first folded item (the separator is
/// skipped), and Enter flips the toggle in its row of the model.
#[test]
fn a_folded_toggle_flips_from_the_overflow_menu() {
    let (mut headless, harness) = open();
    click_beta_in_the_narrowed_bar(&mut headless, &harness);
    assert_eq!(
        (harness.get_last_id().as_str(), harness.get_activations()),
        ("beta", 2),
        "a click on a button item"
    );
    flip_gamma_from_the_overflow_menu(&mut headless);
    assert_eq!(
        (
            harness.get_last_id().as_str(),
            harness.get_last_checked(),
            harness.get_toggles()
        ),
        ("gamma", true, 1),
        "a folded toggle flips from the «⋯» menu"
    );
    assert!(
        harness.get_gamma_checked(),
        "its row of the model holds the state"
    );
}

#[test]
fn a_folded_button_is_chosen_from_the_overflow_menu() {
    let (mut headless, harness) = open();
    // A first trip through the menu, which gives the focus back to «⋯»: ↓ opens it again, ↓ goes to Delta.
    click_beta_in_the_narrowed_bar(&mut headless, &harness);
    flip_gamma_from_the_overflow_menu(&mut headless);
    headless.press_key(Key::DownArrow);
    headless.settle();
    headless.wait(PAST_BASE);
    headless.settle();
    headless.press_key(Key::DownArrow);
    headless.settle();
    headless.press_key(Key::Return);
    headless.wait(PAST_FAST);
    assert_eq!(
        (harness.get_last_id().as_str(), harness.get_activations()),
        ("delta", 3),
        "a folded button is chosen from the «⋯» menu"
    );
}

#[test]
fn a_widened_toolbar_brings_its_items_back_and_a_toggle_flips_in_the_bar() {
    let (mut headless, harness) = open();
    // Gamma turned on while folded, for the click in the bar to turn it off.
    click_beta_in_the_narrowed_bar(&mut headless, &harness);
    flip_gamma_from_the_overflow_menu(&mut headless);
    harness.set_bar_width(WIDTH as f32);
    headless.settle();
    assert_eq!(harness.get_bar_shown(), 5, "every item is back");
    let gamma_x = PAD + BUTTON + GAP + BUTTON + SEPARATOR;
    headless.click(gamma_x + MORE / 2.0, bar_mid(&harness));
    headless.settle();
    assert_eq!(
        (harness.get_last_checked(), harness.get_toggles()),
        (false, 2),
        "a click on the toggle in the bar"
    );
    assert!(!harness.get_gamma_checked(), "its row of the model follows");
}

#[test]
fn a_toolbar_too_narrow_for_any_item_keeps_the_overflow_button() {
    let (mut headless, harness) = open();
    harness.set_bar_width(BAR_NONE);
    headless.settle();
    assert_eq!(harness.get_bar_shown(), 0, "every item folds");
    assert!(harness.get_bar_overflowing(), "the «⋯» stays");
}

/// An options menu alone keeps the «⋯», at the header's end.
#[test]
fn a_panel_header_is_tabbar_tall_with_its_overflow_button_and_its_child_leading() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_header_height(),
        TABBAR,
        "a panel header is `tabbar` tall"
    );
    assert!(
        harness.get_header_overflowing(),
        "`more-entries` keep the «⋯»"
    );
    assert_eq!(harness.get_header_shown(), 0, "no items");
    assert_eq!(
        harness.get_header_child_x(),
        PAD,
        "a panel header's children lead, `panel-pad` from its start"
    );
}

#[test]
fn a_panel_headers_menu_lines_up_on_its_buttons_right_edge() {
    let (mut headless, harness) = open();
    let menu_y = (harness.get_header_y() + TABBAR + 14.0) as usize;
    let probes = |headless: &Headless| {
        (
            headless.pixel((HEADER_MORE_END - MENU_PROBE) as usize, menu_y),
            headless.pixel((HEADER_MORE_END + MENU_PROBE) as usize, menu_y),
        )
    };
    let closed = probes(&headless);
    open_the_header_menu(&mut headless, &harness);
    let open = probes(&headless);
    assert!(
        open.0 != closed.0 && open.1 == closed.1,
        "a panel header's menu lines up on its button's right edge"
    );
}

#[test]
fn an_option_of_a_panel_headers_menu_is_said_by_more_activated() {
    let (mut headless, harness) = open();
    open_the_header_menu(&mut headless, &harness);
    headless.press_key(Key::DownArrow);
    headless.settle();
    headless.press_key(Key::Return);
    headless.wait(PAST_FAST);
    assert_eq!(
        harness.get_header_chosen().as_str(),
        "style",
        "`more-activated` for an option"
    );
}

/// The stretching gap parts the groups.
#[test]
fn a_wide_status_bar_shows_every_text_whole_with_the_right_group_at_its_end() {
    let (_headless, harness) = open();
    assert_eq!(
        harness.get_status_height(),
        STATUSBAR,
        "a status bar is `statusbar` tall"
    );
    assert!(
        !harness.get_first_cut() && !harness.get_later_cut() && !harness.get_never_cut(),
        "every text is whole"
    );
    let never = harness.get_never_width();
    // The right one ends `panel-pad` from the bar's end.
    assert!(
        near(
            harness.get_never_x() + never,
            harness.get_status_width() - PAD
        ),
        "the right group sits at the bar's end"
    );
}

/// A `statusbar` separator: a 1 × 12 `line` centred on the bar, `statusbar-gap` after the item before it.
#[test]
fn a_status_bars_separator_is_a_centred_1_px_line() {
    let (headless, harness) = open();
    let line = rgba(harness.global::<Theme>().get_line());
    let status_y = harness.get_status_y();
    let status_mid = status_mid(&harness);
    let line_x = status_line_x(&harness);
    let status_ground = status_ground(&headless, &harness);
    assert_eq!(
        headless.pixel(line_x, status_mid as usize),
        line,
        "the status separator's line is `line`"
    );
    assert_eq!(
        (
            headless.pixel(line_x - 1, status_mid as usize),
            headless.pixel(line_x + 1, status_mid as usize),
        ),
        (status_ground, status_ground),
        "1 px wide"
    );
    assert_eq!(
        (
            headless.pixel(line_x, (status_y + STATUS_SEPARATOR_TOP - 1.0) as usize),
            headless.pixel(
                line_x,
                (status_y + STATUSBAR - STATUS_SEPARATOR_TOP) as usize
            ),
        ),
        (status_ground, status_ground),
        "12 px tall, centred"
    );
}

#[test]
fn a_little_short_only_the_first_status_text_gives_way() {
    let (mut headless, harness) = open();
    let natural = harness.get_status_natural();
    let first = harness.get_first_width();
    let later = harness.get_later_width();
    assert!(
        first > ITEM_MIN + 50.0,
        "the first text is long enough to shorten: {first}"
    );
    harness.set_status_width(natural - 50.0);
    headless.settle();
    assert!(
        near(harness.get_first_width(), first - 50.0),
        "the first text gives way first"
    );
    assert!(
        near(harness.get_later_width(), later),
        "the later one stays whole"
    );
    assert!(
        harness.get_first_cut() && !harness.get_later_cut(),
        "only the first is cut"
    );
}

/// The first text is at its minimum, the later one gives way, the unit stays whole.
#[test]
fn shorter_still_the_later_status_text_gives_way_too() {
    let (mut headless, harness) = open();
    let (_, later, never) = shorten_the_status_bar(&mut headless, &harness);
    assert!(
        near(harness.get_first_width(), ITEM_MIN),
        "the first text at `statusbar-item-min-w`"
    );
    assert!(
        near(harness.get_later_width(), later - 30.0),
        "then the later one gives way"
    );
    assert!(harness.get_later_cut(), "and is cut");
    assert!(
        near(harness.get_never_width(), never) && !harness.get_never_cut(),
        "a `never` item stays whole"
    );
}

#[test]
fn a_cut_status_text_says_itself_in_a_tooltip_above_the_bar() {
    let (mut headless, harness) = open();
    shorten_the_status_bar(&mut headless, &harness);
    let status_y = harness.get_status_y();
    let tip_x = (PAD + ITEM_MIN / 2.0) as usize;
    let above = |headless: &Headless| headless.pixel(tip_x, (status_y - 6.0) as usize);
    let below = |headless: &Headless| headless.pixel(tip_x, (status_y + STATUSBAR + 4.0) as usize);
    let (above_before, below_before) = (above(&headless), below(&headless));
    headless.hover(PAD + ITEM_MIN / 2.0, status_mid(&harness));
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert!(
        harness.get_first_tooltip(),
        "a cut status text says itself in the tooltip"
    );
    assert!(
        above(&headless) != above_before && below(&headless) == below_before,
        "the status bar's tooltip opens above it"
    );
}

/// One line before «Live», and the button's hover fill starts `statusbar-gap` past it.
#[test]
fn a_status_separator_has_statusbar_gap_after_it() {
    let (mut headless, harness) = open();
    let line = rgba(harness.global::<Theme>().get_line());
    let status_ground = status_ground(&headless, &harness);
    let (_, later, _) = shorten_the_status_bar(&mut headless, &harness);
    let status_mid = status_mid(&harness);
    let live_x = live_x(later);
    let row = |headless: &Headless, x: usize| headless.pixel(x, status_mid as usize);
    let lines: Vec<usize> = ((live_x - SEPARATOR_STATUS - 1.0) as usize..live_x as usize)
        .filter(|&x| row(&headless, x) == line)
        .collect();
    assert_eq!(lines.len(), 1, "one line before «Live»: {lines:?}");
    headless.hover(live_x + 10.0, status_mid);
    headless.wait(PAST_FAST);
    assert_eq!(
        (lines[0] + 1..live_x as usize + 10).find(|&x| row(&headless, x) != status_ground),
        Some(lines[0] + (LINE + STATUS_GAP) as usize),
        "`statusbar-gap` of room after the status separator"
    );
}

/// The live state is a button, with the ghost button's fills.
#[test]
fn a_status_button_item_has_the_hover_and_press_fills_and_takes_a_click() {
    let (mut headless, harness) = open();
    let (_, later, _) = shorten_the_status_bar(&mut headless, &harness);
    let status_mid = status_mid(&harness);
    let live_x = live_x(later);
    let rest = live_fill(&headless, &harness, live_x);
    headless.hover(live_x + 10.0, status_mid);
    headless.wait(PAST_FAST);
    let hovered = live_fill(&headless, &harness, live_x);
    headless.press(live_x + 10.0, status_mid);
    headless.wait(PAST_FAST);
    let pressed = live_fill(&headless, &harness, live_x);
    assert!(
        hovered != rest && pressed != rest && pressed != hovered,
        "a status button item has the hover and press fills: {rest:?} {hovered:?} {pressed:?}"
    );
    headless.release(live_x + 10.0, status_mid);
    headless.settle();
    assert_eq!(
        harness.get_live_clicks(),
        1,
        "a click on a status button item"
    );
}

#[test]
fn a_status_button_item_is_a_tab_stop_that_enter_and_space_activate() {
    let (mut headless, harness) = open();
    let (_, later, _) = shorten_the_status_bar(&mut headless, &harness);
    // A click puts the focus on it, and is the first of the count.
    headless.click(live_x(later) + 10.0, status_mid(&harness));
    headless.settle();
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(harness.get_live_clicks(), 2, "Enter on it");
    headless.press_key(Key::Tab);
    headless.settle();
    headless.press_key_with(Key::Shift, Key::Tab);
    headless.settle();
    headless.press_key(Key::Space);
    headless.settle();
    assert_eq!(
        harness.get_live_clicks(),
        3,
        "Space on it, back by Shift+Tab: a Tab stop"
    );
}

/// `group-gap` after the items, `tool-gap` apart, centred on the bar's height.
#[test]
fn a_toolbars_children_follow_its_items_and_give_way_first() {
    let (mut headless, harness) = open();
    harness.set_kids_width(KIDS_GIVING);
    headless.settle();
    let wide_x = PAD + KIDS_ROW + GROUP;
    assert!(
        near(harness.get_wide_child_x(), wide_x),
        "the children start `group-gap` after the items"
    );
    assert!(
        near(
            harness.get_wide_child_width(),
            KIDS_GIVING - 2.0 * PAD - KIDS_ROW - GROUP - GAP - CHILD_MIN
        ),
        "short of room the children give way first"
    );
    assert!(
        near(
            harness.get_fixed_child_x(),
            wide_x + harness.get_wide_child_width() + GAP
        ),
        "the children are `tool-gap` apart"
    );
    assert_eq!(
        (harness.get_wide_child_y(), harness.get_fixed_child_y()),
        ((TOOLBAR - MORE_SM) / 2.0, (TOOLBAR - MORE) / 2.0),
        "centred on the bar's height"
    );
    assert_eq!(harness.get_kids_shown(), 1, "the item stays");
}

#[test]
fn a_toolbars_item_folds_only_once_its_children_are_at_their_minimum() {
    let (mut headless, harness) = open();
    harness.set_kids_width(KIDS_TIGHT);
    headless.settle();
    assert!(
        near(harness.get_wide_child_width(), CHILD_MIN) && harness.get_kids_shown() == 1,
        "down to their minimum, the item still shown"
    );
    harness.set_kids_width(KIDS_FOLDED);
    headless.settle();
    assert_eq!(harness.get_kids_shown(), 0, "then the item folds");
}

/// The app menu comes after the folded items: ↓ opens on One, ↓ goes past the separator to About.
#[test]
fn the_app_menu_follows_the_folded_items_in_the_overflow_menu() {
    let (mut headless, harness) = open();
    harness.set_kids_width(KIDS_FOLDED);
    headless.settle();
    headless.click(PAD + MORE / 2.0, harness.get_kids_y() + TOOLBAR / 2.0);
    headless.settle();
    headless.wait(PAST_BASE);
    headless.settle();
    headless.press_key(Key::DownArrow);
    headless.settle();
    headless.press_key(Key::DownArrow);
    headless.settle();
    headless.press_key(Key::Return);
    headless.wait(PAST_FAST);
    assert_eq!(
        harness.get_kids_chosen().as_str(),
        "about",
        "`more-entries` follow the folded items in the «⋯» menu"
    );
}

/// The middle of the second status bar's disabled button item, «Paused», which starts `panel-pad` in.
fn off_item_mid(harness: &KitBarsHarness) -> (f32, f32) {
    (
        PAD + harness.get_off_item_width() / 2.0,
        harness.get_off_status_y() + STATUSBAR / 2.0,
    )
}

/// A screen reader's press on a disabled button item says nothing, as the pointer's.
#[test]
fn a_disabled_status_button_ignores_a_screen_readers_press() {
    let (mut headless, harness) = open();
    only(&harness, "Paused", AccessibleRole::Button).invoke_accessible_default_action();
    headless.settle();
    assert_eq!(harness.get_off_clicks(), 0, "a disabled item says nothing");
}

/// Faded to `Opacity.disabled`, and never reached by Tab, however many times it goes round the window.
#[test]
fn a_disabled_status_button_is_faded_and_no_tab_stop() {
    let (mut headless, harness) = open();
    let opacity = only(&harness, "Paused", AccessibleRole::Button).computed_opacity();
    assert!(
        (opacity - DISABLED).abs() < OPACITY_EPSILON,
        "a disabled item is faded: {opacity}"
    );
    for _ in 0..TAB_ROUND {
        headless.press_key(Key::Tab);
        headless.settle();
        assert!(
            !harness.get_off_focused(),
            "Tab never stops on a disabled item"
        );
    }
}

/// A disabled button item still says its tooltip under the pointer, as a disabled control says why.
#[test]
fn a_disabled_status_button_still_says_its_tooltip() {
    let (mut headless, harness) = open();
    let (x, y) = off_item_mid(&harness);
    headless.hover(x, y);
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert_eq!(
        bubble(&harness).as_deref(),
        Some("Live updates are off"),
        "a disabled item's tooltip shows on hover"
    );
}

/// Both status bars are `content-info` landmarks, and a text item is said as a text.
#[test]
fn a_status_bar_is_a_content_info_landmark_and_its_text_items_texts() {
    let (_headless, harness) = open();
    let landmarks = ElementQuery::from_root(&harness)
        .match_descendants()
        .match_accessible_role(AccessibleRole::ContentInfo)
        .find_all();
    // Slint's test API may give several handles for one element folded from its use and the component's root.
    assert!(
        landmarks.len() >= 2,
        "each status bar is a `content-info` landmark"
    );
    only(&harness, "Read only", AccessibleRole::Text);
}

/// The «Live» dot is `status-dot` round in `success`: its middle row is 6 px of it, its box's corner the bar's ground.
#[test]
fn the_live_dot_is_a_small_round_success_dot() {
    let (headless, harness) = open();
    let ground = status_ground(&headless, &harness);
    let success = rgba(harness.global::<Theme>().get_success());
    // The renderer puts the dot on whole pixels.
    let left = (harness.get_live_x() + STATUS_PAD).round() as usize;
    let top = (harness.get_status_y() + (STATUSBAR - DOT as f32) / 2.0) as usize;
    // Nearer to `success` than to the ground: the dot covers most of the pixel.
    let on_dot = |x: usize, y: usize| {
        let pixel = headless.pixel(x, y);
        let distance = |colour: [u8; 4]| -> u32 {
            (0..3)
                .map(|channel| u32::from(pixel[channel].abs_diff(colour[channel])))
                .sum()
        };
        distance(success) < distance(ground)
    };
    let middle = top + DOT / 2 - 1;
    let row: Vec<bool> = (left - 1..left + DOT + 1)
        .map(|x| on_dot(x, middle))
        .collect();
    let mut want = vec![true; DOT + 2];
    want[0] = false;
    want[DOT + 1] = false;
    assert_eq!(row, want, "the dot is `status-dot` wide");
    assert!(
        pixels::near(headless.pixel(left + DOT / 2, middle), success),
        "the dot is `success`"
    );
    assert!(
        !on_dot(left, top),
        "the dot is round: its box's corner is the ground"
    );
}

/// A focused button item draws its ring inside itself: the item is as tall as the bar, the window's last row, so a ring
/// outside would fall past the window's bottom edge.
#[test]
fn a_status_button_items_focus_ring_is_drawn_inside_it() {
    let (mut headless, harness) = open();
    let x = harness.get_live_x() + INTO_LIVE;
    let status_y = harness.get_status_y();
    // A click puts the focus on it; Tab and Shift+Tab come back to it from the keyboard, which shows the ring.
    headless.click(x, status_mid(&harness));
    headless.settle();
    headless.press_key(Key::Tab);
    headless.settle();
    headless.press_key_with(Key::Shift, Key::Tab);
    headless.settle();
    assert_eq!(
        headless.pixel(x as usize, (status_y + STATUSBAR - 1.0) as usize),
        rgba(harness.get_ring()),
        "the ring's bottom edge is the item's own last row"
    );
    assert_eq!(
        headless.pixel(x as usize, (status_y + STATUSBAR + 1.0) as usize),
        headless.pixel(x as usize, (status_y + STATUSBAR + BELOW_RING) as usize),
        "nothing of the ring lies under the bar"
    );
}
