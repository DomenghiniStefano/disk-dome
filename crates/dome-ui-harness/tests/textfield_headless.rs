//! The TextField off screen (`crates/dome-ui/ui/components/field/text-field.slint`), on its test window
//! `KitTextFieldHarness`: the label above a `control`-tall box and the help under it; a hidden label takes no room; a
//! long help wraps, a long label is cut at the field's edge and does not widen it; the field keeps `field-w-min`
//! squeezed and fills a column that stretches it; a child sits at the box's end, centred in it; hover changes nothing,
//! a disabled field is faded, a read-only one keeps the look; typing reports each edit and Enter, Esc does nothing; the
//! edge turns `accent-text` with the focus and `danger` with an error, whose message adds a red line under the grey
//! help; a click on the label or the icon focuses the text; Tab out turns the keyboard flag on and the next field shows
//! its ring, in `focus` (`ink`); a disabled or read-only field takes no typing, a read-only text can be selected (its
//! `accent-soft` fill); the text starts at the padding, or after the leading icon.
//!
//! `DISKDOME_KIT_SHOTS=<folder>` also saves the window with the error and the ring, for a look.

use std::ops::Range;
use std::path::PathBuf;

use dome_ui_harness::design_system;
use dome_ui_harness::generated::{InputMode, KitTextFieldHarness};
use dome_ui_headless::Headless;
use slint::ComponentHandle;
use slint::platform::Key;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;

// From the spec, in the dark theme and the normal density (the window's defaults).
/// `body` line (`docs/slint.md` › Typography): the label's height.
const LABEL: f32 = 18.0;
/// `field-gap` (Pending design, 4): between the label, the box and each message.
const GAP: f32 = 4.0;
/// `control` (`docs/slint.md` › Sizes and density): the box's height.
const BOX: f32 = 28.0;
/// `caption` line (`docs/slint.md` › Typography): one line of help or error.
const MESSAGE: f32 = 16.0;
/// `field-w` (Pending design, 240): the field's width in a row that does not stretch it.
const FIELD_W: f32 = 240.0;
/// `line`, `accent-text` (a focused edge) and `danger` in the dark theme (`docs/slint.md` › Colour, `docs/slint.md` ›
/// Borders and focus), as the edge pixel reads them (opaque).
const LINE: [u8; 4] = [0x28, 0x2a, 0x2d, 0xff];
const ACCENT_TEXT: [u8; 4] = [0x37, 0xc2, 0xbb, 0xff];
const DANGER: [u8; 4] = [0xf6, 0x6d, 0x67, 0xff];
/// The keyboard ring, `focus` (= `ink`) in the dark theme: not the edge's accent.
const RING: [u8; 4] = [0xe8, 0xea, 0xec, 0xff];
/// The window's ground, `bg` in the dark theme.
const BG: [u8; 4] = [0x0f, 0x11, 0x13, 0xff];
/// A selection's fill as the pixel reads it: `accent-soft` (#37c2bb at 0x38) blended over the field's own ground
/// (#1c1e20) in the dark theme, `SELECTION_TOLERANCE` per channel for the renderer's rounding.
const SELECTION: [u8; 3] = [0x22, 0x42, 0x42];
const SELECTION_TOLERANCE: u8 = 3;
/// The ring is 2 px wide (`border-focus`), 1 px outside the edge (`focus-gap`): its middle is 2 px left of the box.
const RING_OUT: f32 = 2.0;
/// Over the field's text, inside the box.
const TEXT_X: f32 = 60.0;
/// `field-pad-x`, the leading icon (`Size.icon`, normal density) and `label-gap` after it
/// (`crates/dome-ui/ui/components/field/text-field.slint`).
const PAD_X: usize = 6;
const ICON: usize = 16;
const ICON_GAP: usize = 6;
/// The rows the text is read in, inside the box.
const INK_INSET: f32 = 4.0;
/// Inside the box, in its start padding: the field's ground.
const GROUND_X: usize = 3;
/// How far a centred child may be from the exact centre, in pixels.
const CENTRE_TOLERANCE: f32 = 0.5;
/// How far from the field's start the text is looked for, short of its end.
const READ_W: usize = 160;
/// `field-w-min` (Pending design, 80): the narrowest a field goes.
const FIELD_W_MIN: f32 = 80.0;
/// How far each side of a field's right edge a long label's row is read: the «…» before it, the ground after.
const CUT_SPAN: usize = 24;

/// Whether a pixel is the `danger` red of an error rather than the grey ink of a help: red well above green.
fn reddish(pixel: [u8; 4]) -> bool {
    i32::from(pixel[0]) - i32::from(pixel[1]) > 60
}

/// Whether any pixel of the rows `top..top + MESSAGE`, across the field from `left`, is reddish.
fn red_in(headless: &Headless, left: f32, top: f32) -> bool {
    (top as usize..(top + MESSAGE) as usize)
        .any(|y| (left as usize..(left + FIELD_W) as usize).any(|x| reddish(headless.pixel(x, y))))
}

/// The first and last inked column of the box at `left`, `top`, within `columns` of it (counted from `left`).
fn ink(
    headless: &Headless,
    left: usize,
    top: f32,
    columns: Range<usize>,
) -> Option<(usize, usize)> {
    let ground = headless.pixel(left + GROUND_X, (top + BOX / 2.0) as usize);
    headless
        .ink_columns(
            left + columns.start..left + columns.end,
            (top + INK_INSET) as usize..(top + BOX - INK_INSET) as usize,
            ground,
        )
        .map(|(first, last)| (first - left, last - left))
}

fn save_shot(headless: &Headless, name: &str) {
    let Some(folder) = std::env::var_os("DISKDOME_KIT_SHOTS") else {
        return;
    };
    let path = PathBuf::from(folder).join(format!("textfield-{name}.bmp"));
    std::fs::write(&path, headless.bmp()).expect("the shots folder is writable");
}

/// Two turns of the loop, and a fresh frame: a change handler is seen in the next one.
fn settle(headless: &mut Headless) {
    headless.frame();
    headless.request_redraw();
    headless.frame();
}

/// One test: the headless platform is installed once per thread.
#[test]
fn textfield_typing_errors_focus_and_disabled() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitTextFieldHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);

    // The label above, the box under it, the help under the box.
    assert_eq!(
        harness.get_field_box_y(),
        LABEL + GAP,
        "the box sits under its label"
    );
    assert_eq!(
        harness.get_field_box_height(),
        BOX,
        "the box is `control` tall"
    );
    assert_eq!(harness.get_field_width(), FIELD_W);
    assert_eq!(
        harness.get_field_height(),
        LABEL + GAP + BOX + GAP + MESSAGE,
        "label, box and one line of help"
    );

    let left = harness.get_inset();

    // Without an icon the text starts at the padding (plus its first glyph's side bearing); with one, the icon sits
    // there and the same text moves by the icon and its gap.
    let x0 = left as usize;
    let (plain_start, _) =
        ink(&headless, x0, harness.get_plain_y(), 0..READ_W).expect("the text is drawn");
    assert!(
        (PAD_X..PAD_X + 3).contains(&plain_start),
        "no icon: the text starts at the padding, not at {plain_start}"
    );
    let iconed_top = harness.get_iconed_y();
    let (icon_start, icon_end) =
        ink(&headless, x0, iconed_top, 0..PAD_X + ICON).expect("the icon is drawn");
    assert!(
        icon_start >= PAD_X && icon_end < PAD_X + ICON,
        "the icon in its slot"
    );
    let (text_start, _) =
        ink(&headless, x0, iconed_top, PAD_X + ICON..READ_W).expect("the text is drawn");
    assert_eq!(
        text_start,
        plain_start + ICON + ICON_GAP,
        "the text follows the icon"
    );
    let box_middle = harness.get_field_y() + harness.get_field_box_y() + BOX / 2.0;
    let edge = |headless: &Headless| headless.pixel(left as usize, box_middle as usize);
    let ring = |headless: &Headless, y: f32| headless.pixel((left - RING_OUT) as usize, y as usize);
    assert_eq!(edge(&headless), LINE, "the edge at rest is `line`");

    // A hidden label leaves the box at the field's top; a help wraps between words at the field's width; a long
    // label does not widen the field; squeezed, a field keeps `field-w-min`; in a column that stretches it, it fills
    // the column.
    assert_eq!(
        harness.get_hidden_box_y(),
        0.0,
        "a hidden label takes no room"
    );
    assert_eq!(harness.get_wordy_width(), FIELD_W);
    assert!(
        harness.get_wordy_height() > harness.get_terse_height(),
        "a long help wraps onto more lines at the field's width"
    );
    assert_eq!(
        harness.get_long_label_width(),
        FIELD_W,
        "a long label does not widen the field"
    );
    // Cut at the field's edge: ink up to it, the ground past it.
    let label_mid = (harness.get_long_label_y() + LABEL / 2.0) as usize;
    let label_end = (harness.get_long_label_x() + FIELD_W) as usize;
    assert!(
        (label_end - CUT_SPAN..label_end).any(|x| headless.pixel(x, label_mid) != BG),
        "a long label runs to the field's edge"
    );
    assert!(
        (label_end + 1..label_end + CUT_SPAN).all(|x| headless.pixel(x, label_mid) == BG),
        "a long label is cut at the field's edge"
    );
    assert_eq!(
        harness.get_narrow_width(),
        FIELD_W_MIN,
        "never under `field-w-min`"
    );
    assert_eq!(
        harness.get_stretched_width(),
        harness.get_stretched_room(),
        "it stretches to fill its column"
    );

    // A child goes at the box's end, `field-pad-x` from the edge.
    assert_eq!(
        harness.get_end_x(),
        FIELD_W - PAD_X as f32 - harness.get_end_width(),
        "the child sits at the box's end"
    );
    // A child shorter than the box is centred in it, not at its top (a small button is 24 px in the 28 px box).
    assert!(
        harness.get_end_height() < harness.get_end_box_height(),
        "the child is shorter than the box, or the centring proves nothing"
    );
    assert!(
        (harness.get_end_y() - (harness.get_end_box_height() - harness.get_end_height()) / 2.0)
            .abs()
            <= CENTRE_TOLERANCE,
        "the child is centred in the box"
    );

    // Hover changes nothing; a disabled field is faded; a read-only one keeps the look.
    let plain_middle = harness.get_plain_y() + BOX / 2.0;
    headless.hover(TEXT_X, plain_middle);
    settle(&mut headless);
    assert_eq!(
        headless.pixel(x0, plain_middle as usize),
        LINE,
        "hover changes nothing"
    );
    let faded = headless.pixel(x0, (harness.get_off_y() + BOX / 2.0) as usize);
    assert!(faded != LINE && faded != BG, "a disabled field is faded");
    assert_eq!(
        headless.pixel(x0, (harness.get_fixed_y() + BOX / 2.0) as usize),
        LINE,
        "a read-only field keeps the look"
    );

    // A click focuses the text: the edge turns `accent-text`, with no ring (the pointer brought the focus).
    headless.click(TEXT_X, box_middle);
    settle(&mut headless);
    assert!(
        harness.get_field_focus(),
        "a click puts the focus in the text"
    );
    assert_eq!(
        edge(&headless),
        ACCENT_TEXT,
        "a focused edge is `accent-text`"
    );
    assert_eq!(ring(&headless, box_middle), BG, "no ring after a click");

    // Each edit is reported with the text so far; Enter reports the whole text.
    headless.type_text("ab");
    settle(&mut headless);
    assert_eq!(harness.get_field_text(), "ab");
    assert_eq!(harness.get_edits(), 2, "one edit per character");
    assert_eq!(harness.get_last_edit(), "ab");
    headless.press_key(Key::Return);
    assert_eq!(harness.get_accepts(), 1, "Enter accepts");
    assert_eq!(harness.get_last_accept(), "ab");

    // No Esc of its own: the text and the focus stay.
    headless.press_key(Key::Escape);
    settle(&mut headless);
    assert_eq!(harness.get_field_text(), "ab", "Esc leaves the text");
    assert!(harness.get_field_focus(), "Esc leaves the focus");

    // An error turns the edge `danger`, over the focus, and adds its line under the help.
    harness.set_error_text("Too long".into());
    settle(&mut headless);
    assert_eq!(edge(&headless), DANGER, "an error's edge is `danger`");
    assert_eq!(
        harness.get_field_height(),
        LABEL + GAP + BOX + GAP + MESSAGE + GAP + MESSAGE,
        "the error adds a line under the help"
    );
    // The help first, in grey; the error under it, in red.
    let help_top = harness.get_field_y() + LABEL + GAP + BOX + GAP;
    assert!(!red_in(&headless, left, help_top), "the help is first");
    assert!(
        red_in(&headless, left, help_top + MESSAGE + GAP),
        "the error is under the help"
    );
    save_shot(&headless, "error");
    harness.set_error_text("".into());
    settle(&mut headless);
    assert_eq!(
        edge(&headless),
        ACCENT_TEXT,
        "no error, the focus edge again"
    );

    // Tab out turns the keyboard flag on: the next field shows its ring.
    headless.press_key(Key::Tab);
    settle(&mut headless);
    assert!(harness.get_other_focus(), "Tab moves to the next field");
    assert!(
        harness.global::<InputMode>().get_keyboard(),
        "Tab out of a field is keyboard navigation"
    );
    let other_middle = harness.get_other_y() + BOX / 2.0;
    assert_eq!(
        ring(&headless, other_middle),
        RING,
        "the keyboard ring shows"
    );
    save_shot(&headless, "ring");

    // A click on the label puts the focus back in its text, and the ring goes with the pointer.
    headless.click(TEXT_X, harness.get_field_y() + LABEL / 2.0);
    settle(&mut headless);
    assert!(harness.get_field_focus(), "the label focuses its field");
    assert!(!harness.global::<InputMode>().get_keyboard());
    assert_eq!(
        ring(&headless, box_middle),
        BG,
        "no ring after the label's click"
    );

    // A disabled field takes no typing; a read-only one neither.
    headless.click(TEXT_X, harness.get_off_y() + BOX / 2.0);
    headless.type_text("z");
    settle(&mut headless);
    assert_eq!(harness.get_off_text(), "kept");
    headless.click(TEXT_X, harness.get_fixed_y() + BOX / 2.0);
    headless.type_text("z");
    settle(&mut headless);
    assert_eq!(harness.get_fixed_text(), "fixed");

    // The read-only text can be selected: a double click marks its word.
    let fixed_middle = (harness.get_fixed_y() + BOX / 2.0) as usize;
    let text_row = |headless: &Headless| -> Vec<[u8; 4]> {
        (x0..x0 + READ_W)
            .map(|x| headless.pixel(x, fixed_middle))
            .collect()
    };
    // The selection's own fill is looked for, not any change of the row (a drawn caret would change it too).
    let selected = |headless: &Headless| -> bool {
        text_row(headless).iter().any(|pixel| {
            SELECTION
                .iter()
                .zip(pixel)
                .all(|(want, got)| want.abs_diff(*got) <= SELECTION_TOLERANCE)
        })
    };
    assert!(!selected(&headless), "nothing is selected before");
    headless.double_click(x0 as f32 + PAD_X as f32 + 4.0, fixed_middle as f32);
    settle(&mut headless);
    assert!(
        selected(&headless),
        "a double click selects the read-only text: its `accent-soft` fill"
    );

    // A click on the leading icon puts the focus in the text.
    headless.click(
        x0 as f32 + (PAD_X + ICON / 2) as f32,
        harness.get_iconed_y() + BOX / 2.0,
    );
    settle(&mut headless);
    assert!(
        harness.get_iconed_focus(),
        "a click on the icon focuses the text"
    );
}
