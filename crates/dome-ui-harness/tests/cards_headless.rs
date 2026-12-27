//! EmptyState, Card and OptionCard off screen
//! (`crates/dome-ui/ui/components/option-card-group/option-card-group.slint`,
//! `crates/dome-ui/ui/components/empty-state/empty-state.slint`, `crates/dome-ui/ui/components/card/card.slint`), on
//! their test window
//! `KitCardsHarness`: option cards of the spec's height and gap, chosen by click, every arrow and Space (skipping the
//! disabled one, going round the ends, one Tab stop, Enter doing nothing), the chosen one's `accent` edge, the disabled
//! one saying why, a cut title said in the tooltip and put away by Esc, the badge kept whole beside it; two cards side
//! by side sharing the row equally, ending together, the group no taller than they ask; an empty state's action centred
//! in the whole area, its parts `empty-gap` apart, the action `section-gap` under the text, `inset` from the edges,
//! each part left out when empty, a long text wrapping within `text-width`; a card's header and content at the spec's
//! sizes, its action working, a cut title said in its tooltip, a summary never cut, and cards of a row growing to the
//! tallest; a card's description wrapping under its title and its footer's actions at its bottom end, `card-pad` in;
//! a clickable card saying `clicked` on a click, Space and Enter, one Tab stop with the focus ring outside its edge,
//! veiled under the pointer, one button for a screen reader named by its title, and disabled faded and deaf, its header
//! action too (no click, no Tab stop); an empty state's `icon` media drawing its icon over a `control` square,
//! `empty-media-pad` around it, the `plain` one none; and in an area too narrow for its two actions side by side, the
//! actions one under the other, `group-gap` apart and centred, the pair setting no minimum width; a second action off
//! taking no click and saying why.

use crate::generated::{KitCardsHarness, Size, Theme};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{bubble, only, press_button};
use dome_ui_headless::pixels::rgba;
use dome_ui_headless::waits::{PAST_FAST, PAST_TOOLTIP_DELAY};
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::ComponentHandle;
use slint::platform::Key;

dome_ui_harness::test_window!("kit-cards-harness");

const WIDTH: u32 = 960;
const HEIGHT: u32 = 800;
/// An option card on one line (`option-card-group.slint`): `card-pad` 10, the title's `body-strong` line 18, the gap
/// to the description `option-card-text-gap` 2, the description's `caption` line 16, `card-pad` 10:
/// 56 tall.
const OPTION: f32 = 10.0 + 18.0 + 2.0 + 16.0 + 10.0;
/// Between two option cards: `option-card-gap` (`group-gap`, 8).
const OPTION_GAP: f32 = 8.0;
/// The side-by-side group is `dialog-md` (520) wide: two cards that ask `option-card-w` (240) each share the rest
/// equally, so each is (520 − 8) / 2 = 256 wide, the second starting at 264.
const PAIR_WIDTH: f32 = 520.0;
const PAIR_CARD: f32 = (PAIR_WIDTH - OPTION_GAP) / 2.0;
/// The empty state (`crates/dome-ui/ui/components/empty-state/empty-state.slint`): `control-lg` × 7 = 224 tall here,
/// content = icon 32 + title 26 + description 18 + the large button 32, three `empty-gap`s of 8 and the extra 8 above
/// the button (`section-gap` 16 in all) = 140, centred: the button's centre is (224 − 140) / 2 + 140 − 16 = 166 below
/// the top. The labels wrap, so they step by the font's own line: a font a pixel off moves the button by half of it,
/// far inside its 32 px.
const EMPTY_BUTTON_Y: f32 = (224.0 - 140.0) / 2.0 + 140.0 - 16.0;
/// Where a button aligned at the empty state's start would be: past its `section-gap` inset (16), inside the button's
/// 64 px minimum.
const EMPTY_START_X: f32 = 16.0 + 32.0;
/// What the empty state's parts measure where no text is involved: `inset` (`section-gap`, 16) around the content,
/// the `empty-icon` (32), `empty-gap` (8) between parts, `section-gap` (16) in all above the action, and the `large`
/// button (`control-lg`, 32 at normal density).
const EMPTY_INSET: f32 = 16.0;
const EMPTY_ICON: f32 = 32.0;
const EMPTY_GAP: f32 = 8.0;
const SECTION_GAP: f32 = 16.0;
const CONTROL_LG: f32 = 32.0;
/// Between the empty state's two actions: `group-gap`.
const GROUP_GAP: f32 = 8.0;
/// The texts run no wider than `text-width` (`empty-w`, `dialog-sm`, 400).
const EMPTY_TEXT_W: f32 = 400.0;
/// A card: `card-pad` 10, the header as tall as its small action button (`control-sm` 24), `card-gap` 8
/// (`group-gap`), the content (`control-lg` 32), `card-pad` 10 = 84; it is `side-panel` (300) wide.
const CARD: f32 = 10.0 + 24.0 + 8.0 + 32.0 + 10.0;
const CARD_WIDTH: f32 = 300.0;
/// The taller card of the row: 10 + `control-lg` × 2 (64) + 10, with no header.
const TALL: f32 = 10.0 + 64.0 + 10.0;
/// `card-pad` (10) and the title's `body-strong` line (18) locate the badge: it ends at the card's inner right edge and
/// its own `badge-pad-x` (4) keeps its text 4 px off it, so a pixel `BADGE_INSET` (2) inside is the fill alone.
const CARD_PAD: f32 = 10.0;
const TITLE_LINE: f32 = 18.0;
const BADGE_INSET: f32 = 2.0;
/// The `accent-soft` badge fill (`#37c2bb` at 0x38 of 0xff, the dark theme) over `surface` (`#161719`), channel by
/// channel: 22 + (55 − 22) × 56 / 255 = 29, 23 + (194 − 23) × 56 / 255 = 61, 25 + (187 − 25) × 56 / 255 = 61.
const ACCENT_SOFT_ON_SURFACE: [u8; 4] = [29, 61, 61, 0xff];
/// `label-gap` between a card's title and its summary.
const LABEL_GAP: f32 = 6.0;
/// A point far from every block, where the pointer rests to leave no hover.
const AWAY: (f32, f32) = (900.0, 790.0);
/// The described card and the clickable one: a column `dialog-md` (520) + `group-gap` (8) from the left, `side-panel`
/// (300) wide, starting at the top.
const PARTS_X: f32 = 520.0 + 8.0;
/// Between a footer's actions: `group-gap`.
const FOOTER_GAP: f32 = 8.0;
/// The focus ring, `focus-gap` (1) outside the edge and `border-focus` (2) wide: 2 px outside is on it.
const ON_RING: f32 = 2.0;
/// Inside a card's padding corner, past its radius (`radius-card`, 4): no text there.
const IN_PAD: f32 = 5.0;

/// Moves the pointer away and lets the colours arrive, so a pixel shows the rest look.
fn rest(headless: &mut Headless) {
    headless.hover(AWAY.0, AWAY.1);
    headless.settle();
    headless.wait(PAST_FAST);
}

/// The top of the stacked group's card at `index`.
fn option_top(harness: &KitCardsHarness, index: f32) -> f32 {
    harness.get_option_y() + index * (OPTION + OPTION_GAP)
}

fn option_mid(harness: &KitCardsHarness, index: f32) -> f32 {
    option_top(harness, index) + OPTION / 2.0
}

/// A click near the end of the stacked group's card at `index`.
fn click_option(headless: &mut Headless, harness: &KitCardsHarness, index: f32) {
    headless.click(
        harness.get_option_width() - 20.0,
        option_mid(harness, index),
    );
    headless.settle();
}

/// Option cards: three of the spec's height, `option-card-gap` apart; nothing chosen, the keyboard stop is the first
/// enabled card.
#[test]
fn option_cards_start_unchosen_at_the_specs_height() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);
    let line = rgba(harness.global::<Theme>().get_line());
    let surface = rgba(harness.global::<Theme>().get_surface());
    let top = |index: f32| option_top(&harness, index);
    let mid = |index: f32| option_mid(&harness, index);

    assert_eq!(
        harness.get_option_height(),
        3.0 * OPTION + 2.0 * OPTION_GAP,
        "three one-line option cards and their gaps"
    );
    assert_eq!(harness.get_option_index(), -1);
    assert_eq!(harness.get_option_focus(), 0);
    assert_eq!(
        headless.pixel(0, mid(0.0) as usize),
        line,
        "a card's edge at rest"
    );
    assert_eq!(
        headless.pixel(
            (harness.get_option_width() - 4.0) as usize,
            (top(0.0) + 4.0) as usize
        ),
        surface,
        "a card's fill at rest"
    );
}

/// A click anywhere on a card chooses it; its edge turns `accent`.
#[test]
fn a_click_chooses_an_option_card_and_turns_its_edge_accent() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);
    let accent = rgba(harness.global::<Theme>().get_accent());
    let line = rgba(harness.global::<Theme>().get_line());
    let mid = |index: f32| option_mid(&harness, index);

    click_option(&mut headless, &harness, 2.0);
    assert_eq!(harness.get_option_index(), 2, "a click chooses a card");
    assert_eq!(harness.get_option_picks(), 1);
    rest(&mut headless);
    assert_eq!(
        headless.pixel(0, mid(2.0) as usize),
        accent,
        "the chosen card's edge"
    );
    assert_eq!(headless.pixel(0, mid(0.0) as usize), line);
}

/// ↓ goes round the end; ↓ again skips the disabled card; ↑ comes back; ← goes round the other way.
#[test]
fn the_arrows_choose_option_cards_round_the_ends_past_the_disabled_one() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);
    // The click gives the group the focus and chooses the last card, where the arrows start from.
    click_option(&mut headless, &harness, 2.0);

    headless.press_key(Key::DownArrow);
    headless.settle();
    assert_eq!(
        harness.get_option_index(),
        0,
        "the arrows go round the ends"
    );
    headless.press_key(Key::DownArrow);
    headless.settle();
    assert_eq!(
        harness.get_option_index(),
        2,
        "the arrows skip a disabled card"
    );
    headless.press_key(Key::UpArrow);
    headless.settle();
    assert_eq!(harness.get_option_index(), 0);
    headless.press_key(Key::LeftArrow);
    headless.settle();
    assert_eq!(harness.get_option_index(), 2);
    headless.press_key(Key::RightArrow);
    headless.settle();
    assert_eq!(harness.get_option_index(), 0, "→ chooses the next card");
    headless.press_key(Key::LeftArrow);
    headless.settle();
    assert_eq!(harness.get_option_index(), 2);
    assert_eq!(
        harness.get_option_picks(),
        7,
        "every new choice says `selected`"
    );
}

/// Enter does nothing (a radio's, as Radix); Space on the chosen card changes nothing.
#[test]
fn enter_and_space_change_nothing_on_the_chosen_option_card() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);
    // Seven picks, ending on the last card: the click, then every arrow.
    click_option(&mut headless, &harness, 2.0);
    for arrow in [
        Key::DownArrow,
        Key::DownArrow,
        Key::UpArrow,
        Key::LeftArrow,
        Key::RightArrow,
        Key::LeftArrow,
    ] {
        headless.key(arrow);
    }

    headless.press_key(Key::Return);
    headless.press_key(Key::Space);
    headless.settle();
    assert_eq!(harness.get_option_index(), 2);
    assert_eq!(harness.get_option_picks(), 7);
}

/// The disabled card is not chosen by a click, and says why on hover.
#[test]
fn a_disabled_option_card_is_not_chosen_and_says_why() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);
    let mid = |index: f32| option_mid(&harness, index);
    // The last card chosen first, so a click that did choose would show.
    click_option(&mut headless, &harness, 2.0);
    rest(&mut headless);

    click_option(&mut headless, &harness, 1.0);
    assert_eq!(
        harness.get_option_index(),
        2,
        "a disabled card is not chosen"
    );
    headless.hover(harness.get_option_width() - 20.0, mid(1.0));
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert_eq!(harness.get_option_tooltip(), 1, "a disabled card says why");
}

/// The first card's title is cut before its badge and said whole in the tooltip; Esc puts it away.
#[test]
fn a_cut_option_title_is_said_in_the_tooltip_and_esc_puts_it_away() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);
    let mid = |index: f32| option_mid(&harness, index);
    // Esc is heard only by the focused group: a click on another card gives it the focus.
    click_option(&mut headless, &harness, 2.0);
    rest(&mut headless);

    headless.hover(harness.get_option_width() - 20.0, mid(0.0));
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert_eq!(
        harness.get_option_tooltip(),
        0,
        "a cut title says itself in the tooltip"
    );
    headless.press_key(Key::Escape);
    headless.settle();
    assert_eq!(
        harness.get_option_tooltip(),
        -1,
        "Esc puts the tooltip away"
    );
}

/// The cut title leaves the badge whole at the card's inner right end: its `accent-soft` fill, over the card's
/// `surface`, is there on the title's line (the badge's own padding keeps its text off this pixel).
#[test]
fn a_cut_option_title_leaves_its_badge_whole() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);

    let badge = headless.pixel(
        (harness.get_option_width() - CARD_PAD - BADGE_INSET) as usize,
        (option_top(&harness, 0.0) + CARD_PAD + TITLE_LINE / 2.0) as usize,
    );
    for (channel, (&got, &want)) in badge.iter().zip(ACCENT_SOFT_ON_SURFACE.iter()).enumerate() {
        assert!(
            got.abs_diff(want) <= 2,
            "a cut title leaves the badge visible (channel {channel}: {got} against {want})"
        );
    }
}

/// Side by side: the two cards share the row equally and end together, the short one grown to the tall one.
#[test]
fn side_by_side_option_cards_share_the_row_equally_and_end_together() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);
    let line = rgba(harness.global::<Theme>().get_line());
    let surface = rgba(harness.global::<Theme>().get_surface());
    let ground = headless.pixel(AWAY.0 as usize, AWAY.1 as usize);

    assert_eq!(harness.get_pair_width(), PAIR_WIDTH);
    assert!(
        harness.get_pair_height() > OPTION,
        "the long description wraps"
    );
    let pair_mid = (harness.get_pair_y() + harness.get_pair_height() / 2.0) as usize;
    assert_eq!(
        headless.pixel(0, pair_mid),
        line,
        "the first card's left edge"
    );
    assert_eq!(
        headless.pixel((PAIR_CARD - 1.0) as usize, pair_mid),
        line,
        "the first card's right edge"
    );
    assert_eq!(
        headless.pixel((PAIR_CARD + OPTION_GAP / 2.0) as usize, pair_mid),
        ground,
        "the gap between the cards"
    );
    assert_eq!(
        headless.pixel((PAIR_CARD + OPTION_GAP) as usize, pair_mid),
        line,
        "the second card's left edge"
    );
    assert_eq!(
        headless.pixel((PAIR_WIDTH - 1.0) as usize, pair_mid),
        line,
        "the second card's right edge"
    );
    // Just above the row's bottom, far under the short card's one-line content: still inside its fill.
    let pair_bottom = harness.get_pair_y() + harness.get_pair_height() - 4.0;
    let second_x = (PAIR_CARD + OPTION_GAP + PAIR_CARD / 2.0) as usize;
    assert_eq!(
        headless.pixel(second_x, pair_bottom as usize),
        surface,
        "the short card ends with the tall one"
    );
}

#[test]
fn a_side_by_side_group_is_no_taller_than_its_cards_ask() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);

    assert!(
        harness.get_pair_height() < harness.get_pair_box(),
        "the group is never taller than its cards ask"
    );
}

/// The stacked group is one Tab stop: Tab reaches the side-by-side group, where Enter does nothing and Space chooses
/// the card the keyboard is on, the first.
#[test]
fn an_option_group_is_one_tab_stop() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);
    // The click focuses the stacked group, its last card chosen.
    click_option(&mut headless, &harness, 2.0);

    headless.press_key(Key::Tab);
    headless.press_key(Key::Return);
    headless.settle();
    assert_eq!(harness.get_pair_index(), -1, "Enter does nothing");
    headless.press_key(Key::Space);
    headless.settle();
    assert_eq!(
        harness.get_pair_index(),
        0,
        "one Tab leaves the group; Space chooses the card the keyboard is on"
    );
    assert_eq!(harness.get_option_index(), 2);
}

/// The empty state's two actions sit together in the middle of the whole width, not at its start.
#[test]
fn an_empty_states_actions_are_centred_in_the_whole_area() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);

    let button_y = harness.get_empty_y() + EMPTY_BUTTON_Y;
    headless.click(EMPTY_START_X, button_y);
    headless.settle();
    assert_eq!(
        harness.get_empty_clicks() + harness.get_empty_second_clicks(),
        0,
        "nothing at the start of the row"
    );
    let first = only(&harness, "Clear search", AccessibleRole::Button);
    let second = only(&harness, "Change the search", AccessibleRole::Button);
    let start = first.absolute_position().x;
    let end = second.absolute_position().x + second.size().width;
    assert!(
        ((start + end) / 2.0 - WIDTH as f32 / 2.0).abs() <= 0.5,
        "the actions are centred in the area: {start} … {end}"
    );
    headless.click(start + first.size().width / 2.0, button_y);
    headless.settle();
    assert_eq!(harness.get_empty_clicks(), 1, "the first action, there");
}

/// § 6.6: a ghost second action, `group-gap` after the first, on its line.
#[test]
fn an_empty_states_second_action_sits_group_gap_after_the_first() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);

    let first = only(&harness, "Clear search", AccessibleRole::Button);
    let second = only(&harness, "Change the search", AccessibleRole::Button);
    assert_eq!(
        second.absolute_position().y,
        first.absolute_position().y,
        "on the first action's line"
    );
    assert_eq!(
        second.absolute_position().x - (first.absolute_position().x + first.size().width),
        GROUP_GAP,
        "`group-gap` after it"
    );
    assert_eq!(second.size().height, CONTROL_LG, "as large as the first");
}

#[test]
fn a_click_on_an_empty_states_second_action_says_the_second() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);

    press_button(&mut headless, &harness, "Change the search");
    assert_eq!(harness.get_empty_second_clicks(), 1);
    assert_eq!(harness.get_empty_clicks(), 0, "not the first");
}

/// It asks for its parts, `empty-gap` apart, the action `section-gap` under what precedes it, `inset` from the edges,
/// and a part left empty takes no room. Read from variants without text, so no font moves the sizes.
#[test]
fn an_empty_state_asks_only_for_the_parts_it_has() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);

    let iconed = harness.get_iconed_preferred_height();
    let acting = harness.get_acting_preferred_height();
    let both = harness.get_both_preferred_height();
    assert_eq!(
        iconed,
        2.0 * EMPTY_INSET + EMPTY_ICON,
        "an icon alone, inside the inset: every empty part is left out"
    );
    assert_eq!(
        both - acting,
        EMPTY_ICON + EMPTY_GAP,
        "the icon and the gap under it"
    );
    assert_eq!(
        both - iconed,
        SECTION_GAP + CONTROL_LG,
        "the action `section-gap` below, in all"
    );
}

/// A title alone is its line inside the inset, the line read from a twin label.
#[test]
fn an_empty_state_with_a_title_alone_is_its_line_inside_the_inset() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);

    let bare = harness.get_bare_preferred_height();
    let title_line = harness.get_title_line_height();
    assert!(
        (bare - (2.0 * EMPTY_INSET + title_line)).abs() < 0.5,
        "a title alone ({bare}, its line {title_line})"
    );
}

/// A long text wraps between words within `text-width`.
#[test]
fn an_empty_states_long_text_wraps_within_text_width() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);

    assert_eq!(
        harness.get_wordy_preferred_width(),
        2.0 * EMPTY_INSET + EMPTY_TEXT_W,
        "the text runs no wider than `text-width`"
    );
    assert!(
        harness.get_wordy_preferred_height() > harness.get_terse_preferred_height(),
        "a long text wraps"
    );
}

/// The card: header and content at the spec's sizes, `line` edge, `surface` fill.
#[test]
fn a_card_is_the_specs_size_with_a_line_edge_on_surface() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);
    let line = rgba(harness.global::<Theme>().get_line());
    let surface = rgba(harness.global::<Theme>().get_surface());

    assert_eq!(harness.get_card_width(), CARD_WIDTH);
    assert_eq!(
        harness.get_card_height(),
        CARD,
        "pad, header, gap, content, pad"
    );
    let card_y = harness.get_card_y();
    assert_eq!(
        headless.pixel(0, (card_y + CARD / 2.0) as usize),
        line,
        "the card's edge"
    );
    assert_eq!(
        headless.pixel((CARD_WIDTH / 2.0) as usize, (card_y + 4.0) as usize),
        surface,
        "the card's fill"
    );
}

/// The action is a small button ending `card-pad` before the card's right edge, on the header's line.
#[test]
fn a_cards_header_action_works_at_the_headers_end() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);
    let card_y = harness.get_card_y();

    headless.click(CARD_WIDTH - 10.0 - 8.0, card_y + 10.0 + 12.0);
    headless.settle();
    assert_eq!(harness.get_card_clicks(), 1, "the header's action works");
}

/// A title too long for its card is cut and said whole in its tooltip.
#[test]
fn a_cut_card_title_is_said_whole_in_its_tooltip() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);
    let card_y = harness.get_card_y();

    let raised = {
        let colour = harness.global::<Theme>().get_raised();
        [colour.red(), colour.green(), colour.blue(), colour.alpha()]
    };
    let calm = headless.count_pixels(raised);
    headless.hover(
        harness.get_named_x() + CARD_PAD + 4.0,
        card_y + CARD_PAD + 6.0,
    );
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert!(
        headless.count_pixels(raised) > calm,
        "a cut title is said whole in its tooltip"
    );
}

/// The summary is never cut: in a box too narrow for anything the card keeps it whole (its twin label's width), the
/// title giving way to nothing.
#[test]
fn a_cards_summary_is_never_cut() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);

    assert_eq!(
        harness.get_squeezed_width(),
        2.0 * CARD_PAD + LABEL_GAP + harness.get_summary_twin_width(),
        "the summary is never cut"
    );
}

/// Cards of a row end together: the shorter content's card grows to the taller one's height.
#[test]
fn cards_of_a_row_grow_to_the_tallest() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);

    assert_eq!(harness.get_tall_height(), TALL);
    assert_eq!(
        harness.get_short_height(),
        TALL,
        "a card grows to the row's tallest"
    );
}

/// A card its row grows keeps its parts at the top, as shadcn's: the header `card-pad` under the edge, its content
/// `card-gap` under the title's line, the extra left at the card's end, never a band opening between them.
#[test]
fn a_card_its_row_grows_keeps_its_parts_at_the_top() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);

    assert_eq!(harness.get_short_height(), TALL, "the row grew the card");
    assert_eq!(
        harness.get_short_content_y(),
        // The title is a `caption-strong` line, as tall as a `caption` one (`Type.line`).
        CARD_PAD + harness.get_caption_line_height() + GROUP_GAP,
        "the content right under the title"
    );
}

/// The harness shown off screen, its colours arrived and no hover.
fn shown(headless: &mut Headless) -> KitCardsHarness {
    let harness = KitCardsHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    rest(headless);
    harness
}

/// The clickable card's centre, where a click lands, and a point of its padding with no text.
fn clicky_centre(harness: &KitCardsHarness) -> (f32, f32) {
    (
        harness.get_clicky_x() + harness.get_clicky_width() / 2.0,
        harness.get_clicky_y() + harness.get_clicky_height() / 2.0,
    )
}

fn clicky_pad(headless: &Headless, harness: &KitCardsHarness) -> [u8; 4] {
    headless.pixel(
        (harness.get_clicky_x() + IN_PAD) as usize,
        (harness.get_clicky_y() + harness.get_clicky_height() - IN_PAD) as usize,
    )
}

#[test]
fn card_description_wraps_and_footer_ends_the_card() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);

    assert_eq!(harness.get_described_x(), PARTS_X);
    assert_eq!(harness.get_described_width(), CARD_WIDTH);
    assert!(
        harness.get_description_height() > harness.get_caption_line_height(),
        "a description longer than the card's line wraps"
    );
    assert_eq!(
        harness.get_last_action_end(),
        PARTS_X + CARD_WIDTH - CARD_PAD,
        "the footer's actions end `card-pad` before the card's right edge"
    );
    assert_eq!(
        harness.get_last_action_x() - harness.get_first_action_end(),
        FOOTER_GAP,
        "its actions `group-gap` apart, in the order given"
    );
    assert_eq!(
        harness.get_last_action_bottom(),
        harness.get_described_y() + harness.get_described_height() - CARD_PAD,
        "the footer is the card's last part, `card-pad` above its bottom"
    );
}

#[test]
fn clickable_card_says_clicked_on_click_space_and_enter() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);
    let (x, y) = clicky_centre(&harness);

    headless.click(x, y);
    headless.settle();
    assert_eq!(harness.get_clicky_clicks(), 1, "a click");
    headless.key(Key::Space);
    assert_eq!(harness.get_clicky_clicks(), 2, "Space on the clicked card");
    headless.key(Key::Return);
    assert_eq!(harness.get_clicky_clicks(), 3, "Enter");
}

#[test]
fn clickable_card_is_one_tab_stop_with_its_focus_ring() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);
    let focus = {
        let colour = harness.global::<Theme>().get_focus();
        [colour.red(), colour.green(), colour.blue(), colour.alpha()]
    };
    let (x, y) = clicky_centre(&harness);
    let ring = |headless: &Headless| {
        headless.pixel((harness.get_clicky_x() - ON_RING) as usize, y as usize)
    };

    headless.click(x, y);
    headless.settle();
    assert_ne!(ring(&headless), focus, "a click shows no ring");
    // Away and back by the keyboard: the card is a stop of its own, and the ring shows.
    headless.key(Key::Tab);
    assert_ne!(ring(&headless), focus, "the focus left the card");
    headless.press_key_with(Key::Shift, Key::Tab);
    headless.settle();
    assert_eq!(ring(&headless), focus, "the ring at the card's edge");
    headless.key(Key::Return);
    assert_eq!(
        harness.get_clicky_clicks(),
        2,
        "Enter on the card the Tab came back to"
    );
}

#[test]
fn clickable_card_is_veiled_under_the_pointer_and_disabled_fades() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);
    let surface = rgba(harness.global::<Theme>().get_surface());
    let (x, y) = clicky_centre(&harness);

    assert_eq!(
        clicky_pad(&headless, &harness),
        surface,
        "`surface` at rest"
    );
    headless.hover(x, y);
    headless.settle();
    headless.wait(PAST_FAST);
    assert_ne!(clicky_pad(&headless, &harness), surface, "the hover veil");
    rest(&mut headless);
    assert_eq!(
        clicky_pad(&headless, &harness),
        surface,
        "gone when the pointer leaves"
    );

    let off = (harness.get_off_x() + IN_PAD, harness.get_off_y() + IN_PAD);
    assert_ne!(
        headless.pixel(off.0 as usize, off.1 as usize),
        surface,
        "a disabled card fades"
    );
    headless.click(off.0, off.1);
    headless.settle();
    assert_eq!(harness.get_off_clicks(), 0, "and says nothing");
}

#[test]
fn clickable_card_is_one_button_named_by_its_title() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);

    let roles = |label: &str| -> Vec<Option<AccessibleRole>> {
        ElementHandle::find_by_accessible_label(&harness, label)
            .map(|element| element.accessible_role())
            .collect()
    };
    let clickable = roles("Open the map");
    assert_eq!(
        clickable
            .iter()
            .filter(|role| **role == Some(AccessibleRole::Button))
            .count(),
        1,
        "a clickable card is one button named by its title"
    );
    assert!(
        !clickable.contains(&Some(AccessibleRole::Groupbox)),
        "and not a group named the same"
    );
    assert!(
        roles("Largest files").contains(&Some(AccessibleRole::Groupbox)),
        "a card that is not clickable stays a group named by its title"
    );
}

/// The `icon` media's square: the `empty-icon` (32) with `empty-media-pad` (8) around it, 48; a point `IN_MEDIA_PAD`
/// inside its edge is padding, clear of the glyph.
const MEDIA_SQUARE: f32 = 32.0 + 2.0 * 8.0;
const IN_MEDIA_PAD: f32 = 4.0;
/// Lucide's `search` at 32 px (its 24 grid × 4 / 3): its handle runs from (22.2, 22.2) to (28, 28) of the glyph, so
/// about 9 px right of and below the centre it is stroke; the centre itself is inside the ring, empty.
const ON_HANDLE: f32 = 9.0;

#[test]
fn empty_state_media_draws_its_icon_on_a_filled_square() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);
    let control = rgba(harness.global::<Theme>().get_control());
    let ground = headless.pixel(AWAY.0 as usize, AWAY.1 as usize);
    let at = |x: f32, y: f32| headless.pixel(x as usize, y as usize);

    assert_eq!(
        harness.get_icon_media_preferred_height(),
        MEDIA_SQUARE,
        "the square: the icon and its padding, with no inset"
    );
    // Each icon, and the square, is centred in its empty state.
    let plain = (
        harness.get_plain_media_x() + harness.get_plain_media_width() / 2.0,
        harness.get_plain_media_y() + harness.get_plain_media_height() / 2.0,
    );
    let icon = (
        harness.get_icon_media_x() + harness.get_icon_media_width() / 2.0,
        harness.get_icon_media_y() + harness.get_icon_media_height() / 2.0,
    );
    let pad = MEDIA_SQUARE / 2.0 - IN_MEDIA_PAD;
    assert_eq!(
        at(icon.0, icon.1),
        control,
        "the square fills inside the ring"
    );
    assert_eq!(
        at(icon.0 - pad, icon.1),
        control,
        "and around the icon, `empty-media-pad`"
    );
    assert_eq!(
        at(icon.0 - MEDIA_SQUARE / 2.0 - IN_MEDIA_PAD, icon.1),
        ground,
        "it stops at its side"
    );
    let stroke = (-1..=1)
        .flat_map(|dy| (-1..=1).map(move |dx| (dx as f32, dy as f32)))
        .any(|(dx, dy)| at(icon.0 + ON_HANDLE + dx, icon.1 + ON_HANDLE + dy) != control);
    assert!(stroke, "the icon is drawn over the square");
    // The plain media keeps the icon alone: no fill anywhere around it.
    assert_eq!(
        at(plain.0, plain.1),
        ground,
        "plain: nothing inside the ring"
    );
    assert_eq!(at(plain.0 - pad, plain.1), ground, "plain: no square");
}

/// The title of the clickable card with a header action.
const CUT_CLICKY_TITLE: &str = "Where the space goes on every drive of this PC, folder by folder";
/// Why the narrow empty state's second action is off.
const NARROW_SECOND_REASON: &str = "Nothing to change";

/// A point of the clickable card with a header action, inside its left padding, half way down.
fn cut_clicky_pad(harness: &KitCardsHarness) -> (f32, f32) {
    (
        harness.get_cut_clicky_x() + IN_PAD,
        harness.get_cut_clicky_y() + harness.get_cut_clicky_height() / 2.0,
    )
}

/// § 4.5: the map card opens by «a click, or «Open the map»»: the header's action sits over the card.
#[test]
fn a_clickable_cards_header_action_takes_its_own_click() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);

    press_button(&mut headless, &harness, "Show all");
    assert_eq!(harness.get_cut_clicky_action_clicks(), 1, "the action");
    assert_eq!(harness.get_cut_clicky_clicks(), 0, "not the card");
}

#[test]
fn a_clickable_cards_header_action_is_a_tab_stop_after_the_card() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);
    let (x, y) = cut_clicky_pad(&harness);

    headless.click(x, y);
    headless.settle();
    assert_eq!(harness.get_cut_clicky_clicks(), 1, "a click on the card");
    headless.key(Key::Tab);
    headless.key(Key::Return);
    assert_eq!(
        harness.get_cut_clicky_action_clicks(),
        1,
        "Tab from the card reaches its action"
    );
    assert_eq!(harness.get_cut_clicky_clicks(), 1, "Enter was the action's");
}

/// Card 1 of the component QA, round 2: a disabled card's header action is off with it.
#[test]
fn a_disabled_cards_header_action_takes_no_click() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);

    press_button(&mut headless, &harness, "Details");
    assert_eq!(harness.get_off_action_clicks(), 0, "the action is off");
    assert_eq!(harness.get_off_clicks(), 0, "and so is the card");
}

/// Nor is it a Tab stop: from the clickable card before it, Tab goes past the disabled card and its action to the next
/// card, where Enter is that card's.
#[test]
fn a_disabled_cards_header_action_is_no_tab_stop() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);
    let (x, y) = clicky_centre(&harness);

    headless.click(x, y);
    headless.settle();
    headless.key(Key::Tab);
    headless.key(Key::Return);
    assert_eq!(
        harness.get_off_action_clicks(),
        0,
        "the Tab did not stop there"
    );
    assert_eq!(
        harness.get_cut_clicky_clicks(),
        1,
        "it went on to the next card"
    );
}

#[test]
fn a_clickable_cards_cut_title_is_said_whole_in_its_tooltip() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);
    let (_, y) = cut_clicky_pad(&harness);

    headless.hover(harness.get_cut_clicky_x() + CARD_PAD + 4.0, y);
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert_eq!(bubble(&harness).as_deref(), Some(CUT_CLICKY_TITLE));
}

/// The narrow empty state's two actions (`kit-cards-harness.slint`): each sits centred in the area, the second
/// `group-gap` under the first.
fn assert_actions_stacked(harness: &KitCardsHarness, density: &str) {
    let first = only(harness, "Clear", AccessibleRole::Button);
    let second = only(harness, "Change", AccessibleRole::Button);
    let centre = harness.get_narrow_x() + harness.get_narrow_width() / 2.0;
    assert_eq!(
        second.absolute_position().y - (first.absolute_position().y + first.size().height),
        GROUP_GAP,
        "{density}: the second action `group-gap` under the first"
    );
    for (name, action) in [("first", &first), ("second", &second)] {
        let middle = action.absolute_position().x + action.size().width / 2.0;
        assert!(
            (middle - centre).abs() <= 0.5,
            "{density}: the {name} action is centred in the area: {middle} against {centre}"
        );
    }
}

/// Card #235: an area narrower than the two actions side by side (the side panel) puts them one under the other, in
/// both densities.
#[test]
fn in_a_narrow_area_the_two_actions_stack_group_gap_apart() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);

    assert_actions_stacked(&harness, "normal");
    harness.global::<Size>().set_compact(true);
    headless.settle();
    assert_actions_stacked(&harness, "compact");
}

/// A second action can be off as the first can («Clear filters» with nothing to clear): no click, and its tooltip says
/// why.
#[test]
fn a_disabled_second_action_takes_no_click_and_says_why() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);

    let second = only(&harness, "Change", AccessibleRole::Button);
    let x = second.absolute_position().x + second.size().width / 2.0;
    let y = second.absolute_position().y + second.size().height / 2.0;
    headless.hover(x, y);
    headless.settle();
    headless.wait(PAST_TOOLTIP_DELAY);
    headless.settle();
    assert_eq!(bubble(&harness).as_deref(), Some(NARROW_SECOND_REASON));
    headless.click(x, y);
    headless.settle();
    assert_eq!(harness.get_narrow_second_clicks(), 0, "no click");
}

/// Only the wider action sets the narrowest the state can be (its inset is 0 here), never the pair.
#[test]
fn the_pair_of_actions_sets_no_minimum_width() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = shown(&mut headless);

    let widest = ["Clear", "Change"]
        .map(|name| only(&harness, name, AccessibleRole::Button).size().width)
        .into_iter()
        .fold(0.0, f32::max);
    assert_eq!(
        harness.get_narrow_min_width(),
        widest,
        "the wider action alone"
    );
}
