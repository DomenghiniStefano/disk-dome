//! ActionProgress off screen (`crates/ui/ui/components/action-progress.slint`), on the test window
//! `KitActionProgressHarness`: no room taken while nothing runs; one operation says what it does, several «{n}
//! operations», the 48 × 4 bar and percentage weighted by size and waiting while a whole is unknown; the tooltip lists
//! each; the item is one Tab stop; a click, Enter or Space opens the popup 360 wide, `popup-gap` above the status bar
//! and on the item's right edge, with the focus on its panel, the item staying pressed and no tooltip while it is open;
//! its title, rows and closing sentence; Tab walks the «Stop» buttons, which say which operation, and Shift+Tab from
//! the panel reaches the last; Esc and a click outside close it and, past its fade, give the focus back to the item;
//! a row leaves with its operation and the popup with the last one, a stopping one's «Stop» gone, even from the focus,
//! which goes to the panel (Esc still closes it), as it does when the focused «Stop»'s row leaves; a whole not known
//! shows the bytes done; the time left in seconds, minutes, and past an hour hours and minutes; taller than the window, it scrolls to the focused «Stop»; a narrow
//! window cuts the label first; Italian words; a screen reader hears a button with its value and description, and
//! each «Stop» described by what it stops.

#![cfg(feature = "kit")]

use std::rc::Rc;

use diskdome_ui::generated::{
    KitActionProgressHarness, Operation, OperationKind, OperationState, Theme,
};
use diskdome_ui::{design_system, operations};
use dome_ui_headless::Headless;
use dome_ui_headless::access::named;
use dome_ui_headless::pixels::{over, rgba};
use dome_ui_headless::waits::{PAST_BASE, PAST_FAST, PAST_TOOLTIP_DELAY};
use i_slint_backend_testing::{AccessibleRole, ElementHandle, ElementQuery};
use slint::platform::{Key, PointerEventButton};
use slint::{ComponentHandle, Model, ModelRc, VecModel};

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// A window where the status bar's left text has given way down to its least and the item's label must too.
const NARROW: u32 = 360;
/// Narrower than the status bar's least: the item stops at its own least.
const TIGHT: u32 = 160;
/// `statusbar-item-min-w`: the item never gets shorter than this with its bar beside it.
const ITEM_MIN: f32 = 48.0;
/// `table_cells::GIB` as an operation's `f32` bytes.
const GIB: f32 = diskdome_ui::table_cells::GIB as f32;
/// The popup is 360 wide and 4 px (`popup-gap`) above the status bar.
const POPUP_W: f32 = 360.0;
const POPUP_GAP: f32 = 4.0;
/// How much the popup's shadow may still darken the item under it, per channel; `state-hover` is 9 away.
const SHADOW_TOLERANCE: u8 = 3;
/// The popup's hairline edge: its fill starts one pixel in.
const EDGE: f32 = 1.0;
/// The item's bar is 48 × 4. Probes on its middle row, well inside its fill and its track.
const BAR_W: f32 = 48.0;
const BAR_MID: f32 = 2.0;
const BAR_THICKNESS: f32 = 4.0;
const BAR_PROBE: f32 = 6.0;
/// Enough operations to be taller than the window.
const MANY: i32 = 14;

/// The item as a screen reader finds it: the one button that opens a popup (none while nothing runs).
fn item(harness: &KitActionProgressHarness) -> Option<ElementHandle> {
    ElementQuery::from_root(harness)
        .match_descendants()
        .match_accessible_role(AccessibleRole::Button)
        .match_predicate(|button| button.accessible_expandable() == Some(true))
        .find_first()
}

/// What the item says: its name for a screen reader, the text it draws.
fn label(harness: &KitActionProgressHarness) -> String {
    item(harness)
        .and_then(|item| item.accessible_label())
        .unwrap_or_default()
        .to_string()
}

/// What the item's tooltip lists, as a screen reader hears it after the name.
fn tooltip(harness: &KitActionProgressHarness) -> String {
    item(harness)
        .and_then(|item| item.accessible_description())
        .unwrap_or_default()
        .to_string()
}

fn moving(id: i32) -> Operation {
    Operation {
        id,
        kind: OperationKind::Move,
        state: OperationState::Running,
        count: 3,
        target: "D:\\Archive".into(),
        done: 1.2 * GIB,
        total: 4.2 * GIB,
        seconds_left: 125,
        ..Default::default()
    }
}

/// A move to a folder of its own, so that each row has its own name; and that name.
fn going_to(id: i32) -> (Operation, String) {
    let target = format!("D:\\Archive {id}");
    let said = format!("Moving 3 items to {target}");
    (
        Operation {
            target: target.into(),
            ..moving(id)
        },
        said,
    )
}

fn deleting(id: i32) -> Operation {
    Operation {
        id,
        kind: OperationKind::Delete,
        state: OperationState::Running,
        count: 1,
        done: 0.0,
        total: GIB,
        seconds_left: 40,
        ..Default::default()
    }
}

fn scanning(id: i32) -> Operation {
    Operation {
        id,
        kind: OperationKind::Scan,
        state: OperationState::Running,
        subject: "E:".into(),
        done: GIB,
        total: 0.0,
        seconds_left: -1,
        ..Default::default()
    }
}

/// The item's centre, where a click lands.
fn item_centre(harness: &KitActionProgressHarness) -> (f32, f32) {
    let at = harness.get_item_at();
    (
        at.x + harness.get_item_width() / 2.0,
        at.y + harness.get_item_height() / 2.0,
    )
}

/// The first and last rows of the popup's fill along column `x`: its top and bottom one pixel in from its edge.
fn raised_rows(headless: &Headless, x: f32, raised: [u8; 4]) -> Option<(usize, usize)> {
    let rows: Vec<usize> = (0..HEIGHT as usize)
        .filter(|&y| headless.pixel(x as usize, y) == raised)
        .collect();
    Some((*rows.first()?, *rows.last()?))
}

/// The test window, shown in English with nothing running, and its operations.
fn open() -> (Headless, KitActionProgressHarness, Rc<VecModel<Operation>>) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitActionProgressHarness::new().expect("the harness compiles");
    // The words are checked in English whatever the PC's language is.
    slint::select_bundled_translation("en").expect("English is the source");
    design_system::install(&harness);
    operations::install(&harness);
    let running = Rc::new(VecModel::<Operation>::default());
    harness.set_operations(ModelRc::from(running.clone()));
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness, running)
}

/// `open()` with a move and a deletion running.
fn two_running() -> (Headless, KitActionProgressHarness, Rc<VecModel<Operation>>) {
    let (mut headless, harness, running) = open();
    running.push(moving(1));
    running.push(deleting(2));
    headless.wait(PAST_BASE);
    (headless, harness, running)
}

/// `two_running()` with the keyboard on the item, reached by Tab from the content: where a closed popup leaves it.
fn on_the_item() -> (Headless, KitActionProgressHarness, Rc<VecModel<Operation>>) {
    let (mut headless, harness, running) = two_running();
    harness.invoke_focus_content();
    headless.press_key(Key::Tab);
    headless.settle();
    (headless, harness, running)
}

/// `on_the_item()` with the popup opened from the keyboard.
fn popup_open() -> (Headless, KitActionProgressHarness, Rc<VecModel<Operation>>) {
    let (mut headless, harness, running) = on_the_item();
    headless.press_key(Key::Space);
    headless.settle();
    (headless, harness, running)
}

/// `popup_open()` after the move ended: the popup over the deletion alone.
fn deletion_in_popup() -> (Headless, KitActionProgressHarness, Rc<VecModel<Operation>>) {
    let (mut headless, harness, running) = popup_open();
    running.remove(0);
    headless.settle();
    (headless, harness, running)
}

/// A click on the item, which opens its popup.
fn click_item(headless: &mut Headless, harness: &KitActionProgressHarness) {
    let (x, y) = item_centre(harness);
    headless.click(x, y);
    headless.settle();
}

#[test]
fn nothing_running_takes_no_room_and_opens_nothing() {
    let (mut headless, harness, _running) = open();
    assert_eq!(harness.get_item_width(), 0.0, "no room while nothing runs");
    headless.click(WIDTH as f32 - 200.0, HEIGHT as f32 - 10.0);
    headless.settle();
    assert!(!harness.get_popup_open());
}

#[test]
fn one_operation_says_what_it_does_with_its_percentage_and_bar() {
    let (mut headless, harness, running) = open();
    running.push(moving(1));
    headless.wait(PAST_BASE);
    assert_eq!(label(&harness), "Moving 3 items to D:\\Archive");
    let summary = harness.get_summary();
    assert!(summary.known);
    assert_eq!(summary.percent_text, "28.6%", "1.2 of 4.2 GB");
    assert_eq!(tooltip(&harness), "Moving 3 items to D:\\Archive · 28.6%");
    let theme = harness.global::<Theme>();
    let bar = harness.get_bar_at();
    let bar_y = (bar.y + BAR_MID) as usize;
    let fill_x = (bar.x + BAR_PROBE) as usize;
    let accent = rgba(theme.get_accent());
    let track = rgba(theme.get_bar_track());
    // Its rows of fill down its column, its columns of fill and track along its middle row.
    assert_eq!(
        (0..HEIGHT as usize)
            .filter(|&y| headless.pixel(fill_x, y) == accent)
            .count(),
        BAR_THICKNESS as usize,
        "the bar is 4 thick"
    );
    assert_eq!(
        (0..WIDTH as usize)
            .filter(|&x| [accent, track].contains(&headless.pixel(x, bar_y)))
            .count(),
        BAR_W as usize,
        "the bar is 48 long"
    );
    assert_eq!(
        headless.pixel((bar.x + BAR_PROBE) as usize, bar_y),
        rgba(theme.get_accent()),
        "the bar's fill"
    );
    assert_eq!(
        headless.pixel((bar.x + BAR_W - BAR_PROBE) as usize, bar_y),
        rgba(theme.get_bar_track()),
        "the bar's track past 28.6%"
    );
}

#[test]
fn several_operations_say_their_number_weighted_by_size_and_the_tooltip_lists_each() {
    let (mut headless, harness, running) = open();
    running.push(moving(1));
    headless.wait(PAST_BASE);
    running.push(deleting(2));
    headless.settle();
    assert_eq!(label(&harness), "2 operations");
    assert_eq!(
        harness.get_summary().percent_text,
        "23.1%",
        "1.2 of 5.2 GB, not the average of 28.6% and 0%"
    );
    assert_eq!(
        tooltip(&harness),
        "Moving 3 items to D:\\Archive · 28.6%\nDeleting 1 item permanently · 0.0%"
    );
}

#[test]
fn a_whole_not_known_leaves_the_item_without_a_percentage() {
    let (mut headless, harness, running) = two_running();
    running.push(scanning(3));
    headless.settle();
    assert_eq!(label(&harness), "3 operations");
    assert!(!harness.get_summary().known, "one whole is not known");
    assert_eq!(harness.get_summary().percent_text, "");
    assert_eq!(
        tooltip(&harness),
        "Moving 3 items to D:\\Archive · 28.6%\nDeleting 1 item permanently · 0.0%\nAnalysis of E:"
    );
}

#[test]
fn a_screen_reader_hears_a_button_that_opens_a_popup() {
    let (_headless, harness, _running) = two_running();
    let item = named(&harness, "2 operations", AccessibleRole::Button);
    assert_eq!(item.len(), 1, "the item is one button");
    assert_eq!(item[0].accessible_value().as_deref(), Some("23.1%"));
    assert_eq!(item[0].accessible_expandable(), Some(true));
    assert_eq!(item[0].accessible_expanded(), Some(false));
    assert_eq!(
        item[0].accessible_description().as_deref(),
        Some("Moving 3 items to D:\\Archive · 28.6%\nDeleting 1 item permanently · 0.0%"),
        "its tooltip as description"
    );
}

#[test]
fn the_item_is_one_tab_stop() {
    let (mut headless, harness, _running) = two_running();
    harness.invoke_focus_content();
    headless.press_key(Key::Tab);
    headless.settle();
    assert!(harness.get_item_focused(), "Tab reaches the item");
    headless.press_key(Key::Tab);
    headless.settle();
    assert!(
        !harness.get_item_focused() && harness.get_content_focused(),
        "one Tab stop: the next Tab goes round to the content"
    );
}

#[test]
fn the_tooltip_shows_on_rest_and_keeps_quiet_while_the_popup_is_open() {
    let (mut headless, harness, _running) = two_running();
    let (item_x, item_y) = item_centre(&harness);
    headless.hover(item_x, item_y);
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
    assert!(harness.get_tooltip_shown(), "the tooltip on rest");

    // Opened from the keyboard with the pointer resting on the item: no press puts the tooltip away, the popup does.
    // (A click cannot show it: its press dismisses the tooltip, and the pointer never reaches the item under a popup.)
    harness.invoke_focus_content();
    headless.press_key(Key::Tab);
    headless.press_key(Key::Return);
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert!(harness.get_popup_open(), "Enter opens");
    assert!(
        !harness.get_tooltip_shown(),
        "no tooltip while the popup is open"
    );
}

#[test]
fn a_click_opens_the_popup_with_the_focus_on_itself() {
    let (mut headless, harness, _running) = on_the_item();
    let item = named(&harness, "2 operations", AccessibleRole::Button);
    click_item(&mut headless, &harness);
    assert!(harness.get_popup_open(), "a click opens");
    assert!(!harness.get_tooltip_shown(), "no tooltip over the popup");
    assert!(!harness.get_item_focused(), "the popup holds the focus");
    assert_eq!(item[0].accessible_expanded(), Some(true));
}

#[test]
fn the_popup_lists_each_operation_with_its_stop_bar_and_numbers() {
    let (mut headless, harness, _running) = on_the_item();
    click_item(&mut headless, &harness);
    assert_eq!(
        named(&harness, "Running operations", AccessibleRole::Groupbox).len(),
        1
    );
    assert_eq!(
        named(
            &harness,
            "Moving 3 items to D:\\Archive",
            AccessibleRole::Groupbox
        )
        .len(),
        1,
        "one row per operation"
    );
    assert_eq!(named(&harness, "Stop", AccessibleRole::Button).len(), 2);
    assert_eq!(
        named(&harness, "Stop", AccessibleRole::Button)[0]
            .accessible_description()
            .as_deref(),
        Some("Moving 3 items to D:\\Archive"),
        "«Stop» is described by what it stops"
    );
    assert_eq!(
        ElementHandle::find_by_accessible_label(&harness, "Running").count(),
        1,
        "the popup's title"
    );
    assert_eq!(
        ElementHandle::find_by_accessible_label(
            &harness,
            "When they end a notice appears in the bottom right. You can keep working."
        )
        .count(),
        1,
        "the closing sentence"
    );
    let row_bar = named(
        &harness,
        "Moving 3 items to D:\\Archive",
        AccessibleRole::ProgressIndicator,
    );
    assert_eq!(row_bar.len(), 1, "the row's bar");
    assert_eq!(
        row_bar[0].accessible_value().as_deref(),
        Some("1.20 of 4.20 GB")
    );
    assert_eq!(
        ElementHandle::find_by_accessible_label(&harness, "1.20 of 4.20 GB · 28.6%").count(),
        1,
        "the row's numbers"
    );
    assert_eq!(
        ElementHandle::find_by_accessible_label(&harness, "3 minutes left").count(),
        1,
        "125 s left, said in whole minutes"
    );
    assert_eq!(
        ElementHandle::find_by_accessible_label(&harness, "40 seconds left").count(),
        1
    );
}

#[test]
fn the_popup_is_360_wide_above_the_status_bar_on_the_items_right_edge() {
    let (mut headless, harness, _running) = on_the_item();
    click_item(&mut headless, &harness);
    headless.wait(PAST_BASE);
    let theme = harness.global::<Theme>();
    let item_at = harness.get_item_at();
    let right = item_at.x + harness.get_item_width();
    let raised = rgba(theme.get_raised());
    let (top, bottom) =
        raised_rows(&headless, right - POPUP_W / 2.0, raised).expect("the popup is drawn");
    assert_eq!(
        bottom as f32,
        item_at.y - POPUP_GAP - EDGE - 1.0,
        "the popup's last row of fill, `popup-gap` above the status bar"
    );
    let middle = (top + bottom) / 2;
    assert_eq!(
        headless.pixel((right - EDGE - 1.0) as usize, middle),
        raised,
        "the popup's fill reaches the item's right edge"
    );
    assert_ne!(headless.pixel(right as usize, middle), raised);
    assert_eq!(
        headless.pixel((right - POPUP_W + EDGE) as usize, middle),
        raised,
        "360 wide"
    );
    assert_ne!(
        headless.pixel((right - POPUP_W - 1.0) as usize, middle),
        raised
    );
}

#[test]
fn the_item_stays_pressed_while_its_popup_is_open() {
    let (mut headless, harness, _running) = on_the_item();
    click_item(&mut headless, &harness);
    headless.wait(PAST_BASE);
    let theme = harness.global::<Theme>();
    let item_at = harness.get_item_at();
    // Low in the item, under the popup's shadow, which darkens its top a little.
    let held = headless.pixel(
        (item_at.x + EDGE) as usize,
        (item_at.y + harness.get_item_height() - 2.0 * EDGE) as usize,
    );
    // `state-press` over the status bar's `bg`.
    let pressed = over(rgba(theme.get_state_press()), rgba(theme.get_bg()));
    assert!(
        held.iter()
            .zip(pressed.iter())
            .all(|(got, want)| got.abs_diff(*want) <= SHADOW_TOLERANCE),
        "the item stays pressed while its popup is open ({held:?} against {pressed:?})"
    );
}

#[test]
fn escape_closes_the_popup_and_gives_the_focus_back() {
    let (mut headless, harness, _running) = on_the_item();
    click_item(&mut headless, &harness);
    headless.press_key(Key::Escape);
    headless.settle();
    assert!(!harness.get_popup_open(), "Esc closes");
    // The popup fades out (`Motion.fast`), then closes and gives the focus back.
    headless.wait(PAST_FAST);
    headless.settle();
    assert!(harness.get_item_focused(), "the focus is back on the item");
}

#[test]
fn enter_opens_the_popup_and_tab_walks_its_stop_buttons() {
    let (mut headless, harness, _running) = on_the_item();
    headless.press_key(Key::Return);
    headless.settle();
    assert!(harness.get_popup_open(), "Enter opens");
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(harness.get_said(), "", "a second Enter stops nothing");
    headless.press_key(Key::Tab);
    headless.press_key(Key::Space);
    headless.settle();
    assert_eq!(harness.get_said(), "stop 1");
    headless.press_key(Key::Tab);
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(harness.get_said(), "stop 2");
}

/// The panel holds the focus when it opens: Shift+Tab goes round to the last «Stop», as Tab goes to the first.
#[test]
fn shift_tab_from_the_popup_reaches_the_last_stop() {
    let (mut headless, harness, _running) = popup_open();
    headless.press_key(Key::Backtab);
    headless.press_key(Key::Space);
    headless.settle();
    assert_eq!(harness.get_said(), "stop 2");
}

#[test]
fn a_click_on_stop_asks_and_leaves_the_popup_open() {
    let (mut headless, harness, _running) = popup_open();
    let stops = named(&harness, "Stop", AccessibleRole::Button);
    stops[0].mock_single_click(PointerEventButton::Left);
    headless.settle();
    assert_eq!(harness.get_said(), "stop 1", "a click on the first «Stop»");
    assert!(
        harness.get_popup_open(),
        "«Stop» only asks: the popup stays"
    );
}

#[test]
fn a_click_outside_closes_the_popup_and_gives_the_focus_back() {
    let (mut headless, harness, _running) = popup_open();
    headless.click(WIDTH as f32 / 2.0, HEIGHT as f32 / 4.0);
    headless.settle();
    assert!(!harness.get_popup_open(), "a click outside closes");
    headless.wait(PAST_FAST);
    headless.settle();
    assert!(
        harness.get_item_focused(),
        "past the fade, the focus is back on the item"
    );
}

#[test]
fn space_opens_the_popup_and_a_stopping_operation_loses_its_stop() {
    let (mut headless, harness, running) = on_the_item();
    headless.press_key(Key::Space);
    headless.settle();
    assert!(harness.get_popup_open(), "Space opens");
    let mut first = moving(1);
    first.state = OperationState::Stopping;
    running.set_row_data(0, first);
    headless.settle();
    assert_eq!(
        ElementHandle::find_by_accessible_label(&harness, "Stopping…").count(),
        1
    );
    headless.press_key(Key::Tab);
    headless.press_key(Key::Space);
    headless.settle();
    assert_eq!(
        harness.get_said(),
        "stop 2",
        "the stopping one has no «Stop»"
    );
}

#[test]
fn a_row_leaves_with_its_operation_and_the_popup_stays() {
    let (mut headless, harness, running) = popup_open();
    // As the screen ends an operation the user stopped: stopping first, the keyboard on the other's «Stop».
    let mut first = moving(1);
    first.state = OperationState::Stopping;
    running.set_row_data(0, first);
    headless.settle();
    headless.press_key(Key::Tab);
    headless.settle();
    running.remove(0);
    headless.settle();
    assert!(harness.get_popup_open());
    assert_eq!(label(&harness), "Deleting 1 item permanently");
    assert!(
        named(
            &harness,
            "Moving 3 items to D:\\Archive",
            AccessibleRole::Groupbox
        )
        .is_empty(),
        "the ended row left"
    );
}

/// Its «Stop» goes, so a screen reader and the keyboard never reach it, even from the focus it held: Space there
/// stops nothing again.
#[test]
fn a_stopping_operations_stop_is_out_of_reach() {
    let (mut headless, harness, running) = popup_open();
    let enabled_stops = |harness: &KitActionProgressHarness| {
        named(harness, "Stop", AccessibleRole::Button)
            .iter()
            .filter(|stop| stop.accessible_enabled() == Some(true))
            .count()
    };
    assert_eq!(enabled_stops(&harness), 2);
    headless.press_key(Key::Tab);
    headless.settle();
    let mut first = moving(1);
    first.state = OperationState::Stopping;
    running.set_row_data(0, first);
    headless.settle();
    assert_eq!(
        enabled_stops(&harness),
        1,
        "the stopping one's «Stop» is gone"
    );
    headless.press_key(Key::Space);
    headless.settle();
    assert_eq!(
        harness.get_said(),
        "",
        "Space on the «Stop» that held the focus stops nothing"
    );
}

/// The «Stop» that held the focus goes when its operation stops; the panel takes the focus back, so Esc still closes
/// the popup (Slint gives the keys of a hidden element to nothing).
#[test]
fn esc_closes_the_popup_after_the_focused_stop_went() {
    let (mut headless, harness, running) = popup_open();
    headless.press_key(Key::Tab);
    headless.settle();
    let mut first = moving(1);
    first.state = OperationState::Stopping;
    running.set_row_data(0, first);
    headless.settle();
    headless.press_key(Key::Escape);
    headless.settle();
    assert!(!harness.get_popup_open(), "Esc closes");
}

/// The operation whose «Stop» holds the focus ends and the screen removes its row, the «Stop» with it: the panel takes
/// the focus back, so Esc still closes the popup (Slint gives the keys of a removed element to nothing).
#[test]
fn esc_closes_the_popup_after_the_focused_stops_row_left() {
    let (mut headless, harness, running) = popup_open();
    headless.press_key(Key::Tab);
    headless.settle();
    running.remove(0);
    headless.settle();
    headless.press_key(Key::Escape);
    headless.settle();
    assert!(!harness.get_popup_open(), "Esc closes");
}

/// Past an hour, in hours and minutes rounded up (PM pick, as Windows' copy dialog); whole hours alone. 59 min 59 s
/// rounds up to the hour, never «60 minutes».
#[test]
fn a_time_left_above_an_hour_is_said_in_hours_and_minutes() {
    let (mut headless, harness, running) = deletion_in_popup();
    for (seconds, said) in [
        (3599, "1 hour left"),
        (3601, "1 h 1 min left"),
        (5399, "1 h 30 min left"),
        (7200, "2 hours left"),
    ] {
        running.set_row_data(
            0,
            Operation {
                seconds_left: seconds,
                ..deleting(2)
            },
        );
        headless.settle();
        assert_eq!(
            ElementHandle::find_by_accessible_label(&harness, said).count(),
            1,
            "{seconds} s left, said «{said}»"
        );
    }
}

#[test]
fn a_row_with_a_whole_not_known_shows_the_bytes_done() {
    let (mut headless, harness, running) = deletion_in_popup();
    running.push(scanning(3));
    headless.settle();
    assert_eq!(
        ElementHandle::find_by_accessible_label(&harness, "1.00 GB").count(),
        1,
        "the bytes done so far"
    );
}

#[test]
fn a_scan_that_knows_nothing_yet_has_no_line_of_numbers() {
    let (mut headless, harness, running) = deletion_in_popup();
    running.push(Operation {
        done: 0.0,
        ..scanning(3)
    });
    headless.settle();
    let height = |label: &str| {
        named(&harness, label, AccessibleRole::Groupbox)
            .first()
            .map_or(0.0, |row| row.size().height)
    };
    assert!(
        height("Analysis of E:") < height("Deleting 1 item permanently"),
        "no numbers, no line"
    );
}

#[test]
fn the_item_and_its_popup_leave_with_the_last_operation() {
    let (mut headless, harness, running) = deletion_in_popup();
    running.remove(0);
    headless.settle();
    assert!(
        !harness.get_popup_open(),
        "the popup leaves with the last one"
    );
    assert_eq!(harness.get_item_width(), 0.0);
}

#[test]
fn a_popup_taller_than_the_window_scrolls_to_the_focused_stop() {
    let (mut headless, harness, running) = open();
    running.set_vec((1..=MANY).map(|id| going_to(id).0).collect::<Vec<_>>());
    headless.settle();
    harness.invoke_focus_content();
    click_item(&mut headless, &harness);
    let popup = named(&harness, "Running operations", AccessibleRole::Groupbox);
    let popup_h = popup[0].size().height;
    assert!(popup_h < HEIGHT as f32, "the popup fits the window");
    // The panel and its rows in the same coordinates (the popup's own, `docs/slint.md` › Slint 1.19 traps).
    let (popup_top, popup_bottom) = (
        popup[0].absolute_position().y,
        popup[0].absolute_position().y + popup_h,
    );
    for _ in 0..MANY {
        headless.press_key(Key::Tab);
        headless.settle();
    }
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(harness.get_said(), format!("stop {MANY}"));
    // Slint scrolls smoothly: past its glide, the focused «Stop» is in view (Slint brings the element that takes the
    // focus into view, `docs/slint.md` › Slint 1.19 traps) and the first row out of it (a screen reader is offered only
    // the rows in view).
    headless.wait(PAST_BASE);
    let row = |id: i32| named(&harness, &going_to(id).1, AccessibleRole::Groupbox);
    assert_eq!(row(MANY).len(), 1, "the last row is in view");
    let last_stop: Vec<ElementHandle> = named(&harness, "Stop", AccessibleRole::Button)
        .into_iter()
        .filter(|stop| stop.accessible_description().as_deref() == Some(going_to(MANY).1.as_str()))
        .collect();
    assert_eq!(last_stop.len(), 1, "the last «Stop» is in view");
    let stop_bottom = last_stop[0].absolute_position().y + last_stop[0].size().height;
    assert!(
        stop_bottom <= popup_bottom,
        "the focused «Stop» ends at {stop_bottom} in a popup ending at {popup_bottom}"
    );
    assert!(
        row(1)
            .iter()
            .all(|first| first.absolute_position().y + first.size().height <= popup_top),
        "the first row scrolled out"
    );
}

#[test]
fn a_narrow_window_cuts_the_label_and_keeps_the_bar() {
    let (mut headless, harness, running) = open();
    running.set_vec(vec![moving(1)]);
    headless.settle();
    assert!(!harness.get_label_cut(), "the whole label at 960");
    headless.resize(NARROW, HEIGHT);
    headless.settle();
    assert!(harness.get_label_cut(), "cut at {NARROW}");
    assert!(
        harness.get_bar_at().x + BAR_W <= NARROW as f32,
        "the bar stays in the window"
    );
    // Narrower still: the label stops giving way, and the icon, bar and percentage stay whole beside it.
    headless.resize(TIGHT, HEIGHT);
    headless.settle();
    assert!(
        harness.get_item_width() >= ITEM_MIN + BAR_W,
        "the item keeps its bar beside the shortest label: {}",
        harness.get_item_width()
    );
}

#[test]
fn in_italian_the_item_and_its_popup_say_it_in_italian() {
    let (mut headless, harness, running) = open();
    running.push(moving(1));
    headless.settle();
    slint::select_bundled_translation("it").expect("Italian is bundled");
    headless.settle();
    assert_eq!(label(&harness), "Spostamento di 3 elementi in D:\\Archive");
    running.push(deleting(2));
    headless.settle();
    assert_eq!(label(&harness), "2 operazioni");
    click_item(&mut headless, &harness);
    assert_eq!(named(&harness, "Ferma", AccessibleRole::Button).len(), 2);
    assert_eq!(
        ElementHandle::find_by_accessible_label(&harness, "Mancano 3 minuti").count(),
        1
    );
    assert_eq!(
        ElementHandle::find_by_accessible_label(&harness, "1.20 di 4.20 GB · 28.6%").count(),
        1
    );
    headless.press_key(Key::Escape);
    headless.settle();
    slint::select_bundled_translation("en").expect("English is the source");
}
