//! The OptionCardGroup off screen (`crates/dome-ui/ui/components/option-card-group/option-card-group.slint`), on its
//! test window `KitOptionCardHarness` (its keys and sizes: `cards_headless.rs`): a card's fill steps to `hover` under
//! the pointer and to `control-pressed` pressed; `indicator: none` draws no circle; tiles hug their picture, two to a
//! row, a long title never widens its tile, a tile draws no badge, and a click chooses one; a screen reader hears how
//! many cards the group holds and each card's place; inside a popup the tooltips go to its host; a screen reader's
//! press on a card of a disabled group chooses nothing.

use crate::generated::{KitOptionCardHarness, Theme};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{bubble, delegated_focus, only};
use dome_ui_headless::pixels::{near, rgba};
use dome_ui_headless::waits::{PAST_FAST, PAST_TOOLTIP_DELAY};
use i_slint_backend_testing::{AccessibleRole, ElementQuery};
use slint::ComponentHandle;
use slint::platform::Key;

dome_ui_harness::test_window!("kit-option-card-harness");

const WIDTH: u32 = 960;
/// Taller than `Size.window-h`: every block of the test window at its preferred height, none squeezed.
const HEIGHT: u32 = 1000;
/// An option card on one line: `card-pad` 10, the title's line 18, `option-card-text-gap` 2, the description's 16,
/// `card-pad` 10.
const OPTION: f32 = 10.0 + 18.0 + 2.0 + 16.0 + 10.0;
/// `card-pad`: inside it, left of the circle, a pixel of the card's own fill.
const CARD_PAD: f32 = 10.0;
/// The column a circle and its gap take before the text: `checkbox` 14 and `label-gap` 6, from `card-pad`.
const MARK_COLUMN: f32 = 14.0 + 6.0;
/// The description's line, from the card's top: `card-pad`, the title's 18, the gap 2; 16 tall (`caption`).
const DESCRIPTION: (f32, f32) = (10.0 + 18.0 + 2.0, 16.0);
/// A point of a neutral badge's fill on the line under the title: 2 px into its `badge-pad-x` (4), and from the card's
/// top `card-pad`, the title's 18, `option-card-text-gap` 2, then half the badge's `badge-h` (16).
const BADGE_INTO: (f32, f32) = (2.0, 10.0 + 18.0 + 2.0 + 16.0 / 2.0);
/// A tile: `card-pad`, the picture (`option-tile-image-w` × `-h`, 96 × 64), `label-gap` 6, the title's line 18,
/// `card-pad`; tiles are `option-card-gap` (8) apart.
const TILE_W: f32 = 10.0 + 96.0 + 10.0;
const TILE_H: f32 = 10.0 + 64.0 + 6.0 + 18.0 + 10.0;
const GAP: f32 = 8.0;
/// A point far from every card, where the pointer rests to leave no hover.
const AWAY: (f32, f32) = (900.0, 790.0);

fn open() -> (Headless, KitOptionCardHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitOptionCardHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

/// The first card's fill: `surface` at rest, `hover` under the pointer, `control-pressed` pressed.
#[test]
fn a_card_steps_its_fill_under_the_pointer_and_pressed() {
    let (mut headless, harness) = open();
    let theme = harness.global::<Theme>();
    let (x, y) = (CARD_PAD / 2.0, harness.get_rows_y() + OPTION / 2.0);
    let fill = |headless: &Headless| headless.pixel(x as usize, y as usize);

    assert!(near(fill(&headless), rgba(theme.get_surface())), "at rest");
    headless.hover(x, y);
    headless.settle();
    headless.wait(PAST_FAST);
    assert!(near(fill(&headless), rgba(theme.get_hover())), "hovered");
    headless.press(x, y);
    headless.settle();
    headless.wait(PAST_FAST);
    assert!(
        near(fill(&headless), rgba(theme.get_control_pressed())),
        "pressed"
    );
    headless.release(AWAY.0, AWAY.1);
}

/// With `indicator: none` the circle and its gap are gone: the description starts at `card-pad`, in the column a
/// circle keeps empty.
#[test]
fn a_card_without_its_indicator_draws_no_circle() {
    let (headless, harness) = open();
    let surface = rgba(harness.global::<Theme>().get_surface());
    let inked = |top: f32| {
        let rows = (top + DESCRIPTION.0) as usize..(top + DESCRIPTION.0 + DESCRIPTION.1) as usize;
        let columns = CARD_PAD as usize..(CARD_PAD + MARK_COLUMN) as usize;
        rows.flat_map(|y| columns.clone().map(move |x| (x, y)))
            .any(|(x, y)| headless.pixel(x, y) != surface)
    };

    assert!(
        !inked(harness.get_rows_y()),
        "a row card keeps the column for its circle"
    );
    assert!(
        inked(harness.get_bare_y()),
        "without the circle the text starts there"
    );
}

/// Tiles hug their picture and wrap after `columns` (2): two tiles and a gap wide, two rows and a gap tall.
#[test]
fn tiles_hug_their_picture_two_to_a_row() {
    let (_headless, harness) = open();

    assert_eq!(harness.get_tiles_width(), 2.0 * TILE_W + GAP);
    assert_eq!(harness.get_tiles_height(), 2.0 * TILE_H + GAP);
}

/// A tile is as wide as its picture, not its title: on one row, a long title is cut and its tile keeps `TILE_W`, so
/// the tiles keep one grid (§ 6.10).
#[test]
fn a_long_title_does_not_widen_its_tile() {
    let (_headless, harness) = open();

    assert_eq!(harness.get_long_tiles_width(), 2.0 * TILE_W + GAP);
}

/// A tile given a badge draws none: a badge never gives way, so beside a cut title it would push the tile past its
/// picture's width.
#[test]
fn a_tile_draws_no_badge() {
    let (_headless, harness) = open();

    assert_eq!(harness.get_badged_tile_width(), TILE_W);
}

/// A click on a tile chooses it.
#[test]
fn a_click_chooses_a_tile() {
    let (mut headless, harness) = open();

    headless.click(
        TILE_W + GAP + CARD_PAD,
        harness.get_tiles_y() + TILE_H / 2.0,
    );
    headless.settle();
    assert_eq!(harness.get_tiles_index(), 1, "the second tile is chosen");
}

/// A screen reader hears a radio group and how many cards it holds, then each card's place in it.
#[test]
fn a_screen_reader_hears_the_group_size_and_each_cards_place() {
    let (_headless, harness) = open();

    let groups = ElementQuery::from_root(&harness)
        .match_accessible_role(AccessibleRole::RadioGroup)
        .match_predicate(|group| group.accessible_item_count() == Some(3))
        .find_all();
    assert!(!groups.is_empty(), "a group says it holds three cards");
    let service = only(&harness, "Service", AccessibleRole::RadioButton);
    assert_eq!(
        service.accessible_item_index(),
        Some(1),
        "each card says its place"
    );
    let last = only(&harness, "Folder by folder", AccessibleRole::RadioButton);
    assert_eq!(last.accessible_item_index(), Some(2));
}

/// Inside a popup the tooltips go to its host: the card's shows, and the window draws no bubble under the popup.
#[test]
fn inside_a_popup_the_tooltip_goes_to_its_host() {
    let (mut headless, harness) = open();

    headless.hover(CARD_PAD / 2.0, harness.get_hosted_y() + OPTION / 2.0);
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert_eq!(harness.get_hosted_tooltip(), 0, "the tooltip shows");
    assert_eq!(bubble(&harness), None, "the window does not draw it");
}

/// A screen reader's press on a card of a disabled group chooses nothing.
#[test]
fn a_screen_readers_press_on_a_disabled_groups_card_does_nothing() {
    let (mut headless, harness) = open();

    only(&harness, "Off card", AccessibleRole::RadioButton).invoke_accessible_default_action();
    headless.settle();
    assert_eq!(harness.get_off_index(), -1, "no card is chosen");
    assert_eq!(harness.get_off_selections(), 0, "nothing is said");
}

/// A screen reader follows the keys: a click puts it on the card chosen, not the group, and an arrow takes it to the
/// next card chosen, past the disabled one (Narrator says each card as the arrows reach it).
#[test]
fn a_screen_reader_follows_the_keys_from_card_to_card() {
    let (mut headless, harness) = open();

    headless.click(CARD_PAD / 2.0, harness.get_rows_y() + OPTION / 2.0);
    headless.settle();
    assert_eq!(
        delegated_focus(harness.window()).as_deref(),
        Some("Drive's index"),
        "on the card chosen"
    );
    headless.press_key(Key::RightArrow);
    headless.settle();
    assert_eq!(
        delegated_focus(harness.window()).as_deref(),
        Some("Folder by folder"),
        "→ takes it to the next card chosen"
    );
}

/// End chooses the last enabled card and Home the first, as Radix's roving focus.
#[test]
fn home_and_end_choose_the_first_and_last_card() {
    let (mut headless, harness) = open();
    headless.click(CARD_PAD / 2.0, harness.get_rows_y() + OPTION / 2.0);
    headless.settle();

    headless.press_key(Key::End);
    headless.settle();
    assert_eq!(harness.get_rows_index(), 2, "End");
    headless.press_key(Key::Home);
    headless.settle();
    assert_eq!(harness.get_rows_index(), 0, "Home");
}

/// Without `wrap-around`, ← on the first card and → on the last stay where they are.
#[test]
fn without_wrap_around_the_arrows_stop_at_the_ends() {
    let (mut headless, harness) = open();
    harness.invoke_focus_stopping();
    headless.settle();

    headless.press_key(Key::LeftArrow);
    headless.settle();
    assert_eq!(harness.get_stopping_index(), 0, "← on the first");
    headless.press_key(Key::RightArrow);
    headless.press_key(Key::RightArrow);
    headless.press_key(Key::RightArrow);
    headless.settle();
    assert_eq!(harness.get_stopping_index(), 2, "→ on the last");
}

/// A disabled card chosen does not take the keys: Tab lands on the first enabled one, as Radix skips what cannot take
/// the focus.
#[test]
fn tab_skips_a_disabled_chosen_card() {
    let (_headless, harness) = open();

    assert_eq!(harness.get_stuck_focus(), 0);
}

/// Four cards side by side share the row equally, too narrow for the badged title and its badge on one line: the badge
/// goes under the title, which stays whole: the badge's `control` fill starts the line under the title, after the
/// circle's column, and the card, with no tooltip of its own, has no cut title to say.
#[test]
fn side_by_side_a_badge_goes_under_a_title_it_would_cut() {
    let (mut headless, harness) = open();
    let control = rgba(harness.global::<Theme>().get_control());
    let top = harness.get_squeezed_y();

    assert!(
        near(
            headless.pixel(
                (CARD_PAD + MARK_COLUMN + BADGE_INTO.0) as usize,
                (top + BADGE_INTO.1) as usize
            ),
            control
        ),
        "the badge is on the line under the title"
    );
    headless.hover(CARD_PAD, top + CARD_PAD);
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert_eq!(bubble(&harness), None, "the title is whole");
}
