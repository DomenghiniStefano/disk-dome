//! The charts off screen (`crates/dome-ui/ui/components/chart/`), on their test window `KitChartHarness`. BarChart:
//! equal columns `chart-bar-gap` (2 px) apart in whole pixels, bars in proportion to the tallest on a baseline above
//! the labels, a bar of 0 drawn as nothing, a bar's own colour or `chart-space`; a click and Enter or Space on the
//! keyboard's bar raise `bar-activated`; ← → walk the bars without going round, Home and End reach the ends; the tooltip
//! says the bar's text on hover, at once from the keyboard, and Esc puts it away; a screen reader hears a list of list
//! items named by their labels with the tooltip as their description, and follows the keys; with one bar selected the
//! others fade by `Opacity.dimmed`. StackedBar: segments in proportion `chart-gap` (1 px) apart, «label: detail» in the
//! tooltip, a click raises `segment-activated`. Sparkline: the line rises from the bottom left to the top right, lies
//! flat through the middle for equal values, draws nothing without values. StatTile: a figure too wide for its tile is
//! cut and said whole in the tooltip. Both themes; the sizes stay in both densities.

use crate::generated::{KitChartHarness, Size, Theme, ThemeMode};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{bubble, delegated_focus, only};
use dome_ui_headless::pixels::{near, over, rgba};
use dome_ui_headless::waits::{PAST_FAST, PAST_TOOLTIP_DELAY};
use i_slint_backend_testing::AccessibleRole;
use slint::platform::Key;
use slint::{ComponentHandle, ModelRc, VecModel};

dome_ui_harness::test_window!("kit-chart-harness");

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// Where the harness puts the charts: x = `space-32`, `dialog-sm` (400) wide; the bar chart `bar-chart-h` (190) tall
/// at y = 32, the stacked bar `stacked-bar-h` (14) tall.
const INSET: f32 = 32.0;
const CHART: f32 = 400.0;
const BARS_HEIGHT: f32 = 190.0;
const STACK_HEIGHT: f32 = 14.0;
/// The baseline from the chart's top: 190 less the labels' `caption` line (16), `chart-label-gap` (4) and the hairline.
const BASELINE: f32 = 190.0 - 16.0 - 4.0 - 1.0;
/// The five columns' left and right edges: 400 px and four gaps of 2, each edge at round(i × 402 / 5), the gap after
/// it left out.
const COLUMNS: [(f32, f32); 5] = [
    (0.0, 78.0),
    (80.0, 159.0),
    (161.0, 239.0),
    (241.0, 320.0),
    (322.0, 400.0),
];
/// The sparkline's box: `sparkline-w` × `sparkline-h`.
const LINE_WIDTH: f32 = 120.0;
const LINE_HEIGHT: f32 = 26.0;
/// How opaque a mark other than the selected one is: `Opacity.dimmed`.
const DIMMED: f32 = 0.30;

fn open() -> (Headless, KitChartHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitChartHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

/// The middle of bar `index`'s column, in the window.
fn column_x(index: usize) -> f32 {
    let (left, right) = COLUMNS[index];
    INSET + (left + right) / 2.0
}

/// The row just above the baseline, in the window: every bar above 0 is drawn there.
fn foot_y(harness: &KitChartHarness) -> f32 {
    harness.get_bars_y() + BASELINE - 1.0
}

/// The window's ground, left of every chart.
fn ground(headless: &Headless, harness: &KitChartHarness) -> [u8; 4] {
    headless.pixel(INSET as usize / 2, harness.get_bars_y() as usize)
}

/// The pointer resting on a point until its tooltip shows.
fn rest(headless: &mut Headless, x: f32, y: f32) {
    headless.hover(x, y);
    headless.settle();
    headless.advance(PAST_TOOLTIP_DELAY);
    headless.settle();
}

/// A click on March (the third bar), then the pointer moved off the charts so no hover tooltip comes in the way.
fn click_march(headless: &mut Headless, harness: &KitChartHarness) {
    headless.click(column_x(2), harness.get_bars_y() + BASELINE / 2.0);
    headless.hover(WIDTH as f32 - 1.0, HEIGHT as f32 - 1.0);
    headless.settle();
}

#[test]
fn the_harness_puts_the_charts_where_the_tokens_say() {
    let (_headless, harness) = open();

    assert_eq!(harness.get_inset(), INSET, "the inset is `space-32`");
    assert_eq!(harness.get_chart_width(), CHART, "`dialog-sm` wide");
    assert_eq!(harness.get_bars_height(), BARS_HEIGHT, "`bar-chart-h`");
    assert_eq!(harness.get_stack_height(), STACK_HEIGHT, "`stacked-bar-h`");
    assert_eq!(
        harness.get_baseline_y(),
        BASELINE,
        "the baseline sits above the labels"
    );
    assert_eq!(harness.get_line_width(), LINE_WIDTH, "`sparkline-w`");
    assert_eq!(harness.get_line_height(), LINE_HEIGHT, "`sparkline-h`");
}

#[test]
fn bars_stand_in_equal_columns_two_pixels_apart() {
    let (headless, harness) = open();
    let space = rgba(harness.global::<Theme>().get_chart_space());
    let floor = ground(&headless, &harness);
    let y = foot_y(&harness) as usize;

    for (index, (left, right)) in COLUMNS.iter().enumerate().filter(|(index, _)| *index != 3) {
        assert_ne!(
            headless.pixel((INSET + left) as usize, y),
            floor,
            "bar {index} starts at its column's left edge"
        );
        assert_ne!(
            headless.pixel((INSET + right) as usize - 1, y),
            floor,
            "bar {index} ends at its column's right edge"
        );
    }
    for (left, _) in COLUMNS.iter().skip(1) {
        for gap in 1..=2 {
            assert_eq!(
                headless.pixel((INSET + left) as usize - gap, y),
                floor,
                "two pixels of ground between two bars"
            );
        }
    }
    assert_eq!(
        headless.pixel(column_x(0) as usize, y),
        space,
        "a bar with no colour of its own is `chart-space`"
    );
    assert_eq!(
        headless.pixel(column_x(4) as usize, y),
        rgba(harness.global::<Theme>().get_delta_down()),
        "a bar takes its own colour"
    );
    assert_eq!(
        headless.pixel(column_x(3) as usize, y),
        floor,
        "a bar of 0 draws nothing"
    );
}

#[test]
fn bars_are_as_tall_as_their_share_of_the_tallest() {
    let (headless, harness) = open();
    let floor = ground(&headless, &harness);
    let top = harness.get_bars_y();

    // March (4) is the tallest and reaches the top; January (1) is a quarter of it: 169 / 4 = 42.25 px.
    assert_ne!(
        headless.pixel(column_x(2) as usize, top as usize),
        floor,
        "the tallest bar reaches the top"
    );
    let january = BASELINE / 4.0;
    assert_ne!(
        headless.pixel(
            column_x(0) as usize,
            (top + BASELINE - january + 1.0) as usize
        ),
        floor,
        "a quarter of the tallest is a quarter of the room"
    );
    assert_eq!(
        headless.pixel(
            column_x(0) as usize,
            (top + BASELINE - january - 2.0) as usize
        ),
        floor,
        "and no taller"
    );
    assert_eq!(
        headless.pixel(column_x(0) as usize, (top + BASELINE) as usize),
        rgba(harness.global::<Theme>().get_line()),
        "the baseline is a `line` hairline"
    );
}

#[test]
fn a_click_on_a_column_raises_its_index() {
    let (mut headless, harness) = open();

    headless.click(column_x(3), harness.get_bars_y() + BASELINE / 2.0);
    assert_eq!(
        harness.get_bars_activated_index(),
        3,
        "even a bar of 0 takes a click"
    );
    headless.click(column_x(1), harness.get_bars_y() + BARS_HEIGHT - 4.0);
    assert_eq!(
        harness.get_bars_activated_index(),
        1,
        "the label is part of its column"
    );
    assert_eq!(harness.get_bars_activations(), 2);
}

#[test]
fn the_arrows_home_and_end_walk_the_bars_and_enter_activates() {
    let (mut headless, harness) = open();
    click_march(&mut headless, &harness);

    headless.press_key(Key::RightArrow);
    headless.press_key(Key::Return);
    assert_eq!(
        harness.get_bars_activated_index(),
        3,
        "→ reaches the next bar"
    );
    headless.press_key(Key::End);
    headless.press_key(Key::RightArrow);
    headless.press_key(Key::Space);
    assert_eq!(
        harness.get_bars_activated_index(),
        4,
        "End reaches the last bar, and → stops there"
    );
    headless.press_key(Key::Home);
    headless.press_key(Key::LeftArrow);
    headless.press_key(Key::Return);
    assert_eq!(
        harness.get_bars_activated_index(),
        0,
        "Home reaches the first bar, and ← stops there"
    );
}

#[test]
fn the_keyboard_starts_on_the_selected_bar() {
    let (mut headless, harness) = open();
    harness.set_bars_selected_index(4);
    headless.settle();

    // Tab reaches the bar chart first: the keyboard is on the selected bar before any click.
    headless.press_key(Key::Tab);
    headless.press_key(Key::Return);
    assert_eq!(harness.get_bars_activated_index(), 4);
}

#[test]
fn resting_on_a_bar_says_its_tooltip_or_its_label() {
    let (mut headless, harness) = open();

    rest(
        &mut headless,
        column_x(2),
        harness.get_bars_y() + BASELINE / 2.0,
    );
    assert_eq!(harness.get_bars_tooltip(), 2);
    assert_eq!(bubble(&harness).as_deref(), Some("March: 4 GB"));
    rest(
        &mut headless,
        column_x(4),
        harness.get_bars_y() + BASELINE / 2.0,
    );
    assert_eq!(
        bubble(&harness).as_deref(),
        Some("May"),
        "without a tooltip, the label"
    );
}

#[test]
fn the_keyboards_bar_shows_its_tooltip_at_once_and_esc_puts_it_away() {
    let (mut headless, harness) = open();
    click_march(&mut headless, &harness);

    headless.press_key(Key::RightArrow);
    headless.settle();
    assert_eq!(
        harness.get_bars_tooltip(),
        3,
        "the tooltip follows the keys"
    );
    assert_eq!(bubble(&harness).as_deref(), Some("April: nothing"));
    headless.press_key(Key::Escape);
    headless.settle();
    assert_eq!(harness.get_bars_tooltip(), -1, "Esc puts it away");
}

#[test]
fn a_screen_reader_hears_a_list_of_the_bars_and_follows_the_keys() {
    let (mut headless, harness) = open();
    harness.set_bars_selected_index(2);
    headless.settle();

    let months = only(&harness, "Months", AccessibleRole::List);
    assert_eq!(
        months.accessible_item_count(),
        Some(5),
        "the list says how many"
    );
    let march = only(&harness, "Mar", AccessibleRole::ListItem);
    assert_eq!(
        march.accessible_item_index(),
        Some(2),
        "each bar says its place"
    );
    assert_eq!(
        march.accessible_description().as_deref(),
        Some("March: 4 GB"),
        "and its value"
    );
    assert_eq!(
        march.accessible_item_selected(),
        Some(true),
        "the selected bar is said so"
    );
    assert_eq!(
        only(&harness, "Jan", AccessibleRole::ListItem).accessible_item_selected(),
        Some(false)
    );

    click_march(&mut headless, &harness);
    headless.press_key(Key::LeftArrow);
    assert_eq!(
        delegated_focus(harness.window()).as_deref(),
        Some("Feb"),
        "a screen reader follows the keys from bar to bar"
    );
}

#[test]
fn a_screen_readers_press_on_a_bar_activates_it() {
    let (mut headless, harness) = open();

    only(&harness, "Feb", AccessibleRole::ListItem).invoke_accessible_default_action();
    headless.settle();
    assert_eq!(harness.get_bars_activated_index(), 1);
}

#[test]
fn with_a_bar_selected_the_others_fade() {
    let (mut headless, harness) = open();
    let theme = harness.global::<Theme>();
    let floor = ground(&headless, &harness);
    let space = rgba(theme.get_chart_space());
    let y = foot_y(&harness) as usize;
    harness.set_bars_selected_index(2);
    headless.settle();

    assert_eq!(
        headless.pixel(column_x(2) as usize, y),
        space,
        "the selected bar keeps its colour"
    );
    let faded = [
        space[0],
        space[1],
        space[2],
        (DIMMED * 255.0).round() as u8,
    ];
    assert!(
        near(headless.pixel(column_x(0) as usize, y), over(faded, floor)),
        "another bar fades by `Opacity.dimmed`"
    );
}

#[test]
fn segments_share_the_bar_one_pixel_apart() {
    let (headless, harness) = open();
    let theme = harness.global::<Theme>();
    let floor = ground(&headless, &harness);
    let y = (harness.get_stack_y() + STACK_HEIGHT / 2.0) as usize;
    let at = |x: f32| headless.pixel((INSET + x) as usize, y);

    // 1 : 2 : 2 of 400 less two gaps of 1: 0–80, 81–240, 241–400 (`dome_ui::chart::spans`).
    assert_eq!(
        at(79.0),
        rgba(theme.get_chart_space()),
        "the first segment ends at 80"
    );
    assert_eq!(at(80.0), floor, "one pixel of ground");
    assert_eq!(
        at(81.0),
        rgba(theme.get_delta_down()),
        "the second starts at 81"
    );
    assert_eq!(at(239.0), rgba(theme.get_delta_down()));
    assert_eq!(at(240.0), floor);
    assert_eq!(
        at(241.0),
        rgba(theme.get_bar_fill()),
        "the third fills the rest"
    );
    assert_eq!(at(398.0), rgba(theme.get_bar_fill()));
}

#[test]
fn a_segment_says_its_label_and_detail_and_takes_a_click() {
    let (mut headless, harness) = open();
    let y = harness.get_stack_y() + STACK_HEIGHT / 2.0;

    rest(&mut headless, INSET + 40.0, y);
    assert_eq!(harness.get_stack_tooltip(), 0);
    assert_eq!(bubble(&harness).as_deref(), Some("Games: 120 GB"));
    rest(&mut headless, INSET + 160.0, y);
    assert_eq!(
        bubble(&harness).as_deref(),
        Some("Archives"),
        "no detail, the label alone"
    );
    assert_eq!(
        only(&harness, "Other", AccessibleRole::ListItem)
            .accessible_description()
            .as_deref(),
        Some("240 GB"),
        "a screen reader hears the detail after the name"
    );

    headless.click(INSET + 300.0, y);
    assert_eq!(harness.get_stack_activated_index(), 2);
    headless.press_key(Key::LeftArrow);
    headless.press_key(Key::Return);
    assert_eq!(
        harness.get_stack_activated_index(),
        1,
        "the keys walk the segments"
    );
    assert_eq!(harness.get_stack_activations(), 2);
}

#[test]
fn a_sparkline_rises_lies_flat_or_draws_nothing() {
    let (mut headless, harness) = open();
    let floor = ground(&headless, &harness);
    let x = |offset: f32| (INSET + offset) as usize;
    let y = |offset: f32| (harness.get_line_y() + offset) as usize;

    // 0 then 10: from the bottom left to the top right, so the middle is lit half way up and the top left is not.
    assert_ne!(
        headless.pixel(x(60.0), y(13.0)),
        floor,
        "the line crosses the middle"
    );
    assert_ne!(
        headless.pixel(x(1.0), y(25.0)),
        floor,
        "it starts at the bottom left"
    );
    assert_eq!(
        headless.pixel(x(4.0), y(2.0)),
        floor,
        "the top left stays empty"
    );

    harness.set_line_values(ModelRc::new(VecModel::from(vec![5.0, 5.0, 5.0])));
    headless.settle();
    assert_ne!(
        headless.pixel(x(60.0), y(13.0)),
        floor,
        "equal values lie through the middle"
    );
    assert_eq!(headless.pixel(x(60.0), y(2.0)), floor);

    harness.set_line_values(ModelRc::new(VecModel::from(Vec::<f32>::new())));
    headless.settle();
    assert!(
        headless
            .pixels_in(x(0.0)..x(LINE_WIDTH), y(0.0)..y(LINE_HEIGHT))
            .iter()
            .all(|pixel| *pixel == floor),
        "no values draw nothing"
    );
}

#[test]
fn a_figure_too_wide_for_its_tile_is_cut_and_said_whole() {
    let (mut headless, harness) = open();

    assert!(!harness.get_tile_cut(), "a figure that fits is whole");
    assert!(harness.get_narrow_cut(), "one too wide is cut");
    rest(
        &mut headless,
        harness.get_narrow_x() + harness.get_narrow_width() / 2.0,
        harness.get_tile_y() + 8.0,
    );
    assert_eq!(bubble(&harness).as_deref(), Some("1,234,567.89 GB"));
}

#[test]
fn the_light_theme_draws_its_own_chart_colour() {
    let (mut headless, harness) = open();
    let theme = harness.global::<Theme>();
    let dark = rgba(theme.get_chart_space());
    theme.set_mode(ThemeMode::Light);
    headless.settle();
    headless.wait(PAST_FAST);

    let light = rgba(theme.get_chart_space());
    assert_ne!(light, dark, "the token has a light value");
    assert_eq!(
        headless.pixel(column_x(0) as usize, foot_y(&harness) as usize),
        light
    );
}

#[test]
fn the_charts_keep_their_sizes_in_compact_density() {
    let (mut headless, harness) = open();
    harness.global::<Size>().set_compact(true);
    headless.settle();

    assert_eq!(harness.get_bars_height(), BARS_HEIGHT);
    assert_eq!(
        harness.get_baseline_y(),
        BASELINE,
        "the labels keep their caption line"
    );
    assert_eq!(harness.get_stack_height(), STACK_HEIGHT);
    assert_eq!(harness.get_line_height(), LINE_HEIGHT);
}
