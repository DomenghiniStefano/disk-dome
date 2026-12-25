//! The Combobox off screen (`crates/dome-ui/ui/components/combobox/combobox.slint`), on its test window
//! `KitComboboxHarness`: the closed button drawn exactly as a Select's; the popup with its search field, at least as
//! wide as the list's minimum; typing in the field narrowing the list while the focus stays there (the pointer over the
//! list included), Space typing too; ↑ ↓ (stopping at the end), Home, End, PgUp, PgDn and Enter driving the list; a
//! disabled item never chosen; an item found by a hidden keyword; «No results»; Esc clearing the search first, then
//! closing; Esc, Tab and Shift+Tab closing with the search dropped; typing on the closed combobox opening it with that
//! text; a disabled combobox; and a long list low in the window opening above,
//! showing a search's first match at its top, and staying above, attached to its button, while the search shortens it;
//! a row's tooltip going when typing takes the row out of the list, and the field's clear «x» saying what it does over
//! the list.
//!
//! `DISKDOME_KIT_SHOTS=<folder>` also saves the combobox closed, open, filtered, empty and opened above, in both
//! themes, for a look.

use std::path::PathBuf;
use std::time::Duration;

use dome_ui_harness::design_system;
use dome_ui_harness::generated::{KitComboboxHarness, KitComboboxProbe, Theme, ThemeMode};
use dome_ui_headless::Headless;
use i_slint_backend_testing::ElementHandle;
use slint::platform::Key;
use slint::{ComponentHandle, Model};
use support::bubble;

mod support;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// `Size.control` at normal density: the closed combobox is a normal `secondary` button
/// (`crates/dome-ui/ui/components/button/button.slint`, `docs/slint.md` › Sizes and density).
const CONTROL: f32 = 28.0;
/// `Size.menu-item` at normal density.
const ROW: f32 = 24.0;
/// From the button's bottom edge to the search field's top: `popup-gap` 4, the frame's 1 px edge, `menu-pad` 4.
const FIELD_TOP: f32 = 9.0;
const POPUP_GAP: f32 = 4.0;
/// From the field's bottom to the first row's top: `menu-pad` 4 between them.
const FIELD_GAP: f32 = 4.0;
/// `Size.menu-min`: the list is never narrower (`select/select.slint`, `menu/menu-list.slint`), and
/// `popup-margin`, where it starts from the window's left edge.
const LIST_MIN: f32 = 200.0;
const MARGIN: f32 = 8.0;
/// A point inside the list's rows and the field's text, away from the frame's edge.
const ROW_X: f32 = 40.0;
/// Past the popup's fade-in (`Motion.base`), with room for a busy machine.
const FADE: Duration = Duration::from_millis(300);
/// Past a closed list's exit fade (`Motion.fast`, 90 ms), with a margin: its popup is gone and a choice made in it has
/// arrived.
const MENU_FADE: Duration = Duration::from_millis(150);
/// How many moves the pointer's sweep over the list takes.
const STEPS: u32 = 10;
/// Past `Motion.tooltip-delay` (500 ms), with a margin for a busy CI machine.
const AFTER_DELAY: Duration = Duration::from_millis(700);
/// How far into a tooltip's bubble its pixels are read, from its top and either side of its middle: well inside even
/// the smallest bubble (`tooltip-bubble.slint`).
const BUBBLE_IN: f32 = 6.0;

// The harness's entries: 0 «Video», 1 .mp4, 2 .mkv, 3 .mov, 4 —, 5 «Image», 6 .png, 7 .jpg, 8 .jpeg, 9 .psd
// (disabled), 10 .gif.
const MP4: i32 = 1;
const MKV: i32 = 2;
const MOV: i32 = 3;
/// .png, found by its keyword «screenshot» too.
const PNG: i32 = 6;
const JPG: i32 = 7;
const JPEG: i32 = 8;
const GIF: i32 = 10;
/// .psd, disabled with a reason.
const PSD: usize = 9;
/// The long list's «Item 0», «Item 15», and «Item 21»: the last of the twelve items holding «1».
const ITEM_0: i32 = 0;
const ITEM_15: i32 = 15;
const ITEM_21: i32 = 21;

fn save_shot(headless: &Headless, name: &str) {
    let Some(folder) = std::env::var_os("DISKDOME_KIT_SHOTS") else {
        return;
    };
    let path = PathBuf::from(folder).join(format!("combobox-{name}.bmp"));
    std::fs::write(&path, headless.bmp()).expect("the shots folder is writable");
}

/// How far, summed over red, green and blue, a pixel of the window's ground may be from it under the fading edge of a
/// popup's shadow; the popup's own surface (`raised` on `bg`) is three times as far.
const SHADOW_TOLERANCE: u32 = 12;

/// Whether a pixel shows the window's ground, a popup's shadow aside.
fn on_ground(pixel: [u8; 4], ground: [u8; 4]) -> bool {
    let distance: u32 = pixel
        .iter()
        .zip(ground)
        .take(3)
        .map(|(a, b)| u32::from(a.abs_diff(b)))
        .sum();
    distance <= SHADOW_TOLERANCE
}

fn selections(harness: &KitComboboxHarness) -> i32 {
    harness.global::<KitComboboxProbe>().get_selections()
}

/// Types text key after key, a frame after each, as a user types.
fn type_keys(headless: &mut Headless, text: &str) {
    for c in text.chars() {
        headless.type_text(&c.to_string());
        headless.frame();
    }
}

/// A key and a frame, so a change handler it sets off has run before the next key.
fn key(headless: &mut Headless, key: Key) {
    headless.press_key(key);
    headless.frame();
    headless.frame();
}

/// Enter on the highlighted row: the list closes at once, and the choice arrives after its exit fade.
fn choose(headless: &mut Headless) {
    key(headless, Key::Return);
    headless.wait(MENU_FADE);
}

/// The top combobox opened by a click, its fade run. A list closed just before fades out first (`Motion.fast`): until
/// then its popup takes the click.
fn open_by_click(headless: &mut Headless, harness: &KitComboboxHarness) {
    headless.wait(MENU_FADE);
    headless.click(ROW_X, CONTROL / 2.0);
    headless.wait(FADE);
    assert!(harness.get_pick_open(), "a click opens the list");
}

/// One test: the headless platform is installed once per thread.
#[test]
fn combobox_searches_by_keyboard_and_pointer() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitComboboxHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.frame();
    // The window's ground, read where nothing is drawn.
    let ground_at = (WIDTH as usize - 2, HEIGHT as usize / 2);
    let ground = headless.pixel(ground_at.0, ground_at.1);
    let field_y = CONTROL + FIELD_TOP + CONTROL / 2.0;
    let row = |index: f32| CONTROL + FIELD_TOP + CONTROL + FIELD_GAP + ROW * index + ROW / 2.0;
    save_shot(&headless, "closed");

    // Closed, it is the Select's button: a normal button's height, and a Select with the same items and choice is
    // drawn pixel for pixel the same.
    assert_eq!(harness.get_pick_height(), CONTROL);
    let width = harness.get_twin_select_width();
    assert_eq!(harness.get_twin_combobox_width(), width);
    let left = WIDTH as usize / 2;
    let (select_y, combobox_y) = (
        harness.get_twin_select_y() as usize,
        harness.get_twin_combobox_y() as usize,
    );
    for y in 0..CONTROL as usize {
        for x in left..left + width as usize {
            assert_eq!(
                headless.pixel(x, select_y + y),
                headless.pixel(x, combobox_y + y),
                "the closed combobox differs from the select at ({x}, {y})"
            );
        }
    }

    // A click opens it with the search field on top, the list at least `menu-min` wide.
    open_by_click(&mut headless, &harness);
    save_shot(&headless, "open");
    assert_ne!(
        headless.pixel((MARGIN + LIST_MIN) as usize - 2, field_y as usize),
        ground,
        "the popup is at least as wide as the list's minimum"
    );

    // Typing goes into the field: «jp» leaves the Image title, .jpg and .jpeg. End reaches .jpeg, Enter chooses it by
    // its place in the whole list, closes the list and gives the focus back.
    type_keys(&mut headless, "jp");
    headless.wait(FADE);
    save_shot(&headless, "filtered");
    key(&mut headless, Key::End);
    key(&mut headless, Key::DownArrow);
    choose(&mut headless);
    assert_eq!(
        harness.get_current(),
        JPEG,
        "End, then Enter, in the narrowed list; ↓ stops at its end"
    );
    assert_eq!(selections(&harness), 1);
    assert_eq!(
        harness.global::<KitComboboxProbe>().get_last_selected(),
        JPEG
    );
    assert!(!harness.get_pick_open(), "choosing closes the list");

    // ↓ opens on the chosen item; ↓ reaches .psd, disabled: Enter does nothing. Esc closes without choosing.
    key(&mut headless, Key::DownArrow);
    assert!(harness.get_pick_open(), "↓ on the button opens the list");
    key(&mut headless, Key::DownArrow);
    key(&mut headless, Key::Return);
    assert!(
        harness.get_pick_open(),
        "Enter on a disabled item does nothing"
    );
    key(&mut headless, Key::Escape);
    assert!(!harness.get_pick_open(), "Esc closes the list");
    assert_eq!(harness.get_current(), JPEG);
    assert_eq!(selections(&harness), 1);

    // Typing on the closed combobox opens it with that letter in the field, the caret after it: «m», then «o», is
    // «mo», whose first match .mov Enter chooses.
    type_keys(&mut headless, "m");
    assert!(
        harness.get_pick_open(),
        "a letter on the closed combobox opens it"
    );
    type_keys(&mut headless, "o");
    choose(&mut headless);
    assert_eq!(
        harness.get_current(),
        MOV,
        "the search goes on after the first letter"
    );
    assert_eq!(selections(&harness), 2);

    // The pointer over the list highlights a row but leaves the focus in the field: «gi» still types there.
    open_by_click(&mut headless, &harness);
    headless.sweep((ROW_X, CONTROL / 2.0), (ROW_X, row(2.0)), STEPS);
    type_keys(&mut headless, "gi");
    choose(&mut headless);
    assert_eq!(
        harness.get_current(),
        GIF,
        "typing after the pointer crossed the list"
    );
    assert_eq!(selections(&harness), 3);

    // Home and End in the field move in the list: «p» leaves .mp4 … .psd; End, then Home, is .mp4.
    open_by_click(&mut headless, &harness);
    type_keys(&mut headless, "p");
    key(&mut headless, Key::End);
    key(&mut headless, Key::Home);
    choose(&mut headless);
    assert_eq!(
        harness.get_current(),
        MP4,
        "Home goes back to the first match"
    );
    assert_eq!(selections(&harness), 4);

    // PgUp in the field moves a page up the list: from .psd, disabled, to .mp4, which Enter chooses again (no new
    // `selected`, the list closes).
    open_by_click(&mut headless, &harness);
    type_keys(&mut headless, "p");
    key(&mut headless, Key::End);
    key(&mut headless, Key::PageUp);
    choose(&mut headless);
    assert!(!harness.get_pick_open(), "PgUp went up to an enabled item");
    assert_eq!(harness.get_current(), MP4);

    // Nothing matches: «No results» shows in the list's first row, and Enter chooses nothing.
    open_by_click(&mut headless, &harness);
    type_keys(&mut headless, "zz");
    headless.wait(FADE);
    save_shot(&headless, "empty");
    let first_row = row(0.0) as usize;
    let list_ground = headless.pixel(MARGIN as usize + 4, first_row);
    assert!(
        headless
            .ink_columns(
                ROW_X as usize..LIST_MIN as usize,
                first_row - 6..first_row + 6,
                list_ground
            )
            .is_some(),
        "the list says there is nothing"
    );
    key(&mut headless, Key::Return);
    assert!(harness.get_pick_open(), "Enter with no match does nothing");
    key(&mut headless, Key::Escape);
    key(&mut headless, Key::Escape);
    assert_eq!(selections(&harness), 4);

    // Closing dropped the search: ↓ opens on the whole list, on .mp4, and ↓ is .mkv.
    key(&mut headless, Key::DownArrow);
    key(&mut headless, Key::DownArrow);
    choose(&mut headless);
    assert_eq!(harness.get_current(), MKV, "the list opens whole again");
    assert_eq!(selections(&harness), 5);

    // Space edits the text: «jp» Space «e» is «jp e», which matches nothing, so Enter chooses nothing. (The query is
    // trimmed, so «jp » alone could not tell a typed Space from a swallowed one; with it swallowed «jpe» would match
    // .jpeg.)
    open_by_click(&mut headless, &harness);
    type_keys(&mut headless, "jp");
    key(&mut headless, Key::Space);
    assert!(harness.get_pick_open(), "Space types, it does not choose");
    type_keys(&mut headless, "e");
    key(&mut headless, Key::Return);
    assert!(
        harness.get_pick_open(),
        "«jp e» matches nothing: Enter leaves the list open"
    );
    assert_ne!(harness.get_current(), JPEG, "the Space was typed, not lost");
    assert_eq!(selections(&harness), 5, "Enter chose nothing");
    key(&mut headless, Key::Escape);
    key(&mut headless, Key::Escape);
    assert_eq!(selections(&harness), 5);
    // Without the stray Space, the first match of «jp» is what Enter chooses.
    open_by_click(&mut headless, &harness);
    type_keys(&mut headless, "jp");
    choose(&mut headless);
    assert_eq!(harness.get_current(), JPG, "the first match of «jp»");
    assert_eq!(selections(&harness), 6);

    // Tab and Shift+Tab close the list too.
    open_by_click(&mut headless, &harness);
    key(&mut headless, Key::Tab);
    assert!(!harness.get_pick_open(), "Tab closes the list");
    open_by_click(&mut headless, &harness);
    key(&mut headless, Key::Backtab);
    assert!(!harness.get_pick_open(), "Shift+Tab closes the list");

    // A disabled combobox does not open.
    headless.click(
        WIDTH as f32 / 2.0 + ROW_X,
        harness.get_disabled_y() + CONTROL / 2.0,
    );
    headless.frame();
    assert!(
        !harness.get_disabled_open(),
        "a disabled combobox stays shut"
    );

    // A long list low in the window has more room above: it opens above its button, cut to the room up to the
    // window's margin, and scrolls.
    let long_x = harness.get_long_x() + ROW_X;
    let long_y = harness.get_long_y();
    // Each open follows a list that closed: it fades out first (`Motion.fast`), and until then its popup takes the click.
    let open_long = |headless: &mut Headless| {
        headless.wait(MENU_FADE);
        headless.click(long_x, long_y + CONTROL / 2.0);
        headless.wait(FADE);
        assert!(harness.get_long_open());
    };
    open_long(&mut headless);
    save_shot(&headless, "above");
    let just_above = (long_x as usize, long_y as usize - FIELD_TOP as usize - 2);
    let just_below = (
        long_x as usize,
        (long_y + CONTROL) as usize + FIELD_TOP as usize + 2,
    );
    // Right of the select above the list, which is drawn there too.
    let row_x = (harness.get_long_x() + LIST_MIN * 3.0 / 4.0) as usize;
    let high_up = (row_x, (MARGIN + FIELD_GAP) as usize);
    assert_ne!(
        headless.pixel(just_above.0, just_above.1),
        ground,
        "opened above"
    );
    assert_ne!(
        headless.pixel(high_up.0, high_up.1),
        ground,
        "up to the margin"
    );

    // End scrolls to the last item, highlighted at the list's bottom; a search then shows its first match at the top
    // of the list, highlighted, and the rows under it plain.
    key(&mut headless, Key::End);
    let last_bottom = long_y - FIELD_TOP;
    let above_button = |headless: &Headless, rows: f32| {
        headless.pixel(row_x, (last_bottom - ROW * rows + ROW / 2.0) as usize)
    };
    assert_ne!(
        above_button(&headless, 1.0),
        above_button(&headless, 2.0),
        "End shows the last item, highlighted"
    );
    type_keys(&mut headless, "item");
    headless.wait(FADE);
    // The popup's top is at the margin; its field starts after the edge and the padding.
    let first_top = MARGIN + FIELD_TOP - POPUP_GAP + CONTROL + FIELD_GAP;
    let at_row = |headless: &Headless, index: f32| {
        headless.pixel(row_x, (first_top + ROW * index + ROW / 2.0) as usize)
    };
    assert_ne!(
        at_row(&headless, 0.0),
        at_row(&headless, 1.0),
        "the first match is at the top, highlighted"
    );
    assert_eq!(
        at_row(&headless, 1.0),
        at_row(&headless, 2.0),
        "only the first match is highlighted"
    );
    choose(&mut headless);
    assert_eq!(
        harness.get_long_current(),
        ITEM_0,
        "the first match was the one at the top"
    );

    // «1» leaves twelve items: the list shortens toward its button and stays above it. PgDn goes a page, to the end.
    open_long(&mut headless);
    type_keys(&mut headless, "1");
    headless.wait(FADE);
    save_shot(&headless, "above-filtered");
    assert_ne!(
        headless.pixel(just_above.0, just_above.1),
        ground,
        "still above, attached to its button"
    );
    assert!(
        on_ground(headless.pixel(high_up.0, high_up.1), ground),
        "shorter, from the top"
    );
    key(&mut headless, Key::PageDown);
    choose(&mut headless);
    assert_eq!(
        harness.get_long_current(),
        ITEM_21,
        "PgDn in the narrowed list"
    );

    // «15» leaves one item, which would fit below: the list keeps the side it opened on.
    open_long(&mut headless);
    type_keys(&mut headless, "15");
    headless.wait(FADE);
    assert_ne!(
        headless.pixel(just_above.0, just_above.1),
        ground,
        "kept above"
    );
    assert!(
        on_ground(headless.pixel(just_below.0, just_below.1), ground),
        "not moved below"
    );
    choose(&mut headless);
    assert_eq!(harness.get_long_current(), ITEM_15, "the one match");

    // The light theme, for a look.
    harness.global::<Theme>().set_mode(ThemeMode::Light);
    headless.wait(FADE);
    save_shot(&headless, "light-closed");
    open_by_click(&mut headless, &harness);
    type_keys(&mut headless, "jp");
    headless.wait(FADE);
    save_shot(&headless, "light-filtered");
    key(&mut headless, Key::Escape);
}

/// Esc in two steps, as Windows and Radix: with text, the first clears it and the list stays open on the whole list;
/// on the empty field the second closes it, choosing nothing.
#[test]
fn the_first_esc_clears_the_search_and_the_second_closes() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitComboboxHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.frame();

    open_by_click(&mut headless, &harness);
    type_keys(&mut headless, "jp");
    key(&mut headless, Key::Escape);
    assert!(harness.get_pick_open(), "the first Esc keeps the list open");
    // Cleared: the whole list's first item is highlighted, where «jp» had .jpg.
    choose(&mut headless);
    assert_eq!(harness.get_current(), MP4, "the search was cleared");

    open_by_click(&mut headless, &harness);
    type_keys(&mut headless, "jp");
    key(&mut headless, Key::Escape);
    key(&mut headless, Key::Escape);
    assert!(!harness.get_pick_open(), "the second Esc closes the list");
    headless.wait(MENU_FADE);
    assert_eq!(harness.get_current(), MP4, "nothing chosen");
    assert_eq!(selections(&harness), 1);
}

/// The search finds an item by a hidden keyword (cmdk's `keywords`): «shot» is in no label, only in .png's
/// «screenshot», so .png is the first and only match Enter chooses.
#[test]
fn the_search_finds_an_item_by_its_keywords() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitComboboxHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.frame();

    open_by_click(&mut headless, &harness);
    type_keys(&mut headless, "SHOT");
    choose(&mut headless);
    assert_eq!(
        harness.get_current(),
        PNG,
        "found by its keyword, case ignored"
    );
}

/// Typing that takes the row under the pointer out of the list takes its tooltip away too: the row is gone and cannot
/// put it away itself.
#[test]
fn typing_that_removes_a_row_takes_its_tooltip_away() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitComboboxHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.frame();
    let row = |index: f32| CONTROL + FIELD_TOP + CONTROL + FIELD_GAP + ROW * index + ROW / 2.0;
    let reason = harness
        .global::<KitComboboxProbe>()
        .get_entries()
        .row_data(PSD)
        .expect("the disabled entry")
        .reason
        .to_string();

    // «p» leaves 0 «Video», 1 .mp4, 2 «Image», 3 .png, 4 .jpg, 5 .jpeg, 6 .psd: the pointer rests on .psd.
    open_by_click(&mut headless, &harness);
    type_keys(&mut headless, "p");
    headless.sweep((ROW_X, CONTROL / 2.0), (ROW_X, row(6.0)), STEPS);
    headless.wait(AFTER_DELAY);
    assert_eq!(
        bubble(&harness).as_deref(),
        Some(reason.as_str()),
        "the disabled item says why"
    );

    // «pg» leaves «Image» and .jpg: the list stays open, and .psd's tooltip has gone with its row.
    type_keys(&mut headless, "g");
    headless.frame();
    assert!(harness.get_pick_open(), "the list stays open");
    assert_eq!(bubble(&harness), None, "the tooltip goes with its row");
}

/// The search field's own tooltips are drawn over the list as its rows' are: the clear «x»'s, under it, after the delay.
#[test]
fn the_search_fields_clear_tooltip_shows_over_the_list() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitComboboxHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.frame();
    let row = |index: f32| CONTROL + FIELD_TOP + CONTROL + FIELD_GAP + ROW * index + ROW / 2.0;
    open_by_click(&mut headless, &harness);
    type_keys(&mut headless, "p");
    headless.wait(FADE);

    // The one button in the popup, left of the other comboboxes: the field's clear «x».
    let clear = ElementHandle::find_by_element_type_name(&harness, "Button")
        .find(|button| {
            let at = button.absolute_position();
            at.y > CONTROL && at.x < WIDTH as f32 / 2.0
        })
        .expect("the field's clear x");
    let (at, size) = (clear.absolute_position(), clear.size());
    let centre = (at.x + size.width / 2.0, at.y + size.height / 2.0);
    // Just under the «x», where its bubble starts: the list's rows.
    let below = |headless: &Headless| -> Vec<[u8; 4]> {
        let top = at.y + size.height + POPUP_GAP + BUBBLE_IN;
        let rows = top as usize..(top + BUBBLE_IN) as usize;
        let columns = (centre.0 - BUBBLE_IN) as usize..(centre.0 + BUBBLE_IN) as usize;
        rows.flat_map(|row| columns.clone().map(move |column| (column, row)))
            .map(|(column, row)| headless.pixel(column, row))
            .collect()
    };
    headless.sweep((ROW_X, row(1.0)), centre, STEPS);
    headless.frame();
    let list_only = below(&headless);
    assert_eq!(bubble(&harness), None, "no tooltip before the delay");
    headless.wait(AFTER_DELAY);
    assert!(
        bubble(&harness).is_some(),
        "the clear «x» says what it does"
    );
    assert_ne!(
        below(&headless),
        list_only,
        "its bubble is drawn over the list, not under it"
    );
}
