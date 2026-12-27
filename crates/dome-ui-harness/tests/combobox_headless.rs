//! The Combobox off screen (`crates/dome-ui/ui/components/combobox/combobox.slint`), on its test window
//! `KitComboboxHarness`: the closed button drawn exactly as a Select's; the popup with its search field, at least as
//! wide as the list's minimum; typing in the field narrowing the list while the focus stays there (the pointer over the
//! list included), Space typing too; ↑ ↓ (stopping at the end), Home, End, PgUp, PgDn and Enter driving the list; a
//! disabled item never chosen; an item found by a hidden keyword; «No results»; Esc clearing the search first, then
//! closing; Esc, Tab and Shift+Tab closing with the search dropped; typing on the closed combobox opening it with that
//! text; a disabled combobox; and a long list low in the window opening above, its highlight jumping at once with none
//! left fading behind,
//! showing a search's first match at its top, and staying above, attached to its button, while the search shortens it;
//! a row's tooltip going when typing takes the row out of the list, and the field's clear «x» saying what it does over
//! the list; a click on another control over the open list keeping the focus there; «No results» announced; the
//! search field named by its placeholder and the highlighted row said as the selected list item.
//!
//! `DISKDOME_KIT_SHOTS=<folder>` also saves the combobox closed, open, filtered, empty and opened above, in both
//! themes, for a look.

use crate::generated::{KitComboboxHarness, KitComboboxProbe, Theme, ThemeMode};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{bubble, named, only};
use dome_ui_headless::waits::{PAST_BASE, PAST_FAST, PAST_TOOLTIP_DELAY};
use i_slint_backend_testing::{AccessibleLiveness, AccessibleRole, ElementHandle};
use slint::platform::Key;
use slint::{ComponentHandle, Model};

dome_ui_harness::test_window!("kit-combobox-harness");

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
/// How many moves the pointer's sweep over the list takes.
const STEPS: u32 = 10;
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

/// The prefix of this test's shots (`Headless::save_shot`).
const SHOTS: &str = "combobox";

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

/// Enter on the highlighted row: the list closes at once, and the choice arrives after its exit fade.
fn choose(headless: &mut Headless) {
    headless.key(Key::Return);
    headless.wait(PAST_FAST);
}

/// The top combobox opened by a click, its fade run. A list closed just before fades out first (`Motion.fast`): until
/// then its popup takes the click.
fn open_by_click(headless: &mut Headless, harness: &KitComboboxHarness) {
    headless.wait(PAST_FAST);
    headless.click(ROW_X, CONTROL / 2.0);
    headless.wait(PAST_BASE);
    assert!(harness.get_pick_open(), "a click opens the list");
}

/// The harness shown off screen.
fn shown() -> (Headless, KitComboboxHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitComboboxHarness::new().expect("the harness compiles");
    // The words are checked in English whatever the PC's language is.
    slint::select_bundled_translation("en").expect("English is the source");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.frame();
    (headless, harness)
}

/// The window's ground, read where nothing is drawn.
fn ground(headless: &Headless) -> [u8; 4] {
    headless.pixel(WIDTH as usize - 2, HEIGHT as usize / 2)
}

/// The centre of the row at `index` in the top combobox's list, under its search field.
fn row_y(index: f32) -> f32 {
    CONTROL + FIELD_TOP + CONTROL + FIELD_GAP + ROW * index + ROW / 2.0
}

/// «jp» typed in the list a click opens: it leaves the Image title, .jpg and .jpeg.
fn search_jp(headless: &mut Headless, harness: &KitComboboxHarness) {
    open_by_click(headless, harness);
    headless.type_keys("jp");
    headless.wait(PAST_BASE);
}

/// End reaches the last match, ↓ stops there, Enter chooses it.
fn choose_the_last_match(headless: &mut Headless) {
    headless.key(Key::End);
    headless.key(Key::DownArrow);
    choose(headless);
}

/// .jpeg chosen through the search «jp».
fn choose_jpeg(headless: &mut Headless, harness: &KitComboboxHarness) {
    search_jp(headless, harness);
    choose_the_last_match(headless);
}

/// The pointer swept over the open list, then «gi» typed and chosen: .gif.
fn choose_gif_past_the_pointer(headless: &mut Headless, harness: &KitComboboxHarness) {
    open_by_click(headless, harness);
    headless.sweep((ROW_X, CONTROL / 2.0), (ROW_X, row_y(2.0)), STEPS);
    headless.type_keys("gi");
    choose(headless);
}

/// «p», End, then Home and Enter: .mp4.
fn choose_by_home(headless: &mut Headless, harness: &KitComboboxHarness) {
    open_by_click(headless, harness);
    headless.type_keys("p");
    headless.key(Key::End);
    headless.key(Key::Home);
    choose(headless);
}

/// «p», End, then PgUp and Enter: from .psd up to .mp4.
fn choose_by_page_up(headless: &mut Headless, harness: &KitComboboxHarness) {
    open_by_click(headless, harness);
    headless.type_keys("p");
    headless.key(Key::End);
    headless.key(Key::PageUp);
    choose(headless);
}

/// The choices the later tests count from: .jpeg, .mov, .gif and .mp4, four `selected`, then .mp4 again by PgUp.
fn replay_the_choices(headless: &mut Headless, harness: &KitComboboxHarness) {
    choose_jpeg(headless, harness);
    headless.type_keys("mo");
    choose(headless);
    choose_gif_past_the_pointer(headless, harness);
    choose_by_home(headless, harness);
    choose_by_page_up(headless, harness);
}

/// «zz», which matches nothing, typed in the list a click opens.
fn search_nothing(headless: &mut Headless, harness: &KitComboboxHarness) {
    open_by_click(headless, harness);
    headless.type_keys("zz");
    headless.wait(PAST_BASE);
}

/// The choices, then a search with no match, put away by two Escs.
fn replay_to_the_closed_empty_search(headless: &mut Headless, harness: &KitComboboxHarness) {
    replay_the_choices(headless, harness);
    search_nothing(headless, harness);
    headless.key(Key::Return);
    headless.key(Key::Escape);
    headless.key(Key::Escape);
}

/// A point of the long list inside its button's column.
fn long_x(harness: &KitComboboxHarness) -> f32 {
    harness.get_long_x() + ROW_X
}

/// Opens the long list. An open may follow a list that closed: it fades out first (`Motion.fast`), and until then its
/// popup takes the click.
fn open_long(headless: &mut Headless, harness: &KitComboboxHarness) {
    headless.wait(PAST_FAST);
    headless.click(long_x(harness), harness.get_long_y() + CONTROL / 2.0);
    headless.wait(PAST_BASE);
    assert!(harness.get_long_open());
}

/// Just above the long combobox's button: the list, when it opened above.
fn just_above(harness: &KitComboboxHarness) -> (usize, usize) {
    (
        long_x(harness) as usize,
        harness.get_long_y() as usize - FIELD_TOP as usize - 2,
    )
}

/// Just below the long combobox's button: the list, had it opened below.
fn just_below(harness: &KitComboboxHarness) -> (usize, usize) {
    (
        long_x(harness) as usize,
        (harness.get_long_y() + CONTROL) as usize + FIELD_TOP as usize + 2,
    )
}

/// The column the long list's rows are read at: right of the select above the list, which is drawn there too.
fn long_row_x(harness: &KitComboboxHarness) -> usize {
    (harness.get_long_x() + LIST_MIN * 3.0 / 4.0) as usize
}

/// The top of the long list when it goes up to the window's margin.
fn high_up(harness: &KitComboboxHarness) -> (usize, usize) {
    (long_row_x(harness), (MARGIN + FIELD_GAP) as usize)
}

/// Read before the long list opens: the window's ground, the point just above the long combobox's button and the one
/// high up at the window's margin, where a list that opens above shows.
fn above_probes(
    headless: &Headless,
    harness: &KitComboboxHarness,
) -> ([u8; 4], (usize, usize), (usize, usize)) {
    (ground(headless), just_above(harness), high_up(harness))
}

/// Closed, it is the Select's button: a normal button's height, and a Select with the same items and choice is drawn
/// pixel for pixel the same.
#[test]
fn the_closed_combobox_is_drawn_as_a_select() {
    let (headless, harness) = shown();
    headless.save_shot(SHOTS, "closed");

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
}

/// A click opens it with the search field on top, the list at least `menu-min` wide.
#[test]
fn a_click_opens_the_list_at_least_menu_min_wide() {
    let (mut headless, harness) = shown();
    let ground = ground(&headless);
    let field_y = CONTROL + FIELD_TOP + CONTROL / 2.0;

    open_by_click(&mut headless, &harness);
    headless.save_shot(SHOTS, "open");
    assert_ne!(
        headless.pixel((MARGIN + LIST_MIN) as usize - 2, field_y as usize),
        ground,
        "the popup is at least as wide as the list's minimum"
    );
}

/// Typing goes into the field: «jp» leaves the Image title, .jpg and .jpeg. End reaches .jpeg, Enter chooses it by its
/// place in the whole list, closes the list and gives the focus back.
#[test]
fn enter_chooses_in_the_narrowed_list_and_closes_it() {
    let (mut headless, harness) = shown();

    search_jp(&mut headless, &harness);
    headless.save_shot(SHOTS, "filtered");
    choose_the_last_match(&mut headless);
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
}

/// ↓ opens on the chosen item; ↓ reaches .psd, disabled: Enter does nothing. Esc closes without choosing.
#[test]
fn a_disabled_item_is_never_chosen() {
    let (mut headless, harness) = shown();
    // .jpeg chosen first: .psd is the row under it, and the focus is back on the button.
    choose_jpeg(&mut headless, &harness);

    headless.key(Key::DownArrow);
    assert!(harness.get_pick_open(), "↓ on the button opens the list");
    headless.key(Key::DownArrow);
    headless.key(Key::Return);
    assert!(
        harness.get_pick_open(),
        "Enter on a disabled item does nothing"
    );
    headless.key(Key::Escape);
    assert!(!harness.get_pick_open(), "Esc closes the list");
    assert_eq!(harness.get_current(), JPEG);
    assert_eq!(selections(&harness), 1);
}

/// Typing on the closed combobox opens it with that letter in the field, the caret after it: «m», then «o», is «mo»,
/// whose first match .mov Enter chooses.
#[test]
fn typing_on_the_closed_combobox_opens_it_with_that_text() {
    let (mut headless, harness) = shown();
    // One choice first: the focus is on the closed button.
    choose_jpeg(&mut headless, &harness);

    headless.type_keys("m");
    assert!(
        harness.get_pick_open(),
        "a letter on the closed combobox opens it"
    );
    headless.type_keys("o");
    choose(&mut headless);
    assert_eq!(
        harness.get_current(),
        MOV,
        "the search goes on after the first letter"
    );
    assert_eq!(selections(&harness), 2);
}

/// The pointer over the list highlights a row but leaves the focus in the field: «gi» still types there.
#[test]
fn typing_goes_to_the_field_after_the_pointer_crossed_the_list() {
    let (mut headless, harness) = shown();
    // Two choices first, .jpeg and .mov.
    choose_jpeg(&mut headless, &harness);
    headless.type_keys("mo");
    choose(&mut headless);

    choose_gif_past_the_pointer(&mut headless, &harness);
    assert_eq!(
        harness.get_current(),
        GIF,
        "typing after the pointer crossed the list"
    );
    assert_eq!(selections(&harness), 3);
}

/// Home and End in the field move in the list: «p» leaves .mp4 … .psd; End, then Home, is .mp4.
#[test]
fn home_and_end_in_the_field_move_in_the_list() {
    let (mut headless, harness) = shown();
    // Three choices first, .jpeg, .mov and .gif.
    choose_jpeg(&mut headless, &harness);
    headless.type_keys("mo");
    choose(&mut headless);
    choose_gif_past_the_pointer(&mut headless, &harness);

    choose_by_home(&mut headless, &harness);
    assert_eq!(
        harness.get_current(),
        MP4,
        "Home goes back to the first match"
    );
    assert_eq!(selections(&harness), 4);
}

/// PgUp in the field moves a page up the list: from .psd, disabled, to .mp4, which Enter chooses again (no new
/// `selected`, the list closes).
#[test]
fn page_up_in_the_field_moves_a_page_up_the_list() {
    let (mut headless, harness) = shown();
    // .mp4 chosen first, so PgUp chooses it again.
    choose_by_home(&mut headless, &harness);

    choose_by_page_up(&mut headless, &harness);
    assert!(!harness.get_pick_open(), "PgUp went up to an enabled item");
    assert_eq!(harness.get_current(), MP4);
}

/// Nothing matches: «No results» shows in the list's first row, and Enter chooses nothing.
#[test]
fn a_search_with_no_match_says_so_and_chooses_nothing() {
    let (mut headless, harness) = shown();
    // Four `selected` first, the last step choosing .mp4 again: the count shows that said nothing.
    replay_the_choices(&mut headless, &harness);

    search_nothing(&mut headless, &harness);
    headless.save_shot(SHOTS, "empty");
    let first_row = row_y(0.0) as usize;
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
    headless.key(Key::Return);
    assert!(harness.get_pick_open(), "Enter with no match does nothing");
    headless.key(Key::Escape);
    headless.key(Key::Escape);
    assert_eq!(selections(&harness), 4);
}

/// Closing dropped the search: ↓ opens on the whole list, on .mp4, and ↓ is .mkv.
#[test]
fn closing_drops_the_search() {
    let (mut headless, harness) = shown();
    replay_to_the_closed_empty_search(&mut headless, &harness);

    headless.key(Key::DownArrow);
    headless.key(Key::DownArrow);
    choose(&mut headless);
    assert_eq!(harness.get_current(), MKV, "the list opens whole again");
    assert_eq!(selections(&harness), 5);
}

/// Space edits the text: «jp» Space «e» is «jp e», which matches nothing, so Enter chooses nothing. (The query is
/// trimmed, so «jp » alone could not tell a typed Space from a swallowed one; with it swallowed «jpe» would match
/// .jpeg.)
#[test]
fn space_types_into_the_search() {
    let (mut headless, harness) = shown();
    // Five `selected` first, the last one .mkv.
    replay_to_the_closed_empty_search(&mut headless, &harness);
    headless.key(Key::DownArrow);
    headless.key(Key::DownArrow);
    choose(&mut headless);

    open_by_click(&mut headless, &harness);
    headless.type_keys("jp");
    headless.key(Key::Space);
    assert!(harness.get_pick_open(), "Space types, it does not choose");
    headless.type_keys("e");
    headless.key(Key::Return);
    assert!(
        harness.get_pick_open(),
        "«jp e» matches nothing: Enter leaves the list open"
    );
    assert_ne!(harness.get_current(), JPEG, "the Space was typed, not lost");
    assert_eq!(selections(&harness), 5, "Enter chose nothing");
    headless.key(Key::Escape);
    headless.key(Key::Escape);
    assert_eq!(selections(&harness), 5);
    // Without the stray Space, the first match of «jp» is what Enter chooses.
    open_by_click(&mut headless, &harness);
    headless.type_keys("jp");
    choose(&mut headless);
    assert_eq!(harness.get_current(), JPG, "the first match of «jp»");
    assert_eq!(selections(&harness), 6);
}

/// Tab and Shift+Tab close the list too.
#[test]
fn tab_and_shift_tab_close_the_list() {
    let (mut headless, harness) = shown();

    open_by_click(&mut headless, &harness);
    headless.key(Key::Tab);
    assert!(!harness.get_pick_open(), "Tab closes the list");
    open_by_click(&mut headless, &harness);
    headless.key(Key::Backtab);
    assert!(!harness.get_pick_open(), "Shift+Tab closes the list");
}

#[test]
fn a_disabled_combobox_does_not_open() {
    let (mut headless, harness) = shown();

    headless.click(
        WIDTH as f32 / 2.0 + ROW_X,
        harness.get_disabled_y() + CONTROL / 2.0,
    );
    headless.frame();
    assert!(
        !harness.get_disabled_open(),
        "a disabled combobox stays shut"
    );
}

/// A disabled combobox ignores a screen reader's press: neither its default action nor expand opens the list.
#[test]
fn a_disabled_comboboxs_actions_leave_the_list_closed() {
    let (mut headless, harness) = shown();
    let off = only(&harness, "Disabled", AccessibleRole::Combobox);

    off.invoke_accessible_default_action();
    headless.settle();
    headless.wait(PAST_BASE);
    assert!(
        !harness.get_disabled_open(),
        "the default action opens no list"
    );

    off.invoke_accessible_expand_action();
    headless.settle();
    headless.wait(PAST_BASE);
    assert!(!harness.get_disabled_open(), "expand opens no list");
}

/// A long list low in the window has more room above: it opens above its button, cut to the room up to the window's
/// margin, and scrolls.
#[test]
fn a_long_list_low_in_the_window_opens_above_up_to_the_margin() {
    let (mut headless, harness) = shown();
    let (ground, just_above, high_up) = above_probes(&headless, &harness);

    open_long(&mut headless, &harness);
    headless.save_shot(SHOTS, "above");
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
}

/// End scrolls to the last item, highlighted at the list's bottom.
#[test]
fn end_scrolls_a_long_list_to_its_last_item() {
    let (mut headless, harness) = shown();
    let row_x = long_row_x(&harness);
    open_long(&mut headless, &harness);

    headless.key(Key::End);
    let last_bottom = harness.get_long_y() - FIELD_TOP;
    let above_button = |headless: &Headless, rows: f32| {
        headless.pixel(row_x, (last_bottom - ROW * rows + ROW / 2.0) as usize)
    };
    assert_ne!(
        above_button(&headless, 1.0),
        above_button(&headless, 2.0),
        "End shows the last item, highlighted"
    );
}

/// Home from the last item, on the first frame: the rows in view are built again for the entries they now show
/// (`MenuNav.span`), so the first item is highlighted at once and the row the last item left carries no highlight
/// fading out over the entry that took its place.
#[test]
fn a_jump_moves_the_highlight_at_once_with_none_left_behind() {
    let (mut headless, harness) = shown();
    let row_x = long_row_x(&harness);
    open_long(&mut headless, &harness);
    headless.key(Key::End);
    headless.wait(PAST_BASE);

    headless.key(Key::Home);
    // The popup's top is at the margin; its field starts after the edge and the padding.
    let first_top = MARGIN + FIELD_TOP - POPUP_GAP + CONTROL + FIELD_GAP;
    let at_row = |headless: &Headless, index: f32| {
        headless.pixel(row_x, (first_top + ROW * index + ROW / 2.0) as usize)
    };
    let last_bottom = harness.get_long_y() - FIELD_TOP;
    let plain = at_row(&headless, 1.0);
    assert_ne!(
        at_row(&headless, 0.0),
        plain,
        "the first item is highlighted"
    );
    assert_eq!(
        headless.pixel(row_x, (last_bottom - ROW / 2.0) as usize),
        plain,
        "the bottom row is plain"
    );
}

/// A search then shows its first match at the top of the list, highlighted, and the rows under it plain.
#[test]
fn a_search_in_a_scrolled_list_shows_its_first_match_at_the_top() {
    let (mut headless, harness) = shown();
    let row_x = long_row_x(&harness);
    // Scrolled to the last item first.
    open_long(&mut headless, &harness);
    headless.key(Key::End);

    headless.type_keys("item");
    headless.wait(PAST_BASE);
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
}

/// «1» leaves twelve items: the list shortens toward its button and stays above it.
#[test]
fn a_search_shortens_a_list_above_toward_its_button() {
    let (mut headless, harness) = shown();
    let (ground, just_above, high_up) = above_probes(&headless, &harness);

    open_long(&mut headless, &harness);
    headless.type_keys("1");
    headless.wait(PAST_BASE);
    headless.save_shot(SHOTS, "above-filtered");
    assert_ne!(
        headless.pixel(just_above.0, just_above.1),
        ground,
        "still above, attached to its button"
    );
    assert!(
        on_ground(headless.pixel(high_up.0, high_up.1), ground),
        "shorter, from the top"
    );
}

/// PgDn goes a page in the twelve items «1» leaves, to the end.
#[test]
fn page_down_in_a_narrowed_list_goes_a_page() {
    let (mut headless, harness) = shown();
    open_long(&mut headless, &harness);
    headless.type_keys("1");
    headless.wait(PAST_BASE);

    headless.key(Key::PageDown);
    choose(&mut headless);
    assert_eq!(
        harness.get_long_current(),
        ITEM_21,
        "PgDn in the narrowed list"
    );
}

/// «15» leaves one item, which would fit below: the list keeps the side it opened on.
#[test]
fn a_shortened_list_keeps_the_side_it_opened_on() {
    let (mut headless, harness) = shown();
    let ground = ground(&headless);
    let just_above = just_above(&harness);
    let just_below = just_below(&harness);

    open_long(&mut headless, &harness);
    headless.type_keys("15");
    headless.wait(PAST_BASE);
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
}

/// The light theme, for a look.
#[test]
fn the_light_theme_shows_the_combobox_closed_and_filtered() {
    let (mut headless, harness) = shown();
    // A choice first, so the closed shot shows a value.
    search_jp(&mut headless, &harness);
    choose(&mut headless);

    harness.global::<Theme>().set_mode(ThemeMode::Light);
    headless.wait(PAST_BASE);
    headless.save_shot(SHOTS, "light-closed");
    open_by_click(&mut headless, &harness);
    headless.type_keys("jp");
    headless.wait(PAST_BASE);
    headless.save_shot(SHOTS, "light-filtered");
    headless.key(Key::Escape);
}

/// Esc in two steps, as Windows and Radix: with text, the first clears it and the list stays open on the whole list;
/// on the empty field the second closes it, choosing nothing.
#[test]
fn the_first_esc_clears_the_search_and_the_second_closes() {
    let (mut headless, harness) = shown();

    open_by_click(&mut headless, &harness);
    headless.type_keys("jp");
    headless.key(Key::Escape);
    assert!(harness.get_pick_open(), "the first Esc keeps the list open");
    // Cleared: the whole list's first item is highlighted, where «jp» had .jpg.
    choose(&mut headless);
    assert_eq!(harness.get_current(), MP4, "the search was cleared");

    open_by_click(&mut headless, &harness);
    headless.type_keys("jp");
    headless.key(Key::Escape);
    headless.key(Key::Escape);
    assert!(!harness.get_pick_open(), "the second Esc closes the list");
    headless.wait(PAST_FAST);
    assert_eq!(harness.get_current(), MP4, "nothing chosen");
    assert_eq!(selections(&harness), 1);
}

/// The search finds an item by a hidden keyword (cmdk's `keywords`): «shot» is in no label, only in .png's
/// «screenshot», so .png is the first and only match Enter chooses.
#[test]
fn the_search_finds_an_item_by_its_keywords() {
    let (mut headless, harness) = shown();

    open_by_click(&mut headless, &harness);
    headless.type_keys("SHOT");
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
    let (mut headless, harness) = shown();
    let reason = harness
        .global::<KitComboboxProbe>()
        .get_entries()
        .row_data(PSD)
        .expect("the disabled entry")
        .reason
        .to_string();

    // «p» leaves 0 «Video», 1 .mp4, 2 «Image», 3 .png, 4 .jpg, 5 .jpeg, 6 .psd: the pointer rests on .psd.
    open_by_click(&mut headless, &harness);
    headless.type_keys("p");
    headless.sweep((ROW_X, CONTROL / 2.0), (ROW_X, row_y(6.0)), STEPS);
    headless.wait(PAST_TOOLTIP_DELAY);
    assert_eq!(
        bubble(&harness).as_deref(),
        Some(reason.as_str()),
        "the disabled item says why"
    );

    // «pg» leaves «Image» and .jpg: the list stays open, and .psd's tooltip has gone with its row.
    headless.type_keys("g");
    headless.frame();
    assert!(harness.get_pick_open(), "the list stays open");
    assert_eq!(bubble(&harness), None, "the tooltip goes with its row");
}

/// The search field's own tooltips are drawn over the list as its rows' are: the clear «x»'s, under it, after the delay.
#[test]
fn the_search_fields_clear_tooltip_shows_over_the_list() {
    let (mut headless, harness) = shown();
    open_by_click(&mut headless, &harness);
    headless.type_keys("p");
    headless.wait(PAST_BASE);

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
    headless.sweep((ROW_X, row_y(1.0)), centre, STEPS);
    headless.frame();
    let list_only = below(&headless);
    assert_eq!(bubble(&harness), None, "no tooltip before the delay");
    headless.wait(PAST_TOOLTIP_DELAY);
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

/// A click on another control while the list is open closes the list and leaves the focus there.
#[test]
fn a_click_on_another_control_over_an_open_list_keeps_the_focus_there() {
    let (mut headless, harness) = shown();
    open_by_click(&mut headless, &harness);
    let (x, y) = (
        harness.get_elsewhere_x() + ROW_X,
        harness.get_elsewhere_y() + CONTROL / 2.0,
    );
    headless.press(x, y);
    headless.frame();
    headless.release(x, y);
    headless.wait(PAST_BASE);
    assert!(!harness.get_pick_open(), "the list closed");
    assert!(
        harness.get_elsewhere_focus(),
        "the other control keeps the focus"
    );
}

/// A search that leaves nothing says so as it happens: «No results» is a polite live region.
#[test]
fn no_results_is_announced() {
    let (mut headless, harness) = shown();
    open_by_click(&mut headless, &harness);
    headless.type_keys("zzz");
    headless.wait(PAST_BASE);
    let said = named(&harness, "No results", AccessibleRole::Text);
    assert_eq!(said.len(), 1, "«No results» shows");
    assert_eq!(
        said[0].accessible_live_region(),
        Some(AccessibleLiveness::Polite)
    );
}

/// The field is a search named by its placeholder; the highlighted row is the selected list item (Slint 1.19 has no
/// active descendant).
#[test]
fn a_screen_reader_hears_the_search_and_the_highlighted_row() {
    let (mut headless, harness) = shown();
    open_by_click(&mut headless, &harness);
    only(&harness, "Search", AccessibleRole::Search);
    headless.key(Key::DownArrow);
    let row =
        |label: &str| only(&harness, label, AccessibleRole::ListItem).accessible_item_selected();
    assert_eq!(row(".mp4"), Some(true), "the highlighted row is selected");
    assert_eq!(row(".mkv"), Some(false));
    headless.key(Key::DownArrow);
    assert_eq!(row(".mp4"), Some(false));
    assert_eq!(
        row(".mkv"),
        Some(true),
        "the selection follows the highlight"
    );
}
