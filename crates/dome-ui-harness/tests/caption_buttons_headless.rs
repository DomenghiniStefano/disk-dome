//! The CaptionButtons off screen (`crates/dome-ui/ui/components/caption-buttons/caption-buttons.slint`), on their test
//! window `KitCaptionButtonsHarness`: three cells `caption-button-w` wide as tall as the bar, a click says what each
//! asks and takes no focus, Tab goes past them, Close turns `caption-close` under the pointer and the others take the
//! veil, the glyph is a 10 px `ink` line, and a screen reader hears three buttons, the middle one «Restore» once the
//! window is maximised.

use dome_ui_harness::design_system;
use dome_ui_harness::generated::{KitCaptionButtonsHarness, Theme};
use dome_ui_headless::Headless;
use dome_ui_headless::access::only;
use dome_ui_headless::pixels::{over, rgba};
use dome_ui_headless::waits::PAST_FAST;
use i_slint_backend_testing::AccessibleRole;
use slint::ComponentHandle;
use slint::platform::Key;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// `caption-button-w`, and `titlebar`: each cell, and the bar.
const CELL: f32 = 46.0;
const BAR: f32 = 32.0;
/// `caption-glyph`: the glyph's side, centred in its cell.
const GLYPH: f32 = 10.0;
/// A point of a cell's fill away from its glyph: two pixels under its top edge.
const FILL_Y: f32 = 2.0;

fn open() -> (Headless, KitCaptionButtonsHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitCaptionButtonsHarness::new().expect("the harness compiles");
    // The words are checked in English whatever the PC's language is.
    slint::select_bundled_translation("en").expect("English is the source");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

/// The middle of cell `index` (0 minimise, 1 maximise, 2 close).
fn cell_x(harness: &KitCaptionButtonsHarness, index: u8) -> f32 {
    harness.get_captions_x() + CELL * (f32::from(index) + 0.5)
}

fn hover_cell(headless: &mut Headless, harness: &KitCaptionButtonsHarness, index: u8) {
    headless.hover(cell_x(harness, index), BAR / 2.0);
    headless.settle();
    headless.wait(PAST_FAST);
    headless.settle();
}

fn fill_of_cell(headless: &Headless, harness: &KitCaptionButtonsHarness, index: u8) -> [u8; 4] {
    headless.pixel(cell_x(harness, index) as usize, FILL_Y as usize)
}

#[test]
fn three_cells_of_caption_button_w_as_tall_as_the_bar() {
    let (_headless, harness) = open();
    assert_eq!(
        (harness.get_captions_width(), harness.get_captions_height()),
        (3.0 * CELL, BAR)
    );
    assert_eq!(
        harness.get_captions_x() + 3.0 * CELL,
        WIDTH as f32,
        "they end the bar"
    );
}

#[test]
fn a_click_says_what_each_asks_and_takes_no_focus() {
    let (mut headless, harness) = open();
    headless.press_key(Key::Tab);
    headless.settle();
    assert!(harness.get_first_focus(), "the start button has the focus");
    for index in 0..3 {
        headless.click(cell_x(&harness, index), BAR / 2.0);
        headless.settle();
    }
    assert_eq!(
        (
            harness.get_minimize_count(),
            harness.get_maximize_count(),
            harness.get_close_count()
        ),
        (1, 1, 1)
    );
    assert!(
        harness.get_first_focus(),
        "a click on a caption button leaves the focus where it was"
    );
}

#[test]
fn tab_goes_past_them() {
    let (mut headless, harness) = open();
    headless.press_key(Key::Tab);
    headless.settle();
    assert!(harness.get_first_focus());
    headless.press_key(Key::Tab);
    headless.settle();
    assert!(
        harness.get_last_focus(),
        "the caption buttons are not Tab stops"
    );
}

#[test]
fn close_turns_red_under_the_pointer() {
    let (mut headless, harness) = open();
    let red = rgba(harness.global::<Theme>().get_caption_close());
    hover_cell(&mut headless, &harness, 2);
    assert_eq!(fill_of_cell(&headless, &harness, 2), red);
}

#[test]
fn the_other_buttons_take_the_veil_under_the_pointer() {
    let (mut headless, harness) = open();
    let theme = harness.global::<Theme>();
    let frame = rgba(theme.get_frame());
    assert_eq!(
        fill_of_cell(&headless, &harness, 0),
        frame,
        "no fill at rest"
    );
    hover_cell(&mut headless, &harness, 0);
    assert_eq!(
        fill_of_cell(&headless, &harness, 0),
        over(rgba(theme.get_state_hover()), frame)
    );
}

/// The minimise dash: a line `caption-glyph` long across the cell's middle.
#[test]
fn the_glyph_is_a_ten_pixel_line_in_the_cells_middle() {
    let (headless, harness) = open();
    let frame = rgba(harness.global::<Theme>().get_frame());
    let left = harness.get_captions_x() as usize;
    let middle = (BAR / 2.0) as usize;
    let (first, last) = headless
        .ink_columns(left..left + CELL as usize, middle - 1..middle + 2, frame)
        .expect("the dash is drawn");
    assert_eq!(
        (first - left, last - first + 1),
        (((CELL - GLYPH) / 2.0) as usize, GLYPH as usize)
    );
}

#[test]
fn a_screen_reader_hears_three_buttons_and_restore_once_maximised() {
    let (mut headless, harness) = open();
    for label in ["Minimize", "Maximize", "Close"] {
        only(&harness, label, AccessibleRole::Button);
    }
    only(&harness, "Close", AccessibleRole::Button).invoke_accessible_default_action();
    headless.settle();
    assert_eq!(
        harness.get_close_count(),
        1,
        "a screen reader can invoke it"
    );
    harness.set_window_maximized(true);
    headless.settle();
    only(&harness, "Restore", AccessibleRole::Button);
}
