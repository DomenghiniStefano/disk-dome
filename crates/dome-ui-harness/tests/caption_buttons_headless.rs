//! The CaptionButtons off screen (`crates/dome-ui/ui/components/caption-buttons/caption-buttons.slint`), on their test
//! window `KitCaptionButtonsHarness`: three cells `caption-button-w` wide as tall as the bar, a click says what each
//! asks and takes no focus, Tab goes past them, Close turns `caption-close` under the pointer and
//! `caption-close-pressed` pressed, and the others take the veil, the glyph is a 10 px `ink` line, `ink-faint` at rest
//! while the window is inactive, and a screen reader
//! hears three buttons, the middle one «Restore» once the window is maximised; with a dialog open, Close cancels the
//! dialog instead of asking to close the window, the newer of two first, and a dialog removed while open no longer
//! counts.

use crate::generated::{KitCaptionButtonsHarness, Theme};
use dome_ui_headless::Headless;
use dome_ui_headless::access::only;
use dome_ui_headless::pixels::{near_within, over, rgba};
use dome_ui_headless::waits::{PAST_FAST, PAST_MODAL_WATCH};
use i_slint_backend_testing::AccessibleRole;
use slint::ComponentHandle;
use slint::platform::Key;

dome_ui_harness::test_window!("kit-caption-buttons-harness");

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// `caption-button-w`, and `titlebar`: each cell, and the bar.
const CELL: f32 = 46.0;
const BAR: f32 = 32.0;
/// `caption-glyph`: the glyph's side, centred in its cell.
const GLYPH: f32 = 10.0;
/// How far the dash's brightest pixels stay from its colour: its 2 px stroke lands between pixel rows, so the
/// software renderer never covers a pixel fully (220 for an `ink` of 232 in the dark theme).
const GLYPH_EDGE: u8 = 16;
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

/// With a dialog open, Close cancels the dialog (its cancel action, as Esc) and leaves the window; minimise and maximise
/// still ask for the window, as Windows keeps a modal dialog's owner's caption.
#[test]
fn with_a_dialog_open_close_cancels_the_dialog_and_not_the_window() {
    let (mut headless, harness) = open();
    harness.set_dialog_open(true);
    headless.settle();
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
        (1, 1, 0),
        "minimise and maximise ask for the window, Close does not"
    );
    assert_eq!(harness.get_dialog_index(), 1, "the dialog's cancel action");
    assert!(!harness.get_dialog_open(), "the dialog closed");
    headless.click(cell_x(&harness, 2), BAR / 2.0);
    headless.settle();
    assert_eq!(
        harness.get_close_count(),
        1,
        "with the dialog closed, Close asks for the window again"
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

/// Windows' red at 90 % over the title bar while the press lasts, so a press on Close answers.
#[test]
fn close_takes_its_pressed_red_while_pressed() {
    let (mut headless, harness) = open();
    let pressed = rgba(harness.global::<Theme>().get_caption_close_pressed());
    hover_cell(&mut headless, &harness, 2);
    headless.press(cell_x(&harness, 2), BAR / 2.0);
    headless.wait(PAST_FAST);
    assert_eq!(fill_of_cell(&headless, &harness, 2), pressed);
    headless.release(cell_x(&harness, 2), BAR / 2.0);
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

/// The minimise dash's pixels: its glyph box across the cell's middle row and the rows beside it.
fn dash_pixels(headless: &Headless, harness: &KitCaptionButtonsHarness) -> Vec<[u8; 4]> {
    let start = (harness.get_captions_x() + (CELL - GLYPH) / 2.0) as usize;
    let middle = (BAR / 2.0) as usize;
    headless.pixels_in(start..start + GLYPH as usize, middle - 1..middle + 2)
}

/// § 2.1, as Windows 11 dims an inactive window's caption: the glyphs turn `ink-faint` at rest, nothing else moves, and
/// the pointer brings `ink` back. Anti-aliasing only blends the ink toward the bar, so a faint glyph never reaches `ink`.
#[test]
fn the_glyphs_turn_ink_faint_while_the_window_is_inactive() {
    let (mut headless, harness) = open();
    let theme = harness.global::<Theme>();
    let (ink, faint) = (rgba(theme.get_ink()), rgba(theme.get_ink_faint()));
    assert!(
        dash_pixels(&headless, &harness)
            .iter()
            .any(|&pixel| near_within(pixel, ink, GLYPH_EDGE)),
        "active: the dash is `ink`"
    );
    harness.set_window_active(false);
    headless.settle();
    let dimmed = dash_pixels(&headless, &harness);
    assert!(
        !dimmed
            .iter()
            .any(|&pixel| near_within(pixel, ink, GLYPH_EDGE)),
        "inactive: no pixel of the dash in `ink`"
    );
    assert!(
        dimmed
            .iter()
            .any(|&pixel| near_within(pixel, faint, GLYPH_EDGE)),
        "inactive: the dash is `ink-faint`"
    );
    hover_cell(&mut headless, &harness, 0);
    assert!(
        dash_pixels(&headless, &harness)
            .iter()
            .any(|&pixel| near_within(pixel, ink, GLYPH_EDGE)),
        "under the pointer the dash is `ink` again"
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

/// A dialog removed while open (its `if` turned off, as a screen that goes) stops counting: Close asks for the window
/// again.
#[test]
fn a_dialog_removed_while_open_leaves_close_to_the_window() {
    let (mut headless, harness) = open();
    harness.set_doomed_open(true);
    headless.settle();
    harness.set_doomed_there(false);
    headless.settle();
    headless.wait(PAST_MODAL_WATCH);
    headless.click(cell_x(&harness, 2), BAR / 2.0);
    headless.settle();
    assert_eq!(harness.get_close_count(), 1, "Close asks for the window");
}

/// Two dialogs open over each other: Close cancels the newer one first, then the older one (`Modal.top` falls back to
/// the dialog under it), and never the window.
#[test]
fn with_two_dialogs_open_close_cancels_the_newer_then_the_older() {
    let (mut headless, harness) = open();
    harness.set_dialog_open(true);
    headless.settle();
    harness.set_doomed_open(true);
    headless.settle();

    headless.click(cell_x(&harness, 2), BAR / 2.0);
    headless.settle();
    assert!(!harness.get_doomed_open(), "the newer dialog cancelled");
    assert!(harness.get_dialog_open(), "the older one still open");

    headless.click(cell_x(&harness, 2), BAR / 2.0);
    headless.settle();
    assert!(!harness.get_dialog_open(), "then the older one cancelled");
    assert_eq!(harness.get_dialog_index(), 1, "through its cancel action");
    assert_eq!(harness.get_close_count(), 0, "the window was never asked");
}
