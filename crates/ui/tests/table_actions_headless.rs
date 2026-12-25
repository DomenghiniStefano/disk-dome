//! The Table's `actions` column off screen (`crates/dome-ui/ui/components/table/table.slint`), on the test window
//! `KitTableHarness`: the actions show on the row under the pointer, the cursor's and the selected ones, as small icon
//! buttons at the cell's end with a «…» that lists them all; up to two are buttons, more keep the column's
//! `inline-actions` first ones and a destructive one is only in the menu; a click runs `cell-action` and never selects;
//! a disabled action never runs; the keys reach a row's actions from the row (→ on a file, Tab), move between them, run
//! them and come back (Esc, ← and Shift+Tab before the first), and ↑ ↓ keep the place on the rows above and below; a
//! fitted actions column takes all its stops.

#![cfg(feature = "kit")]

use std::cell::RefCell;
use std::rc::Rc;

use diskdome_ui::design_system;
use diskdome_ui::generated::{
    InkTone, KitTableHarness, MenuEntry, MenuItemVariant, TableCell, TableColumn, TableColumnKind,
    TableEntryKind, TableRow, TableRowState,
};
use diskdome_ui::kit_table::plain_gesture;
use dome_ui::table::TableSelection;
use dome_ui_headless::Headless;
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::platform::Key;
use slint::{Color, ComponentHandle, Model, ModelRc, SharedString, VecModel};

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// The harness puts the table at x = y = `space-32`; its header is `header-row` (24) tall, its rows `row` (22).
const INSET: f32 = 32.0;
const HEADER: f32 = 24.0;
const ROW: f32 = 22.0;
/// The Name, and the actions column: three 22 px stops 4 px apart (`tool-gap`) inside the 6 px cell padding need 86.
const NAME: f32 = 300.0;
const ACTIONS: f32 = 90.0;
/// Narrower actions columns: two stops fit in 64 (2 × 22 + 4 + 2 × 6 = 60), one in 50.
const TWO_STOPS: f32 = 64.0;
const ONE_STOP: f32 = 50.0;
/// A table this much wider than the Name shows only the start of the actions column.
const HIDDEN_ROOM: f32 = 40.0;
const CELL_PAD: f32 = 6.0;
const GAP: f32 = 4.0;
/// `crates/dome-ui/ui/components/table/table.slint`: a grip is a 6 px handle on the right edge; a press 3 px inside the
/// edge is on it.
const GRIP_INSET: f32 = 3.0;
/// The dark theme's `focus`, which is `ink` (`docs/slint.md` › Colour); a pixel of the ring, this far under the
/// button's bottom edge (its 1 px gap, then 2 px).
const FOCUS: [u8; 3] = [0xe8, 0xea, 0xec];
const RING_IN: f32 = 2.0;
/// The ring is a rounded frame: its edge pixels are blended a little with the ground.
const RING_EDGE: u8 = 16;
/// The menu under a «…»: its top below the «…» (`popup-gap` 4, the 1 px edge, `menu-pad` 4), the middle of its fourth
/// item (`menu-item` 24), a point inside it left of the «…»'s edge, how much darker the ground beside it is, and the
/// time its fade-in takes, with a margin.
const MENU_TOP: f32 = 9.0;
const MENU_ITEM: f32 = 24.0;
const MENU_LAST_ITEM: f32 = 3.5 * MENU_ITEM;
const MENU_PROBE: f32 = 20.0;
const DARKER: u32 = 24;
const MENU_SHOWN: std::time::Duration = std::time::Duration::from_millis(400);
/// Past the menu's exit fade (`Motion.fast`, 90 ms): a choice runs after it.
const MENU_FADE: std::time::Duration = std::time::Duration::from_millis(150);
/// A point on a row's name.
const NAME_X: f32 = INSET + 40.0;
/// The actions cell's end, where its last stop ends (`crates/dome-ui/ui/components/table/table.slint`: the actions sit
/// at the cell's end).
const CELL_END: f32 = INSET + NAME + ACTIONS - CELL_PAD;
const ROWS: usize = 10;
/// The rows with their own actions: one whose Open is disabled, one with two actions only, one with none, one with
/// Open and a destructive Delete.
const DISABLED_ROW: usize = 3;
const TWO_ROW: usize = 5;
const NONE_ROW: usize = 6;
const DANGER_ROW: usize = 7;

/// The middle of the row drawn `slot` rows under the header.
fn row_y(slot: usize) -> f32 {
    INSET + HEADER + slot as f32 * ROW + ROW / 2.0
}

/// The middle of stop `stop` of `stops` in a row's actions cell, counted from the cell's end.
fn stop_x(stop: usize, stops: usize) -> f32 {
    let from_end = (stops - 1 - stop) as f32;
    CELL_END - from_end * (ROW + GAP) - ROW / 2.0
}

/// Whether a pixel is a colour within `tolerance` on each channel.
fn near(pixel: [u8; 4], colour: [u8; 3], tolerance: u8) -> bool {
    pixel
        .iter()
        .zip(colour)
        .all(|(&a, b)| a.abs_diff(b) <= tolerance)
}

fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}

fn action(id: &str, label: &str, danger: bool, disabled: bool) -> MenuEntry {
    MenuEntry {
        id: SharedString::from(id),
        label: SharedString::from(label),
        variant: if danger {
            MenuItemVariant::Danger
        } else {
            MenuItemVariant::Normal
        },
        disabled,
        reason: SharedString::from(if disabled { "Online only" } else { "" }),
        ..Default::default()
    }
}

fn actions(list: Vec<MenuEntry>) -> ModelRc<MenuEntry> {
    ModelRc::new(VecModel::from(list))
}

fn text_cell(text: String) -> TableCell {
    TableCell {
        text: SharedString::from(text),
        tone: InkTone::Normal,
        ..Default::default()
    }
}

/// The rows: most share one model of four actions (Open, Show in folder, Delete, Properties); the special rows have
/// their own.
fn rows() -> Rc<VecModel<TableRow>> {
    let four = |open_disabled| {
        actions(vec![
            action("open", "Open", false, open_disabled),
            action("show", "Show in folder", false, false),
            action("delete", "Delete", true, false),
            action("properties", "Properties", false, false),
        ])
    };
    let shared = four(false);
    let rows = (0..ROWS).map(|row| {
        let list = match row {
            DISABLED_ROW => four(true),
            TWO_ROW => actions(vec![
                action("open", "Open", false, false),
                action("show", "Show in folder", false, false),
            ]),
            NONE_ROW => ModelRc::default(),
            DANGER_ROW => actions(vec![
                action("open", "Open", false, false),
                action("delete", "Delete", true, false),
            ]),
            _ => shared.clone(),
        };
        TableRow {
            cells: ModelRc::new(VecModel::from(vec![
                text_cell(format!("row-{row}")),
                TableCell {
                    actions: list,
                    ..Default::default()
                },
            ])),
            selected: false,
            depth: 0,
            parent: -1,
            expandable: false,
            expanded: false,
            kind: TableEntryKind::File,
            swatch: Color::default(),
            state: TableRowState::Normal,
            progress: 0.0,
            after: SharedString::default(),
            badges: ModelRc::default(),
        }
    });
    Rc::new(VecModel::from(rows.collect::<Vec<_>>()))
}

/// How many buttons a screen reader finds named `label`.
fn buttons(harness: &KitTableHarness, label: &str) -> usize {
    ElementHandle::find_by_accessible_label(harness, label)
        .filter(|element| element.accessible_role() == Some(AccessibleRole::Button))
        .count()
}

/// The button named `label`, which must be the only one.
fn button(harness: &KitTableHarness, label: &str) -> ElementHandle {
    let found: Vec<ElementHandle> = ElementHandle::find_by_accessible_label(harness, label)
        .filter(|element| element.accessible_role() == Some(AccessibleRole::Button))
        .collect();
    assert_eq!(found.len(), 1, "one button is named {label}");
    found[0].clone()
}

/// The right edge of the menu open under row `slot`'s «…»: along its last item (Properties, never highlighted here), the
/// first pixel right of a point inside it that is darker than its surface: the window's ground or the menu's shadow.
fn menu_right(headless: &mut Headless, slot: usize) -> f32 {
    headless.wait(MENU_SHOWN);
    let y = (row_y(slot) + ROW / 2.0 + MENU_TOP + MENU_LAST_ITEM) as usize;
    let from = (CELL_END - MENU_PROBE) as usize;
    let shade = |pixel: [u8; 4]| {
        pixel[..3]
            .iter()
            .map(|&channel| u32::from(channel))
            .sum::<u32>()
    };
    let surface = shade(headless.pixel(from, y));
    let width = headless.size().0;
    (from..width)
        .find(|&x| shade(headless.pixel(x, y)) + DARKER < surface)
        .unwrap_or(width) as f32
}

fn selected(rows: &VecModel<TableRow>) -> Vec<usize> {
    rows.iter()
        .enumerate()
        .filter(|(_, row)| row.selected)
        .map(|(at, _)| at)
        .collect()
}

/// Past `Motion.tooltip-delay` (500 ms), with a margin for a busy CI machine.
const TOOLTIP_WAIT: std::time::Duration = std::time::Duration::from_millis(700);

/// What the tooltip showing says, if one shows: `DomeWindow` draws its bubble.
fn bubble(harness: &KitTableHarness) -> Option<String> {
    ElementHandle::find_by_element_type_name(harness, "TooltipBubble")
        .next()
        .and_then(|bubble| bubble.accessible_label())
        .map(|text| text.to_string())
}

/// The last action run: its row, its column and its id.
fn acted(harness: &KitTableHarness) -> (i32, i32, String) {
    (
        harness.get_acted_row(),
        harness.get_acted_column(),
        harness.get_acted_id().to_string(),
    )
}

/// One test: the headless platform is installed once per thread.
#[test]
fn row_actions_show_run_and_take_the_keys() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitTableHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.set_column_picker(false);
    harness.set_columns(ModelRc::new(VecModel::from(vec![
        TableColumn {
            title: SharedString::from("Name"),
            width: NAME,
            kind: TableColumnKind::Text,
            ..Default::default()
        },
        TableColumn {
            title: SharedString::from("Actions"),
            width: ACTIONS,
            kind: TableColumnKind::Actions,
            inline_actions: 2,
            ..Default::default()
        },
    ])));
    harness.set_columns_width(NAME + ACTIONS);
    let rows = rows();
    harness.set_rows(ModelRc::from(rows.clone()));
    let selection = Rc::new(RefCell::new(TableSelection::default()));
    let selecting = rows.clone();
    harness.on_select(move |row, gesture| {
        let row = u32::try_from(row).unwrap_or(u32::MAX);
        selection
            .borrow_mut()
            .apply(plain_gesture(gesture), row, ROWS as u32);
        for at in 0..ROWS {
            if let Some(mut item) = selecting.row_data(at) {
                item.selected = selection.borrow().contains(at as u32);
                selecting.set_row_data(at, item);
            }
        }
    });
    // The table's own words in English, whatever this PC's language.
    slint::select_bundled_translation("en").expect("English is the source");
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);
    assert_eq!(
        harness.get_inset(),
        INSET,
        "the harness's inset is `space-32`"
    );
    assert_eq!(harness.get_row_height(), ROW, "rows are `row` tall");

    // At rest no row shows its actions: they are not even built.
    assert_eq!(buttons(&harness, "Open, row-2"), 0, "no actions at rest");

    // The row under the pointer shows them, named with the row for a screen reader; two buttons and the «…» at the
    // cell's end; Delete, destructive, is no button.
    headless.hover(NAME_X, row_y(2));
    settle(&mut headless);
    let open = button(&harness, "Open, row-2");
    assert_eq!(buttons(&harness, "Open, row-1"), 0, "only the hovered row");
    assert_eq!(
        buttons(&harness, "Delete, row-2"),
        0,
        "the third action is past the column's two inline ones"
    );
    assert_eq!(
        open.absolute_position().x,
        stop_x(0, 3) - ROW / 2.0,
        "the first of three stops at the cell's end"
    );
    assert_eq!(
        open.size().width,
        ROW,
        "a button is square at the row's height"
    );
    assert_eq!(
        button(&harness, "More actions, row-2")
            .absolute_position()
            .x,
        stop_x(2, 3) - ROW / 2.0,
        "the «…» last"
    );
    assert_eq!(
        button(&harness, "Open, row-2")
            .accessible_description()
            .unwrap_or_default(),
        "Open",
        "the tooltip says the action"
    );
    slint::select_bundled_translation("it").expect("Italian is bundled");
    settle(&mut headless);
    assert_eq!(
        buttons(&harness, "Altre azioni, row-2"),
        1,
        "the «…» is named in the interface's language"
    );
    slint::select_bundled_translation("en").expect("English is the source");
    settle(&mut headless);

    // The pointer moves onto Open (the row keeps its hover, so the buttons stay) and clicks it: the action runs, the
    // row is not selected, the cursor does not move, and the table takes the focus.
    headless.hover(stop_x(0, 3), row_y(2));
    settle(&mut headless);
    assert_eq!(
        buttons(&harness, "Open, row-2"),
        1,
        "the buttons stay under the pointer"
    );
    headless.click(stop_x(0, 3), row_y(2));
    settle(&mut headless);
    assert_eq!(
        acted(&harness),
        (2, 1, "open".to_owned()),
        "a click runs the action"
    );
    assert!(
        selected(&rows).is_empty(),
        "running an action selects nothing"
    );
    assert_eq!(harness.get_cursor_row(), -1, "nor moves the cursor");
    assert!(harness.get_focused(), "the table takes the focus");
    let runs = harness.get_actions_run();
    headless.double_click(stop_x(1, 3), row_y(2));
    settle(&mut headless);
    assert_eq!(acted(&harness).2, "show", "the second button");
    assert_eq!(
        harness.get_actions_run(),
        runs + 2,
        "a double click on a button is two runs"
    );
    assert_eq!(
        harness.get_opened_row(),
        -1,
        "a double click on a button does not open the row"
    );

    // The «…» opens the table's menu with every action; ↓ from nothing highlights the first, two more reach Delete.
    headless.click(stop_x(2, 3), row_y(2));
    settle(&mut headless);
    assert!(harness.get_actions_menu_open(), "the «…» opens the menu");
    assert_eq!(
        menu_right(&mut headless, 2),
        CELL_END,
        "the menu's right edge is the «…»'s, so it stays over the table"
    );
    let more = button(&harness, "More actions, row-2");
    assert_eq!(
        (more.accessible_expandable(), more.accessible_expanded()),
        (Some(true), Some(true)),
        "the «…» says it opens a menu, and that it is open"
    );
    headless.hover(NAME_X, row_y(8));
    settle(&mut headless);
    assert_eq!(
        buttons(&harness, "More actions, row-2"),
        1,
        "the actions stay while their menu is open"
    );
    for _ in 0..3 {
        headless.press_key(Key::DownArrow);
    }
    headless.press_key(Key::Return);
    headless.wait(MENU_FADE);
    settle(&mut headless);
    assert_eq!(
        acted(&harness),
        (2, 1, "delete".to_owned()),
        "the menu runs a destructive action"
    );
    assert!(!harness.get_actions_menu_open(), "and closes");
    assert!(selected(&rows).is_empty(), "nothing selected");

    // A disabled action is drawn and says why, but never runs.
    // The menu fades out first (`Motion.fast`): until then its popup takes the pointer.
    headless.wait(MENU_SHOWN);
    headless.hover(NAME_X, row_y(DISABLED_ROW));
    settle(&mut headless);
    let disabled = button(&harness, &format!("Open, row-{DISABLED_ROW}"));
    assert_eq!(
        disabled.accessible_enabled(),
        Some(false),
        "a disabled action is disabled"
    );
    assert_eq!(
        disabled.accessible_description().unwrap_or_default(),
        "Online only",
        "its tooltip gives the reason"
    );
    headless.hover(stop_x(0, 3), row_y(DISABLED_ROW));
    headless.click(stop_x(0, 3), row_y(DISABLED_ROW));
    settle(&mut headless);
    assert_eq!(acted(&harness).0, 2, "a disabled action does not run");

    // Two actions are two buttons and no «…»; Open and a destructive Delete are Open and the «…».
    headless.hover(NAME_X, row_y(TWO_ROW));
    settle(&mut headless);
    assert_eq!(
        buttons(&harness, &format!("Show in folder, row-{TWO_ROW}")),
        1
    );
    assert_eq!(
        buttons(&harness, &format!("More actions, row-{TWO_ROW}")),
        0,
        "two actions: no «…»"
    );
    headless.hover(NAME_X, row_y(DANGER_ROW));
    settle(&mut headless);
    assert_eq!(buttons(&harness, &format!("Open, row-{DANGER_ROW}")), 1);
    assert_eq!(
        buttons(&harness, &format!("Delete, row-{DANGER_ROW}")),
        0,
        "a destructive action is never a button"
    );
    assert_eq!(
        buttons(&harness, &format!("More actions, row-{DANGER_ROW}")),
        1,
        "Delete waits in the «…»"
    );

    // The selected rows and the cursor's row show their actions too.
    headless.click(NAME_X, row_y(0));
    headless.hover(NAME_X, row_y(9));
    settle(&mut headless);
    assert_eq!(selected(&rows), [0]);
    assert_eq!(
        buttons(&harness, "Open, row-0"),
        1,
        "the selected, cursor row shows its actions"
    );
    // Ctrl+↓ moves the cursor alone: the cursor's row shows its actions unselected, the selected row without the cursor.
    headless.press_key_with(Key::Control, Key::DownArrow);
    settle(&mut headless);
    assert_eq!(
        buttons(&harness, "Open, row-1"),
        1,
        "the cursor's row shows its actions"
    );
    assert_eq!(
        buttons(&harness, "Open, row-0"),
        1,
        "a selected row shows its actions"
    );
    headless.press_key_with(Key::Control, Key::UpArrow);
    settle(&mut headless);

    // The keys (WAI-ARIA grid): → on a file enters its actions, → moves on and stops at the last.
    headless.press_key(Key::RightArrow);
    settle(&mut headless);
    assert_eq!(
        (harness.get_action_column(), harness.get_action_stop()),
        (1, 0),
        "→ enters the actions"
    );
    // The stop the keys are on has the keyboard's ring (`border-focus` of `focus`, `focus-gap` outside the button); the
    // next one has none.
    let ring = |stop: usize| {
        headless.pixel(
            stop_x(stop, 3) as usize,
            (row_y(0) + ROW / 2.0 + RING_IN) as usize,
        )
    };
    assert!(
        near(ring(0), FOCUS, RING_EDGE),
        "the first stop has the ring"
    );
    assert!(!near(ring(1), FOCUS, RING_EDGE), "the second has none");
    headless.wait(TOOLTIP_WAIT);
    assert_eq!(
        bubble(&harness).as_deref(),
        Some("Open"),
        "the stop the keys are on says its tooltip"
    );
    headless.press_key(Key::Return);
    settle(&mut headless);
    assert_eq!(
        acted(&harness),
        (0, 1, "open".to_owned()),
        "Enter runs the stop's action"
    );
    assert_eq!(selected(&rows), [0], "the selection stays");
    for _ in 0..3 {
        headless.press_key(Key::RightArrow);
    }
    settle(&mut headless);
    assert_eq!(harness.get_action_stop(), 2, "→ stops on the «…», the last");
    headless.press_key(Key::Space);
    settle(&mut headless);
    assert!(
        harness.get_actions_menu_open(),
        "Space on the «…» opens the menu"
    );
    assert_eq!(
        menu_right(&mut headless, 0),
        CELL_END,
        "opened by the keys, it is aligned on the «…» too"
    );
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Return);
    headless.wait(MENU_FADE);
    settle(&mut headless);
    assert_eq!(
        acted(&harness).2,
        "show",
        "opened on its first item, ↓ reaches the second"
    );
    assert!(harness.get_focused(), "the focus is back on the table");
    assert_eq!(harness.get_action_stop(), 2, "and on the «…»");
    headless.press_key(Key::Home);
    settle(&mut headless);
    assert_eq!(harness.get_action_stop(), 0, "Home: the first stop");
    headless.press_key(Key::Escape);
    settle(&mut headless);
    assert_eq!(harness.get_action_column(), -1, "Esc goes back to the row");
    assert_eq!(selected(&rows), [0], "and keeps the selection");
    headless.press_key(Key::RightArrow);
    headless.press_key(Key::LeftArrow);
    settle(&mut headless);
    assert_eq!(
        harness.get_action_column(),
        -1,
        "← before the first stop goes back to the row"
    );

    // Tab enters the actions too (it works on a folder, whose → opens it); Tab past the last stop reaches the header,
    // and Shift+Tab before the first goes back to the row.
    headless.press_key(Key::Tab);
    settle(&mut headless);
    assert_eq!(harness.get_action_column(), 1, "Tab enters the actions");
    headless.press_key_with(Key::Shift, Key::Tab);
    settle(&mut headless);
    assert_eq!(
        harness.get_action_column(),
        -1,
        "Shift+Tab before the first: the row"
    );
    for _ in 0..4 {
        headless.press_key(Key::Tab);
    }
    settle(&mut headless);
    assert_eq!(
        harness.get_header_cursor(),
        0,
        "Tab after the last stop: the header"
    );
    assert_eq!(harness.get_action_column(), -1);
    headless.press_key(Key::Escape);
    settle(&mut headless);

    // ↓ keeps the place on the rows below (a grid keeps its column); on a disabled stop Enter runs nothing; on a row
    // with two actions End is the second; on a row without actions the keys act on the row.
    headless.press_key(Key::RightArrow);
    for _ in 0..DISABLED_ROW {
        headless.press_key(Key::DownArrow);
    }
    settle(&mut headless);
    assert_eq!(harness.get_cursor_row(), DISABLED_ROW as i32);
    assert_eq!(
        (harness.get_action_column(), harness.get_action_stop()),
        (1, 0),
        "↓ keeps the stop"
    );
    let before = acted(&harness);
    headless.press_key(Key::Return);
    settle(&mut headless);
    assert_eq!(acted(&harness), before, "a disabled stop runs nothing");
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::End);
    headless.press_key(Key::Return);
    settle(&mut headless);
    assert_eq!(
        acted(&harness),
        (TWO_ROW as i32, 1, "show".to_owned()),
        "End on two buttons: the second"
    );
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Return);
    settle(&mut headless);
    assert_eq!(
        harness.get_opened_row(),
        NONE_ROW as i32,
        "a row without actions: Enter opens the row"
    );
    headless.press_key(Key::DownArrow);
    settle(&mut headless);
    assert_eq!(
        harness.get_action_stop(),
        1,
        "the place kept from the row above"
    );
    headless.press_key(Key::Home);
    headless.press_key(Key::Return);
    settle(&mut headless);
    assert_eq!(
        acted(&harness),
        (DANGER_ROW as i32, 1, "open".to_owned()),
        "back in the actions on the next row that has some"
    );

    // Shift+F10 keeps opening the row's own menu from its actions.
    headless.press_key_with(Key::Shift, Key::F10);
    settle(&mut headless);
    assert_eq!(
        harness.get_menu_row(),
        DANGER_ROW as i32,
        "Shift+F10: the row's context menu"
    );
    headless.press_key(Key::Escape);

    // Short of room the buttons give way from the end and the «…» takes them: two stops fit in 64 px, one in 50.
    let actions_column = |width: f32, inline_actions: i32| {
        harness.set_columns(ModelRc::new(VecModel::from(vec![
            TableColumn {
                title: SharedString::from("Name"),
                width: NAME,
                kind: TableColumnKind::Text,
                ..Default::default()
            },
            TableColumn {
                title: SharedString::from("Actions"),
                width,
                kind: TableColumnKind::Actions,
                inline_actions,
                ..Default::default()
            },
        ])));
    };
    let narrow = |width: f32| actions_column(width, 2);
    narrow(TWO_STOPS);
    // The menu closed by Esc fades out first (`Motion.fast`): until then its popup takes the click.
    headless.wait(MENU_SHOWN);
    headless.click(NAME_X, row_y(2));
    headless.hover(NAME_X, row_y(TWO_ROW));
    settle(&mut headless);
    assert_eq!(
        buttons(&harness, "Open, row-2"),
        1,
        "two stops: the first button…"
    );
    assert_eq!(
        buttons(&harness, "Show in folder, row-2"),
        0,
        "…gives the second's place…"
    );
    assert_eq!(buttons(&harness, "More actions, row-2"), 1, "…to the «…»");
    assert_eq!(
        buttons(&harness, &format!("Show in folder, row-{TWO_ROW}")),
        1,
        "two actions in two stops: both buttons"
    );
    narrow(ONE_STOP);
    settle(&mut headless);
    assert_eq!(
        buttons(&harness, &format!("Open, row-{TWO_ROW}")),
        0,
        "one stop: no button…"
    );
    assert_eq!(
        buttons(&harness, &format!("More actions, row-{TWO_ROW}")),
        1,
        "…only the «…», which lists them all"
    );
    // With `inline-actions` 0, the default, more than two actions are all in the «…»: row 2 has four.
    actions_column(ACTIONS, 0);
    settle(&mut headless);
    assert_eq!(
        (
            buttons(&harness, "Open, row-2"),
            buttons(&harness, "More actions, row-2")
        ),
        (0, 1),
        "no inline actions: no button, only the «…»"
    );

    // In a table narrower than its columns, the keys entering an actions cell scroll it into view.
    narrow(ACTIONS);
    harness.set_table_width(NAME + HIDDEN_ROOM);
    headless.click(NAME_X, row_y(0));
    settle(&mut headless);
    assert_eq!(
        harness.get_scroll_x(),
        0.0,
        "the actions column starts out of view"
    );
    headless.press_key(Key::RightArrow);
    settle(&mut headless);
    assert_eq!(harness.get_action_column(), 1);
    assert_eq!(
        harness.get_scroll_x(),
        ACTIONS - HIDDEN_ROOM,
        "scrolled just enough to show it whole"
    );

    // A double click on its grip fits the column to its widest cell in view: three stops (two buttons and the «…»).
    harness.set_table_width(WIDTH as f32 - 2.0 * INSET);
    settle(&mut headless);
    let fitted = Rc::new(RefCell::new(Vec::new()));
    let recorder = fitted.clone();
    harness.on_column_resized(move |column, width| recorder.borrow_mut().push((column, width)));
    headless.double_click(INSET + NAME + ACTIONS - GRIP_INSET, INSET + HEADER / 2.0);
    settle(&mut headless);
    assert_eq!(
        fitted.borrow()[..],
        [(1, 2.0 * CELL_PAD + 3.0 * ROW + 2.0 * GAP)],
        "the actions column fits its three stops"
    );
}
