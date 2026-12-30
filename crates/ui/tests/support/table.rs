//! The Table's test window as every table test sees it (`KitTableHarness`, `crates/ui/ui/kit/`): its size, where it
//! puts the table, the middle of a row, and the harness opened over the Kit's fake rows (`diskdome_ui::kit_table`).

// Each test file that includes this module uses only part of it.
#![allow(dead_code)]

use std::rc::Rc;

use diskdome_ui::design_system;
use diskdome_ui::generated::{KitTableHarness, TableRow};
use diskdome_ui::kit_table::FakeRows;
use diskdome_ui::table_columns::{harness_columns, wire_harness};
use dome_ui_headless::Headless;
use slint::platform::Key;
use slint::{ComponentHandle, Model, ModelRc};

/// The window's smallest size (§ 2.1), which `scan` opens the main window at too.
pub const WIDTH: u32 = 960;
pub const HEIGHT: u32 = 600;
/// The harness puts the table at x = y = `space-32`; its header is `header-row` (24) tall, its rows `row` (22)
/// (`docs/slint.md` › Sizes and density, normal density).
pub const INSET: f32 = 32.0;
pub const HEADER: f32 = 24.0;
pub const ROW: f32 = 22.0;

/// The middle of the row drawn `slot` rows under the header.
pub fn row_y(slot: usize) -> f32 {
    INSET + HEADER + slot as f32 * ROW + ROW / 2.0
}

/// The text of a table row's cell `cell` (in the shown columns' order).
pub fn cell_text(row: &TableRow, cell: usize) -> String {
    row.cells.row_data(cell).expect("a cell").text.to_string()
}

/// The headless platform and the harness with Dome UI's globals installed; nothing set, not shown.
pub fn harness() -> (Headless, KitTableHarness) {
    let headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitTableHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    (headless, harness)
}

/// The harness over `count` of the Kit's fake rows with the test window's columns, a click or a key selecting as the
/// Kit does (the table told whether anything is selected); not shown yet, so a test can size its page first (`show`).
pub fn over_fake_rows(count: u32) -> (Headless, KitTableHarness, Rc<FakeRows>) {
    let (headless, harness) = harness();
    let columns = harness_columns();
    let rows = FakeRows::new(count, &columns);
    harness.set_rows(ModelRc::from(rows.clone()));
    let selecting = rows.clone();
    let weak = harness.as_weak();
    harness.on_select(move |row, gesture| {
        selecting.select(row, gesture);
        if let Some(harness) = weak.upgrade() {
            harness.set_has_selection(selecting.selected() > 0);
        }
    });
    harness.set_has_selection(false);
    wire_harness(&harness, &columns);
    (headless, harness, rows)
}

/// Shows the harness off screen and lets the loop settle.
pub fn show(headless: &mut Headless, harness: &KitTableHarness) {
    harness.show().expect("the harness shows off screen");
    headless.settle();
}

/// The window's own chords of § 6.2 that a table never takes: Ctrl+Tab (the next drive tab), Alt+← and Alt+→ (back and
/// forward) and Alt+Enter (Windows Properties).
const WINDOW_CHORDS: [(Key, Key); 4] = [
    (Key::Control, Key::Tab),
    (Key::Alt, Key::LeftArrow),
    (Key::Alt, Key::RightArrow),
    (Key::Alt, Key::Return),
];

/// Presses the window's chords one after the other, the loop settling after each, and checks each reached the window:
/// the harness counts them (`window-keys`).
pub fn window_chords_go_on(headless: &mut Headless, harness: &KitTableHarness) {
    for (modifier, key) in WINDOW_CHORDS {
        headless.press_key_with(modifier, key);
        headless.settle();
    }
    assert_eq!(
        usize::try_from(harness.get_window_keys()).ok(),
        Some(WINDOW_CHORDS.len()),
        "each chord reaches the window"
    );
}
