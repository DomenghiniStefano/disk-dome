//! The Label off screen (`crates/dome-ui/ui/components/label/label.slint`, `docs/slint.md` › Typography), on its test
//! window `KitLabelHarness`: a text that fits is not cut and one in a narrow box is, on one line; a sentence wraps
//! between words and a path anywhere, neither cut; `max-lines` holds a text to that many lines of the font, cut, with
//! nothing drawn under them; a wrapped text starts at the top of a taller box; `overline` upper-cases its text. A
//! `SelectableLabel` is selected by a drag and by Ctrl+A, cleared by a click, a right click on it reaches the context
//! menu's area and keeps the selection for «Copy», a double click selects a word and a triple click the line, and Tab
//! reaches it.

use dome_ui_harness::design_system;
use dome_ui_harness::generated::KitLabelHarness;
use std::time::Duration;

use dome_ui_headless::Headless;
use slint::ComponentHandle;
use slint::platform::Key;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// `Type.line(body)`: a single-line label is exactly that tall (`docs/slint.md` › Typography).
const BODY_LINE: f32 = 18.0;
/// Longer than a double click's interval: the next click counts as a first one.
const CLICK_PAUSE: Duration = Duration::from_secs(1);

/// Two turns of the loop: a change handler is seen in the next one.
fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}

/// One test: the headless platform is installed once per thread.
#[test]
fn label_cuts_wraps_and_holds_to_lines() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitLabelHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);

    // One line: a short text fits, a long one in the narrow box is cut, and both are one body line tall.
    assert!(!harness.get_short_cut(), "a text that fits is not cut");
    assert!(harness.get_long_cut(), "a long text in a narrow box is cut");
    assert_eq!(harness.get_single_height(), BODY_LINE);

    // Wrapped between words: several lines, nothing cut.
    assert!(!harness.get_sentence_cut(), "a wrapped sentence is not cut");
    assert!(
        harness.get_sentence_height() > 3.0 * BODY_LINE,
        "it takes several lines: {}",
        harness.get_sentence_height()
    );
    // A path has no spaces: it wraps anywhere, nothing cut.
    assert!(
        !harness.get_path_cut(),
        "a path wrapped anywhere is not cut"
    );
    assert!(
        harness.get_path_height() > BODY_LINE,
        "it takes more than one line: {}",
        harness.get_path_height()
    );

    // Held to two and to three lines: each is that many lines of the font (2 : 3), shorter than the whole text,
    // and cut.
    let two = harness.get_two_height();
    let three = harness.get_three_height();
    assert!(
        (two * 3.0 - three * 2.0).abs() < 0.01,
        "two and three lines step by the same line: {two} and {three}"
    );
    assert!(
        three < harness.get_sentence_height(),
        "held shorter than the whole text"
    );
    assert!(harness.get_two_cut(), "a text held to two lines is cut");

    // Nothing is drawn under the second line: the band of one more line under it is the window's ground.
    let x0 = harness.get_two_x() as usize;
    let top = (harness.get_two_y() + two).ceil() as usize + 1;
    let ground = headless.pixel(WIDTH as usize - 4, HEIGHT as usize - 4);
    let drawn = (top..top + (two / 2.0) as usize)
        .flat_map(|y| (x0..x0 + harness.get_narrow() as usize).map(move |x| (x, y)))
        .filter(|&(x, y)| headless.pixel(x, y) != ground)
        .count();
    assert_eq!(drawn, 0, "nothing drawn under the second line");

    // Selectable: nothing is selected at rest; a drag across the text selects it.
    let y = harness.get_pick_y() + BODY_LINE / 2.0;
    let (x, width) = (harness.get_pick_x(), harness.get_pick_width());
    assert!(!harness.get_pick_selected(), "nothing selected at rest");
    headless.press(x + 1.0, y);
    headless.hover(x + width - 1.0, y);
    headless.release(x + width - 1.0, y);
    settle(&mut headless);
    assert!(harness.get_pick_selected(), "a drag selects the text");

    // A right click on it still reaches the area that asks for a context menu, and keeps the selection for «Copy».
    headless.right_click(x + 4.0, y);
    settle(&mut headless);
    assert_eq!(
        harness.get_menu_requests(),
        1,
        "the right click asks for the menu"
    );
    assert!(
        harness.get_pick_selected(),
        "the selection stays for the menu"
    );

    // A click elsewhere in the text clears it; Ctrl+A selects it all again.
    headless.click(x + 4.0, y);
    settle(&mut headless);
    assert!(!harness.get_pick_selected(), "a click clears the selection");
    headless.press_text_with(Key::Control, "a");
    settle(&mut headless);
    assert!(harness.get_pick_selected(), "Ctrl+A selects the whole text");

    // A double click selects the word under it, a third click the whole line: the selection's fill covers more of the
    // label. Counted as the pixels that differ from the label with nothing selected.
    headless.wait(CLICK_PAUSE);
    headless.click(x + 4.0, y);
    headless.wait(CLICK_PAUSE);
    settle(&mut headless);
    let band = |headless: &Headless| {
        let top = harness.get_pick_y() as usize;
        let left = x as usize;
        (top..top + BODY_LINE as usize)
            .flat_map(|row| (left..left + width as usize).map(move |column| (column, row)))
            .map(|(column, row)| headless.pixel(column, row))
            .collect::<Vec<_>>()
    };
    let rest = band(&headless);
    let selected = |headless: &Headless| {
        band(headless)
            .iter()
            .zip(&rest)
            .filter(|(now, before)| now != before)
            .count()
    };
    headless.double_click(x + 4.0, y);
    settle(&mut headless);
    let word = selected(&headless);
    assert!(word > 0, "a double click selects a word");
    headless.click(x + 4.0, y);
    settle(&mut headless);
    let line = selected(&headless);
    assert!(
        line > 3 * word,
        "a triple click selects the line, not the word: {line} against {word}"
    );

    // Tab reaches it: Shift+Tab takes the focus away (Ctrl+A then selects nothing), Tab brings it back.
    headless.press_key_with(Key::Shift, Key::Tab);
    settle(&mut headless);
    headless.press_text_with(Key::Control, "a");
    settle(&mut headless);
    assert!(!harness.get_pick_selected(), "the focus left the label");
    headless.press_key(Key::Tab);
    settle(&mut headless);
    headless.press_text_with(Key::Control, "a");
    settle(&mut headless);
    assert!(harness.get_pick_selected(), "Tab reaches the label");

    // Overline: lower case is drawn upper-cased, as wide as the same word typed in capitals.
    assert_eq!(
        harness.get_lower_width(),
        harness.get_upper_width(),
        "an overline upper-cases its text"
    );

    // A wrapped text starts at the top of a taller box: ink on its first line, none under it.
    let (left, right) = (
        harness.get_tall_x() as usize,
        (harness.get_tall_x() + harness.get_narrow()) as usize,
    );
    let top = harness.get_tall_y() as usize;
    let ground = headless.pixel(WIDTH as usize - 4, HEIGHT as usize - 4);
    assert!(
        headless
            .ink_columns(left..right, top..top + BODY_LINE as usize, ground)
            .is_some(),
        "the text is on the first line"
    );
    let under = top + BODY_LINE as usize + 2;
    assert_eq!(
        headless.ink_columns(
            left..right,
            under..top + harness.get_tall_height() as usize,
            ground
        ),
        None,
        "nothing under the first line"
    );
}
