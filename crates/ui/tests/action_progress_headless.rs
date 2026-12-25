//! ActionProgress off screen (`crates/ui/ui/components/action-progress.slint`), on the test window
//! `KitActionProgressHarness`: no room taken while nothing runs; one operation says what it does, several «{n}
//! operations», the 48 × 4 bar and percentage weighted by size and waiting while a whole is unknown; the tooltip lists
//! each; the item is one Tab stop; a click, Enter or Space opens the popup 360 wide, `popup-gap` above the status bar
//! and on the item's right edge, with the focus on itself, the item staying pressed and no tooltip while it is open;
//! its title, rows and closing sentence; Tab walks the «Stop» buttons, which say which operation; Esc and a click
//! outside close it and give the focus back to the item; a row leaves with its operation and the popup with the last
//! one; a whole not known shows the bytes done; the time left in seconds, minutes and hours; taller than the window,
//! the rows scroll to the focused «Stop»; a narrow window cuts the label first; Italian words; a screen reader hears a
//! button with its value and description, and each «Stop» described by what it stops.

#![cfg(feature = "kit")]

use std::rc::Rc;
use std::time::Duration;

use diskdome_ui::generated::{
    KitActionProgressHarness, Operation, OperationKind, OperationState, Theme,
};
use diskdome_ui::{design_system, operations};
use dome_ui_headless::Headless;
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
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
/// Past `Motion.base`, the bar's ease to a new value.
const AFTER_EASE: Duration = Duration::from_millis(400);
/// Past the popup's fade and slide in (`Motion.fast`), as the table's menu tests wait.
const POPUP_SHOWN: Duration = Duration::from_millis(400);
/// Past `Motion.tooltip-delay` (500 ms), with a margin for a busy CI machine.
const AFTER_DELAY: Duration = Duration::from_millis(700);
/// Enough operations to be taller than the window.
const MANY: i32 = 14;

/// Two turns of the loop: a timer or a change handler is seen in the next one.
fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}

fn rgba(colour: slint::Color) -> [u8; 4] {
    [colour.red(), colour.green(), colour.blue(), colour.alpha()]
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

/// The elements a screen reader finds named `label` with `role`.
fn named(
    harness: &KitActionProgressHarness,
    label: &str,
    role: AccessibleRole,
) -> Vec<ElementHandle> {
    ElementHandle::find_by_accessible_label(harness, label)
        .filter(|element| element.accessible_role() == Some(role))
        .collect()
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

/// One test: the headless platform is installed once per thread.
#[test]
fn action_progress_shows_opens_stops_and_leaves() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitActionProgressHarness::new().expect("the harness compiles");
    // The words are checked in English whatever the PC's language is.
    slint::select_bundled_translation("en").expect("English is the source");
    design_system::install(&harness);
    operations::install(&harness);
    let running = Rc::new(VecModel::<Operation>::default());
    harness.set_operations(ModelRc::from(running.clone()));
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);

    // Nothing running: no room taken, nothing to open.
    assert_eq!(harness.get_item_width(), 0.0, "no room while nothing runs");
    headless.click(WIDTH as f32 - 200.0, HEIGHT as f32 - 10.0);
    settle(&mut headless);
    assert!(!harness.get_popup_open());

    // One operation: what it does, its percentage, its bar.
    running.push(moving(1));
    headless.wait(AFTER_EASE);
    assert_eq!(harness.get_label(), "Moving 3 items to D:\\Archive");
    let summary = harness.get_summary();
    assert!(summary.known);
    assert_eq!(summary.percent_text, "28.6%", "1.2 of 4.2 GB");
    assert_eq!(
        harness.get_tooltip(),
        "Moving 3 items to D:\\Archive · 28.6%"
    );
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

    // Several: «{n} operations», weighted by size; the tooltip lists each.
    running.push(deleting(2));
    settle(&mut headless);
    assert_eq!(harness.get_label(), "2 operations");
    assert_eq!(
        harness.get_summary().percent_text,
        "23.1%",
        "1.2 of 5.2 GB, not the average of 28.6% and 0%"
    );
    assert_eq!(
        harness.get_tooltip(),
        "Moving 3 items to D:\\Archive · 28.6%\nDeleting 1 item permanently · 0.0%"
    );

    // A whole not known yet: the item waits without a percentage.
    running.push(scanning(3));
    settle(&mut headless);
    assert_eq!(harness.get_label(), "3 operations");
    assert!(!harness.get_summary().known, "one whole is not known");
    assert_eq!(harness.get_summary().percent_text, "");
    assert_eq!(
        harness.get_tooltip(),
        "Moving 3 items to D:\\Archive · 28.6%\nDeleting 1 item permanently · 0.0%\nAnalysis of E:"
    );
    running.remove(2);
    settle(&mut headless);

    // A screen reader hears a button with what runs and how far, which opens a popup.
    let item = named(&harness, "2 operations", AccessibleRole::Button);
    assert_eq!(item.len(), 1, "the item is one button");
    assert_eq!(item[0].accessible_value().as_deref(), Some("23.1%"));
    assert_eq!(item[0].accessible_expandable(), Some(true));
    assert_eq!(item[0].accessible_expanded(), Some(false));
    assert_eq!(
        item[0].accessible_description().as_deref(),
        Some(harness.get_tooltip().as_str()),
        "its tooltip as description"
    );

    // One Tab stop: from the content Tab reaches the item, and the next Tab leaves it.
    harness.invoke_focus_content();
    headless.press_key(Key::Tab);
    settle(&mut headless);
    assert!(harness.get_item_focused(), "Tab reaches the item");
    headless.press_key(Key::Tab);
    settle(&mut headless);
    assert!(
        !harness.get_item_focused() && harness.get_content_focused(),
        "one Tab stop: the next Tab goes round to the content"
    );

    // The tooltip on rest.
    let (item_x, item_y) = item_centre(&harness);
    headless.hover(item_x, item_y);
    settle(&mut headless);
    headless.wait(AFTER_DELAY);
    assert!(harness.get_tooltip_shown(), "the tooltip on rest");

    // Opened from the keyboard with the pointer resting on the item: no press puts the tooltip away, the popup does.
    // (A click cannot show it: its press dismisses the tooltip, and the pointer never reaches the item under a popup.)
    harness.invoke_focus_content();
    headless.press_key(Key::Tab);
    headless.press_key(Key::Return);
    settle(&mut headless);
    headless.wait(AFTER_DELAY);
    settle(&mut headless);
    assert!(harness.get_popup_open(), "Enter opens");
    assert!(
        !harness.get_tooltip_shown(),
        "no tooltip while the popup is open"
    );
    headless.press_key(Key::Escape);
    settle(&mut headless);

    // A click opens the popup: no tooltip over it, the focus on the popup itself, not on a «Stop».
    headless.click(item_x, item_y);
    settle(&mut headless);
    assert!(harness.get_popup_open(), "a click opens");
    assert!(!harness.get_tooltip_shown(), "no tooltip over the popup");
    assert!(!harness.get_item_focused(), "the popup holds the focus");
    assert_eq!(item[0].accessible_expanded(), Some(true));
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

    headless.wait(POPUP_SHOWN);
    // Where: on the item's right edge, `popup-gap` above the status bar, 360 wide.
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
    // Low in the item, under the popup's shadow, which darkens its top a little.
    let held = headless.pixel(
        (item_at.x + EDGE) as usize,
        (item_at.y + harness.get_item_height() - 2.0 * EDGE) as usize,
    );
    // `state-press` over the status bar's `bg`.
    let pressed = over(theme.get_state_press(), theme.get_bg());
    assert!(
        held.iter()
            .zip(pressed.iter())
            .all(|(got, want)| got.abs_diff(*want) <= SHADOW_TOLERANCE),
        "the item stays pressed while its popup is open ({held:?} against {pressed:?})"
    );

    // Esc closes and gives the focus back.
    headless.press_key(Key::Escape);
    settle(&mut headless);
    assert!(!harness.get_popup_open(), "Esc closes");
    assert!(harness.get_item_focused(), "the focus is back on the item");

    // Enter opens; Tab walks the «Stop» buttons, each saying its operation.
    headless.press_key(Key::Return);
    settle(&mut headless);
    assert!(harness.get_popup_open(), "Enter opens");
    headless.press_key(Key::Return);
    settle(&mut headless);
    assert_eq!(harness.get_said(), "", "a second Enter stops nothing");
    headless.press_key(Key::Tab);
    headless.press_key(Key::Space);
    settle(&mut headless);
    assert_eq!(harness.get_said(), "stop 1");
    headless.press_key(Key::Tab);
    headless.press_key(Key::Return);
    settle(&mut headless);
    assert_eq!(harness.get_said(), "stop 2");

    // A click on a «Stop».
    let stops = named(&harness, "Stop", AccessibleRole::Button);
    stops[0].mock_single_click(PointerEventButton::Left);
    settle(&mut headless);
    assert_eq!(harness.get_said(), "stop 1", "a click on the first «Stop»");
    assert!(
        harness.get_popup_open(),
        "«Stop» only asks: the popup stays"
    );

    // A click outside closes and gives the focus back.
    headless.click(WIDTH as f32 / 2.0, HEIGHT as f32 / 4.0);
    settle(&mut headless);
    assert!(!harness.get_popup_open(), "a click outside closes");
    assert!(harness.get_item_focused());

    // Space opens; the screen marks the first one stopping: its «Stop» goes, Tab reaches the second.
    headless.press_key(Key::Space);
    settle(&mut headless);
    assert!(harness.get_popup_open(), "Space opens");
    let mut first = moving(1);
    first.state = OperationState::Stopping;
    running.set_row_data(0, first);
    settle(&mut headless);
    assert_eq!(
        ElementHandle::find_by_accessible_label(&harness, "Stopping…").count(),
        1
    );
    headless.press_key(Key::Tab);
    headless.press_key(Key::Space);
    settle(&mut headless);
    assert_eq!(
        harness.get_said(),
        "stop 2",
        "the stopping one has no «Stop»"
    );

    // The row leaves with its operation; the popup stays for the others.
    running.remove(0);
    settle(&mut headless);
    assert!(harness.get_popup_open());
    assert_eq!(harness.get_label(), "Deleting 1 item permanently");
    assert!(
        named(
            &harness,
            "Moving 3 items to D:\\Archive",
            AccessibleRole::Groupbox
        )
        .is_empty(),
        "the ended row left"
    );
    // Above an hour, in whole hours rounded up.
    running.set_row_data(
        0,
        Operation {
            seconds_left: 3601,
            ..deleting(2)
        },
    );
    settle(&mut headless);
    assert_eq!(
        ElementHandle::find_by_accessible_label(&harness, "2 hours left").count(),
        1,
        "3601 s left, said in whole hours"
    );
    running.set_row_data(0, deleting(2));
    settle(&mut headless);
    // A whole not known yet: the row shows the bytes done so far, with no percentage.
    running.push(scanning(3));
    settle(&mut headless);
    assert_eq!(
        ElementHandle::find_by_accessible_label(&harness, "1.00 GB").count(),
        1,
        "the bytes done so far"
    );
    running.remove(1);
    settle(&mut headless);

    // A scan that has just started knows nothing yet: its row has no empty line of numbers under its bar.
    running.push(Operation {
        done: 0.0,
        ..scanning(3)
    });
    settle(&mut headless);
    let height = |label: &str| {
        named(&harness, label, AccessibleRole::Groupbox)
            .first()
            .map_or(0.0, |row| row.size().height)
    };
    assert!(
        height("Analysis of E:") < height("Deleting 1 item permanently"),
        "no numbers, no line"
    );
    running.remove(1);
    settle(&mut headless);

    // The item leaves with the last one, and its popup with it.
    running.remove(0);
    settle(&mut headless);
    assert!(
        !harness.get_popup_open(),
        "the popup leaves with the last one"
    );
    assert_eq!(harness.get_item_width(), 0.0);

    // Taller than the window: the popup stops at the window's margin and the rows scroll to the focused «Stop».
    running.set_vec((1..=MANY).map(|id| going_to(id).0).collect::<Vec<_>>());
    settle(&mut headless);
    harness.invoke_focus_content();
    let (item_x, item_y) = item_centre(&harness);
    headless.click(item_x, item_y);
    settle(&mut headless);
    let popup = named(&harness, "Running operations", AccessibleRole::Groupbox);
    let popup_h = popup[0].size().height;
    assert!(popup_h < HEIGHT as f32, "the popup fits the window");
    for _ in 0..MANY {
        headless.press_key(Key::Tab);
        settle(&mut headless);
    }
    headless.press_key(Key::Return);
    settle(&mut headless);
    assert_eq!(harness.get_said(), format!("stop {MANY}"));
    // Slint scrolls smoothly: past its glide, the last row is in view and the first one out of it (a screen reader is
    // offered only the rows in view).
    headless.wait(AFTER_EASE);
    let row = |id: i32| named(&harness, &going_to(id).1, AccessibleRole::Groupbox);
    let last = row(MANY);
    assert_eq!(last.len(), 1, "the last row is in view");
    let last_bottom = last[0].absolute_position().y + last[0].size().height;
    assert!(
        last_bottom <= popup_h,
        "the last row ends at {last_bottom} in a popup {popup_h} tall"
    );
    assert!(
        row(1)
            .iter()
            .all(|first| first.absolute_position().y + first.size().height <= 0.0),
        "the first row scrolled out"
    );
    headless.press_key(Key::Escape);
    settle(&mut headless);

    // A narrow window: the label gives way, the bar stays.
    running.set_vec(vec![moving(1)]);
    settle(&mut headless);
    assert!(!harness.get_label_cut(), "the whole label at 960");
    headless.resize(NARROW, HEIGHT);
    settle(&mut headless);
    assert!(harness.get_label_cut(), "cut at {NARROW}");
    assert!(
        harness.get_bar_at().x + BAR_W <= NARROW as f32,
        "the bar stays in the window"
    );
    // Narrower still: the label stops giving way, and the icon, bar and percentage stay whole beside it.
    headless.resize(TIGHT, HEIGHT);
    settle(&mut headless);
    assert!(
        harness.get_item_width() >= ITEM_MIN + BAR_W,
        "the item keeps its bar beside the shortest label: {}",
        harness.get_item_width()
    );
    headless.resize(WIDTH, HEIGHT);
    settle(&mut headless);

    // Italian words.
    slint::select_bundled_translation("it").expect("Italian is bundled");
    settle(&mut headless);
    assert_eq!(
        harness.get_label(),
        "Spostamento di 3 elementi in D:\\Archive"
    );
    running.push(deleting(2));
    settle(&mut headless);
    assert_eq!(harness.get_label(), "2 operazioni");
    let open = |headless: &mut Headless| {
        let (x, y) = item_centre(&harness);
        headless.click(x, y);
        settle(headless);
    };
    open(&mut headless);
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
    settle(&mut headless);
    slint::select_bundled_translation("en").expect("English is the source");
}
