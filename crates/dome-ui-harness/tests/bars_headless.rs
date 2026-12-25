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
//! items, `tool-gap` apart and centred, give way before the item folds, and whose app menu follows the folded item.

use std::time::Duration;

use dome_ui_harness::design_system;
use dome_ui_harness::generated::KitBarsHarness;
use dome_ui_headless::Headless;
use slint::ComponentHandle;
use slint::platform::Key;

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
/// `statusbar-item-min-w`: how short a status text gets.
const ITEM_MIN: f32 = 48.0;
/// Layout lengths are floats.
const EPSILON: f32 = 0.5;
/// Past `Motion.tooltip-delay` (500 ms), with a margin for a busy CI machine.
const AFTER_DELAY: Duration = Duration::from_millis(700);
/// Longer than `Motion.base` (140 ms), the menu's fade.
const FADE: Duration = Duration::from_millis(250);
/// Past a closed menu's exit fade (`Motion.fast`, 90 ms), with a margin: its popup is gone and a choice made in it has
/// arrived.
const MENU_FADE: Duration = Duration::from_millis(150);
/// A splitter drag as the real pointer sends it: ten moves along each leg, a frame after each.
const DRAG_STEPS: u32 = 10;
/// Past `Motion.fast` (90 ms), the splitter line's colour change.
const COLOUR: Duration = Duration::from_millis(200);
/// The dark theme's `line` (a splitter at rest, a separator) and `ink-faint` (a splitter hovered or dragged).
const LINE_COLOUR: [u8; 4] = [0x28, 0x2a, 0x2d, 0xff];
const INK_FAINT: [u8; 4] = [0x84, 0x88, 0x8e, 0xff];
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

/// Two turns of the loop: a timer or a change handler is seen in the next one.
fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}

fn near(actual: f32, expected: f32) -> bool {
    (actual - expected).abs() <= EPSILON
}

/// Drags the splitter's line from `from` to each of `to` in turn, as a user moves along each leg, then lets go at the
/// last one.
fn drag(headless: &mut Headless, from: f32, to: &[f32]) {
    let on_line = |x: f32| (x + LINE / 2.0, SPLIT_MID);
    headless.press(on_line(from).0, SPLIT_MID);
    settle(headless);
    let mut at = from;
    for &x in to {
        headless.sweep(on_line(at), on_line(x), DRAG_STEPS);
        settle(headless);
        at = x;
    }
    headless.release(on_line(at).0, SPLIT_MID);
    settle(headless);
}

/// One test: the headless platform is installed once per thread.
#[test]
fn splitter_and_bars() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitBarsHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);

    // Splitter: the harness's constants are the spec's.
    assert_eq!(harness.get_split_total(), TOTAL, "the splitter's box");
    assert_eq!(
        harness.get_split_actual(),
        START,
        "the side panel at `side-panel`"
    );
    let line_at = |headless: &Headless, x: f32| headless.pixel(x as usize, SPLIT_MID as usize);
    assert_eq!(
        line_at(&headless, START),
        LINE_COLOUR,
        "at rest the splitter is a 1 px `line`"
    );
    assert_ne!(line_at(&headless, START + LINE), LINE_COLOUR, "1 px wide");

    // A drag moves it with the pointer.
    headless.press(START + LINE / 2.0, SPLIT_MID);
    settle(&mut headless);
    headless.sweep(
        (START + LINE / 2.0, SPLIT_MID),
        (START + 50.0 + LINE / 2.0, SPLIT_MID),
        DRAG_STEPS,
    );
    settle(&mut headless);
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
    settle(&mut headless);
    assert!(!harness.get_split_dragging(), "let go");
    assert_eq!(
        harness.get_last_resize(),
        START + 50.0,
        "`resized` says where"
    );

    // Past the side panel's minimum it stops, and coming back it follows the pointer again from where it was held.
    drag(&mut headless, START + 50.0, &[TOTAL - 20.0, START + 100.0]);
    assert_eq!(
        harness.get_split_actual(),
        START + 100.0,
        "back under the pointer after the limit"
    );
    // Held with the pointer gone past the limit, the line stays `ink-faint`; let go off it, it is `line` again, and
    // `ink-faint` once more under the pointer.
    headless.press(START + 100.0 + LINE / 2.0, SPLIT_MID);
    settle(&mut headless);
    headless.sweep(
        (START + 100.0 + LINE / 2.0, SPLIT_MID),
        (TOTAL - 20.0, SPLIT_MID),
        DRAG_STEPS,
    );
    headless.wait(COLOUR);
    assert_eq!(
        line_at(&headless, HIGH),
        INK_FAINT,
        "dragged, the line is `ink-faint`"
    );
    headless.release(TOTAL - 20.0, SPLIT_MID);
    settle(&mut headless);
    assert_eq!(
        harness.get_split_actual(),
        HIGH,
        "the side panel keeps `side-panel-min`"
    );
    headless.wait(COLOUR);
    assert_eq!(
        line_at(&headless, HIGH),
        LINE_COLOUR,
        "let go, it is `line` again"
    );
    headless.hover(HIGH + LINE / 2.0, SPLIT_MID);
    headless.wait(COLOUR);
    assert_eq!(
        line_at(&headless, HIGH),
        INK_FAINT,
        "hovered, the line is `ink-faint`"
    );
    drag(&mut headless, HIGH, &[20.0]);
    assert_eq!(
        harness.get_split_actual(),
        LOW,
        "the side panel stops at `side-panel-max`"
    );

    // The keyboard: the splitter is the first Tab stop.
    let before = harness.get_resizes();
    headless.press_key(Key::Tab);
    settle(&mut headless);
    headless.press_key(Key::RightArrow);
    settle(&mut headless);
    assert_eq!(
        harness.get_split_actual(),
        LOW + STEP,
        "→ moves it by `splitter-step`"
    );
    headless.press_key(Key::End);
    settle(&mut headless);
    assert_eq!(harness.get_split_actual(), HIGH, "End: the far limit");
    headless.press_key(Key::Home);
    settle(&mut headless);
    assert_eq!(harness.get_split_actual(), LOW, "Home: the near limit");
    headless.press_key(Key::Return);
    settle(&mut headless);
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

    // A double click restores the default too.
    // Only inside the hit area, `splitter-hit` around the line.
    headless.press_key(Key::Home);
    settle(&mut headless);
    headless.double_click(LOW + OUTSIDE_HIT, SPLIT_MID);
    settle(&mut headless);
    assert_eq!(
        harness.get_split_actual(),
        LOW,
        "outside the hit area a double click does nothing"
    );
    headless.double_click(LOW + INSIDE_HIT, SPLIT_MID);
    settle(&mut headless);
    assert_eq!(
        harness.get_split_actual(),
        DEFAULT,
        "a double click restores the default"
    );

    // A vertical splitter: a click does not take the focus (↓ still goes to the first splitter, which ignores it);
    // Tab does, and ↓ ↑ move it by `splitter-step`; a drag moves it along y within the first pane's own limits.
    headless.click(V_MID, V_START + LINE / 2.0);
    settle(&mut headless);
    headless.press_key(Key::DownArrow);
    settle(&mut headless);
    assert_eq!(
        harness.get_vsplit_actual(),
        V_START,
        "a click does not take the focus"
    );
    headless.press_key(Key::Home);
    settle(&mut headless);
    assert_eq!(
        harness.get_split_actual(),
        LOW,
        "the first splitter kept it"
    );
    headless.press_key(Key::Tab);
    settle(&mut headless);
    headless.press_key(Key::DownArrow);
    settle(&mut headless);
    assert_eq!(
        harness.get_vsplit_actual(),
        V_START + STEP,
        "↓ moves a vertical splitter by `splitter-step`"
    );
    headless.press_key(Key::UpArrow);
    settle(&mut headless);
    assert_eq!(harness.get_vsplit_actual(), V_START, "↑ moves it back");
    let on_v = |y: f32| (V_MID, y + LINE / 2.0);
    headless.press(on_v(V_START).0, on_v(V_START).1);
    settle(&mut headless);
    headless.sweep(on_v(V_START), on_v(V_START + 12.0), DRAG_STEPS);
    settle(&mut headless);
    assert_eq!(
        harness.get_vsplit_actual(),
        V_START + 12.0,
        "a vertical splitter follows the pointer along y"
    );
    headless.sweep(on_v(V_START + 12.0), on_v(110.0), DRAG_STEPS);
    settle(&mut headless);
    assert_eq!(
        harness.get_vsplit_actual(),
        V_HIGH,
        "the first pane stops at `max-before`"
    );
    headless.sweep(on_v(110.0), on_v(2.0), DRAG_STEPS);
    settle(&mut headless);
    assert_eq!(harness.get_vsplit_actual(), V_LOW, "and at `min-before`");
    headless.release(on_v(2.0).0, on_v(2.0).1);
    settle(&mut headless);

    // Disabled: faded, no focus, no pointer. The focus goes back to the first splitter before the vertical one is
    // disabled, so that the next Tab would reach it.
    headless.press_key_with(Key::Shift, Key::Tab);
    settle(&mut headless);
    let v_line = |headless: &Headless| headless.pixel(V_MID as usize, V_LOW as usize);
    headless.hover(V_MID, SPLIT_MID + 40.0);
    headless.wait(COLOUR);
    assert_eq!(v_line(&headless), LINE_COLOUR, "the enabled line at rest");
    harness.set_vsplit_enabled(false);
    settle(&mut headless);
    let faded = v_line(&headless);
    assert!(
        faded != LINE_COLOUR && (0..3).all(|channel| faded[channel] < LINE_COLOUR[channel]),
        "a disabled splitter is faded: {faded:?}"
    );
    // Before the drag, which would hand the focus to a splitter that still took it.
    headless.press_key(Key::Tab);
    settle(&mut headless);
    headless.press_key(Key::Return);
    settle(&mut headless);
    assert_eq!(
        (harness.get_last_id().as_str(), harness.get_activations()),
        ("alpha", 1),
        "Tab goes past a disabled splitter, to the toolbar's Alpha"
    );
    headless.drag(on_v(V_LOW), on_v(V_LOW + 20.0), DRAG_STEPS);
    settle(&mut headless);
    assert_eq!(
        harness.get_vsplit_actual(),
        V_LOW,
        "a disabled splitter takes no pointer"
    );

    // The screen sets it without `resized`; a smaller total keeps the side panel's minimum, and the position comes
    // back when the room does.
    let before = harness.get_resizes();
    harness.set_split_position(START);
    settle(&mut headless);
    assert_eq!(
        harness.get_split_actual(),
        START,
        "the screen sets the position"
    );
    harness.set_split_total(500.0);
    settle(&mut headless);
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
    settle(&mut headless);
    assert_eq!(
        harness.get_split_actual(),
        START,
        "and comes back with the room"
    );
    harness.set_split_total(CRAMPED);
    settle(&mut headless);
    assert_eq!(
        harness.get_split_actual(),
        TABLE_MIN,
        "when both minimums do not fit, the first pane keeps its own"
    );
    harness.set_split_total(TOTAL);
    settle(&mut headless);
    assert_eq!(
        harness.get_resizes(),
        before,
        "no `resized` for the screen's changes"
    );

    // ToolBar: `toolbar` tall; at the window's width every item shows.
    let bar_mid = harness.get_bar_y() + TOOLBAR / 2.0;
    assert_eq!(
        harness.get_bar_height(),
        TOOLBAR,
        "a toolbar is `toolbar` tall"
    );
    assert_eq!(harness.get_bar_shown(), 5, "every item shows");
    assert!(!harness.get_bar_overflowing(), "no «⋯»");
    // The separator item is a `BarSeparator`: a 1 × 16 `line` centred on the bar, `group-gap` / 2 after Beta.
    let bar_y = harness.get_bar_y();
    let separator =
        |dx: f32, y: f32| headless.pixel((SEPARATOR_LINE_X + dx) as usize, (bar_y + y) as usize);
    let bar_ground = separator(0.0, 2.0);
    assert_eq!(
        separator(0.0, TOOLBAR / 2.0),
        LINE_COLOUR,
        "the separator's line"
    );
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
    assert_eq!(separator(0.0, SEPARATOR_TOP), LINE_COLOUR, "from its top");
    // The room after the line: the hover fill of the toggle that follows starts `group-gap` / 2 past it.
    let toggle_x = SEPARATOR_LINE_X + GROUP / 2.0 + LINE;
    headless.hover(toggle_x + BUTTON / 2.0, bar_mid);
    headless.wait(COLOUR);
    let fill_start = (1..BUTTON as usize)
        .find(|&dx| headless.pixel(SEPARATOR_LINE_X as usize + dx, bar_mid as usize) != bar_ground);
    assert_eq!(
        fill_start,
        Some((LINE + GROUP / 2.0) as usize),
        "`group-gap` / 2 of room after the toolbar's separator"
    );
    headless.hover(SEPARATOR_LINE_X, bar_y - 4.0);
    headless.wait(COLOUR);

    // Narrower, the last ones fold; the separator does not end the row.
    harness.set_bar_width(BAR_TWO);
    settle(&mut headless);
    assert_eq!(
        harness.get_bar_shown(),
        2,
        "Alpha and Beta show, the rest fold"
    );
    assert!(harness.get_bar_overflowing(), "the «⋯» shows");

    // A click on Beta; then → reaches the «⋯» (the walk skips the folded items), ↓ opens it on Gamma, the first folded
    // item (the separator is skipped), and Enter flips the toggle in its row of the model.
    headless.click(PAD + BUTTON + GAP + BUTTON / 2.0, bar_mid);
    settle(&mut headless);
    assert_eq!(
        (harness.get_last_id().as_str(), harness.get_activations()),
        ("beta", 2),
        "a click on a button item"
    );
    headless.press_key(Key::RightArrow);
    settle(&mut headless);
    headless.press_key(Key::DownArrow);
    settle(&mut headless);
    headless.wait(FADE);
    settle(&mut headless);
    headless.press_key(Key::Return);
    headless.wait(MENU_FADE);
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

    // The menu gave the focus back to «⋯»: ↓ opens it again, ↓ goes to Delta, Enter chooses it.
    headless.press_key(Key::DownArrow);
    settle(&mut headless);
    headless.wait(FADE);
    settle(&mut headless);
    headless.press_key(Key::DownArrow);
    settle(&mut headless);
    headless.press_key(Key::Return);
    headless.wait(MENU_FADE);
    assert_eq!(
        (harness.get_last_id().as_str(), harness.get_activations()),
        ("delta", 3),
        "a folded button is chosen from the «⋯» menu"
    );

    // Wide again, every item is back, and a click on the toggle in the bar flips it off.
    harness.set_bar_width(WIDTH as f32);
    settle(&mut headless);
    assert_eq!(harness.get_bar_shown(), 5, "every item is back");
    let gamma_x = PAD + BUTTON + GAP + BUTTON + SEPARATOR;
    headless.click(gamma_x + MORE / 2.0, bar_mid);
    settle(&mut headless);
    assert_eq!(
        (harness.get_last_checked(), harness.get_toggles()),
        (false, 2),
        "a click on the toggle in the bar"
    );
    assert!(!harness.get_gamma_checked(), "its row of the model follows");

    // Too narrow for any item: the «⋯» alone.
    harness.set_bar_width(BAR_NONE);
    settle(&mut headless);
    assert_eq!(harness.get_bar_shown(), 0, "every item folds");
    assert!(harness.get_bar_overflowing(), "the «⋯» stays");

    // PanelHeader: `tabbar` tall; an options menu alone keeps the «⋯», at the header's end.
    let header_mid = harness.get_header_y() + TABBAR / 2.0;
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
    // Its options menu opens aligned on the «⋯»'s right edge.
    let menu_y = (harness.get_header_y() + TABBAR + 14.0) as usize;
    let probes = |headless: &Headless| {
        (
            headless.pixel((HEADER_MORE_END - MENU_PROBE) as usize, menu_y),
            headless.pixel((HEADER_MORE_END + MENU_PROBE) as usize, menu_y),
        )
    };
    let closed = probes(&headless);
    headless.click(HEADER - PAD - MORE_SM / 2.0, header_mid);
    settle(&mut headless);
    headless.wait(FADE);
    settle(&mut headless);
    let open = probes(&headless);
    assert!(
        open.0 != closed.0 && open.1 == closed.1,
        "a panel header's menu lines up on its button's right edge"
    );
    headless.press_key(Key::DownArrow);
    settle(&mut headless);
    headless.press_key(Key::Return);
    headless.wait(MENU_FADE);
    assert_eq!(
        harness.get_header_chosen().as_str(),
        "style",
        "`more-activated` for an option"
    );

    // StatusBar: `statusbar` tall; at the window's width every text is whole. (The menu above has faded first.)
    headless.wait(FADE);
    let status_mid = harness.get_status_y() + STATUSBAR / 2.0;
    assert_eq!(
        harness.get_status_height(),
        STATUSBAR,
        "a status bar is `statusbar` tall"
    );
    assert!(
        !harness.get_first_cut() && !harness.get_later_cut() && !harness.get_never_cut(),
        "every text is whole"
    );
    let natural = harness.get_status_natural();
    let first = harness.get_first_width();
    let later = harness.get_later_width();
    let never = harness.get_never_width();
    assert!(
        first > ITEM_MIN + 50.0,
        "the first text is long enough to shorten: {first}"
    );
    // The stretching gap parts the groups: the right one ends `panel-pad` from the bar's end.
    assert!(
        near(
            harness.get_never_x() + never,
            harness.get_status_width() - PAD
        ),
        "the right group sits at the bar's end"
    );
    // A `statusbar` separator: a 1 × 12 `line` centred on the bar, `statusbar-gap` after the item before it.
    let status_y = harness.get_status_y();
    let line_x = (harness.get_separator_x() + STATUS_GAP + LINE / 2.0) as usize;
    let status_ground = headless.pixel(line_x, (status_y + 1.0) as usize);
    assert_eq!(
        headless.pixel(line_x, status_mid as usize),
        LINE_COLOUR,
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

    // A little short: only the `first` text gives way.
    harness.set_status_width(natural - 50.0);
    settle(&mut headless);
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

    // Shorter: the first text is at its minimum, the later one gives way, the unit stays whole.
    harness.set_status_width(natural - (first - ITEM_MIN) - 30.0);
    settle(&mut headless);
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

    // The cut text says itself whole in its tooltip, which opens above the bar.
    let tip_x = (PAD + ITEM_MIN / 2.0) as usize;
    let above = |headless: &Headless| headless.pixel(tip_x, (status_y - 6.0) as usize);
    let below = |headless: &Headless| headless.pixel(tip_x, (status_y + STATUSBAR + 4.0) as usize);
    let (above_before, below_before) = (above(&headless), below(&headless));
    headless.hover(PAD + ITEM_MIN / 2.0, status_mid);
    settle(&mut headless);
    headless.wait(AFTER_DELAY);
    settle(&mut headless);
    assert!(
        harness.get_first_tooltip(),
        "a cut status text says itself in the tooltip"
    );
    assert!(
        above(&headless) != above_before && below(&headless) == below_before,
        "the status bar's tooltip opens above it"
    );

    // The live state is a button: the ghost button's hover and press fills, a click, Enter, Space, a Tab stop.
    let live_x = PAD + ITEM_MIN + SEPARATOR_STATUS + (later - 30.0) + SEPARATOR_STATUS;
    let fill_at =
        |headless: &Headless| headless.pixel(live_x.ceil() as usize + 1, status_mid as usize);
    let rest = fill_at(&headless);
    // The separator before the button: one line, and the hover fill starts `statusbar-gap` past it.
    let row = |headless: &Headless, x: usize| headless.pixel(x, status_mid as usize);
    let lines: Vec<usize> = ((live_x - SEPARATOR_STATUS - 1.0) as usize..live_x as usize)
        .filter(|&x| row(&headless, x) == LINE_COLOUR)
        .collect();
    assert_eq!(lines.len(), 1, "one line before «Live»: {lines:?}");
    headless.hover(live_x + 10.0, status_mid);
    headless.wait(COLOUR);
    let hovered = fill_at(&headless);
    assert_eq!(
        (lines[0] + 1..live_x as usize + 10).find(|&x| row(&headless, x) != status_ground),
        Some(lines[0] + (LINE + STATUS_GAP) as usize),
        "`statusbar-gap` of room after the status separator"
    );
    headless.press(live_x + 10.0, status_mid);
    headless.wait(COLOUR);
    let pressed = fill_at(&headless);
    assert!(
        hovered != rest && pressed != rest && pressed != hovered,
        "a status button item has the hover and press fills: {rest:?} {hovered:?} {pressed:?}"
    );
    headless.release(live_x + 10.0, status_mid);
    settle(&mut headless);
    assert_eq!(
        harness.get_live_clicks(),
        1,
        "a click on a status button item"
    );
    headless.press_key(Key::Return);
    settle(&mut headless);
    assert_eq!(harness.get_live_clicks(), 2, "Enter on it");
    headless.press_key(Key::Tab);
    settle(&mut headless);
    headless.press_key_with(Key::Shift, Key::Tab);
    settle(&mut headless);
    headless.press_key(Key::Space);
    settle(&mut headless);
    assert_eq!(
        harness.get_live_clicks(),
        3,
        "Space on it, back by Shift+Tab: a Tab stop"
    );

    // A toolbar's own children: `group-gap` after the items, `tool-gap` apart, centred on the bar's height.
    let kids_y = harness.get_kids_y();
    harness.set_kids_width(KIDS_GIVING);
    settle(&mut headless);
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
    harness.set_kids_width(KIDS_TIGHT);
    settle(&mut headless);
    assert!(
        near(harness.get_wide_child_width(), CHILD_MIN) && harness.get_kids_shown() == 1,
        "down to their minimum, the item still shown"
    );
    harness.set_kids_width(KIDS_FOLDED);
    settle(&mut headless);
    assert_eq!(harness.get_kids_shown(), 0, "then the item folds");
    // The app menu comes after the folded items: ↓ opens on One, ↓ goes past the separator to About.
    headless.click(PAD + MORE / 2.0, kids_y + TOOLBAR / 2.0);
    settle(&mut headless);
    headless.wait(FADE);
    settle(&mut headless);
    headless.press_key(Key::DownArrow);
    settle(&mut headless);
    headless.press_key(Key::DownArrow);
    settle(&mut headless);
    headless.press_key(Key::Return);
    headless.wait(MENU_FADE);
    assert_eq!(
        harness.get_kids_chosen().as_str(),
        "about",
        "`more-entries` follow the folded items in the «⋯» menu"
    );
}
