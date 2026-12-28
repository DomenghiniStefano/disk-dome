//! The plots off screen (`crates/dome-ui/ui/components/chart/`), on their test window `KitChartPlotsHarness`.
//! LineChart: the plot inside a `chart-axis-w` column of y tick labels and a line of x tick labels, grid lines in
//! `line` at the y ticks, a reference line in `ink-muted`, the trend faded by `Opacity.chart-trend`, the points placed
//! on their axes; with `ChartDots.active` a point's dot shows only under the pointer or selected, its ring `surface`, or
//! `accent` when selected; a click and the keys walk and activate the points; the tooltip says the point's text, or its
//! label; the tick and reference labels stay inside the chart and apart; one point draws its dot and no line, equal
//! values on a flat axis lie along the plot's bottom, and a chart with no points is no Tab stop. ScatterChart: two log
//! axes give every decade the same room, the quadrant is filled `hover` and its dots are `ink`, the others `bar-fill`;
//! a dot drawn at rest shows the Kit's forced hover and press. Heatmap: cells in weeks of 7 from the first row given
//! (kept inside the week), `chart-bar-gap` apart, in the five steps of their level, shrinking to the width given; ← →
//! move a week and ↑ ↓ a day, never out of the cells. DivergingBars: an `ink-faint` axis in the middle of the bars'
//! room, grown bars right in `delta-up` and shrunk ones left in `delta-down`, in proportion to the widest change, none
//! for 0; the detail in `ink-muted`, a long name cut inside its column; ↑ ↓ walk the rows; «name: value» in the tooltip
//! and the value then the detail for a screen reader; with a row selected the others fade. Both themes.

use crate::generated::{
    ChartAxis, ChartDots, ChartPoint, ChartScale, KitChartPlotsHarness, KitState, Theme, ThemeMode,
};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{bubble, delegated_focus, only};
use dome_ui_headless::pixels::{near, over, rgba};
use dome_ui_headless::waits::{PAST_FAST, PAST_TOOLTIP_DELAY};
use i_slint_backend_testing::AccessibleRole;
use slint::platform::Key;
use slint::{ComponentHandle, ModelRc, VecModel};

dome_ui_harness::test_window!("kit-chart-plots-harness");

const WIDTH: u32 = 960;
const HEIGHT: u32 = 700;
/// Where the harness puts the charts: the left column at x = `space-32`, `dialog-sm` (400) wide, the line chart at
/// y = 32 and `line-chart-h` (250) tall, the scatter chart under it, 32 apart, `scatter-chart-h` (300) tall; the right
/// column at x = 32 + 400 + 32, the heatmap at y = 32 and the diverging bars at y = 5 × 32.
const INSET: f32 = 32.0;
const CHART: f32 = 400.0;
const LINE_HEIGHT: f32 = 250.0;
const SCATTER_HEIGHT: f32 = 300.0;
const RIGHT: f32 = INSET * 2.0 + CHART;
/// The line chart's plot: right of the `chart-axis-w` (40) column, above the x labels' `caption` line (16) and
/// `chart-label-gap` (4).
const PLOT_X: f32 = 40.0;
const PLOT_WIDTH: f32 = CHART - PLOT_X;
const PLOT_HEIGHT: f32 = LINE_HEIGHT - 16.0 - 4.0;
/// The second point (5, 40) on axes 0–10 and 0–100: half across the plot, 40 % up it.
const AUG: (f32, f32) = (PLOT_X + PLOT_WIDTH / 2.0, PLOT_HEIGHT * 0.6);
/// A heatmap cell's pitch: `heatmap-cell` (8) and `chart-bar-gap` (2).
const PITCH: f32 = 10.0;
/// The diverging bars: the axis in the middle of the room right of the `diverging-label-w` (160) column, 160 + 240 / 2;
/// the widest bar is that half less `diverging-value-w` (56) and `chart-label-gap` (4); rows are `row` (22) tall. The
/// names and details stand in the column less that gap.
const NAMES: f32 = 160.0;
const LABEL_GAP: f32 = 4.0;
const AXIS: f32 = 280.0;
const REACH: f32 = AXIS - NAMES - 56.0 - LABEL_GAP;
const ROW: f32 = 22.0;
/// How opaque the trend is (`Opacity.chart-trend`), and a mark other than the selected one (`Opacity.dimmed`).
const TREND: f32 = 0.40;
const DIMMED: f32 = 0.30;

fn open() -> (Headless, KitChartPlotsHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitChartPlotsHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

/// The window's ground, left of every chart.
fn ground(headless: &Headless) -> [u8; 4] {
    headless.pixel(INSET as usize / 2, INSET as usize * 3)
}

/// A point of the line chart, from its top left, in the window.
fn on_line(x: f32, y: f32) -> (f32, f32) {
    (INSET + x, INSET + y)
}

/// A pixel `(x, y)` from a chart's top left at `(left, top)`.
fn pixel_at(headless: &Headless, left: f32, top: f32, x: f32, y: f32) -> [u8; 4] {
    headless.pixel((left + x) as usize, (top + y) as usize)
}

/// The pixel three quarters across the line chart, 70 % up: half way between the line's last two points, (5, 40) and
/// (10, 100).
fn between_last_two(headless: &Headless) -> [u8; 4] {
    pixel_at(
        headless,
        INSET,
        INSET,
        PLOT_X + PLOT_WIDTH * 0.75,
        PLOT_HEIGHT * 0.3,
    )
}

/// A pixel on the ring of the second point's dot, right of its middle: past 4 px of fill, inside the 2 px ring.
fn aug_ring(headless: &Headless) -> [u8; 4] {
    pixel_at(headless, INSET, INSET, AUG.0 + 4.0, AUG.1)
}

/// The middle of the scatter chart's second dot, «Old» (100, 100): two thirds of the way on both log axes, `ink` at rest.
fn old_dot(headless: &Headless, harness: &KitChartPlotsHarness) -> [u8; 4] {
    pixel_at(
        headless,
        INSET,
        harness.get_scatter_y(),
        PLOT_X + PLOT_WIDTH / 3.0 * 2.0,
        SCATTER_HEIGHT / 3.0,
    )
}

/// The top and the bottom, in the window, of the one text a screen reader finds named `label`.
fn text_rows(harness: &KitChartPlotsHarness, label: &str) -> (f32, f32) {
    let text = only(harness, label, AccessibleRole::Text);
    let top = text.absolute_position().y;
    (top, top + text.size().height)
}

/// A line chart corner or point at `(x, y)`, with no label.
fn corner(x: f32, y: f32) -> ChartPoint {
    ChartPoint {
        x,
        y,
        ..Default::default()
    }
}

/// A heatmap pixel in week `column`, on day `row`: the middle of that cell's place.
fn heat_at(headless: &Headless, column: usize, row: usize) -> [u8; 4] {
    headless.pixel(
        (RIGHT + column as f32 * PITCH + 4.0) as usize,
        (INSET + row as f32 * PITCH + 4.0) as usize,
    )
}

/// The middle of heatmap cell `index`, from the first row 3, in weeks of 7.
fn cell(index: usize) -> (f32, f32) {
    let place = index + 3;
    (
        RIGHT + (place / 7) as f32 * PITCH + 4.0,
        INSET + (place % 7) as f32 * PITCH + 4.0,
    )
}

/// The middle of diverging row `index`'s height, in the window.
fn row_y(index: usize) -> f32 {
    INSET * 5.0 + index as f32 * ROW + ROW / 2.0
}

/// The pointer resting on a point until its tooltip shows.
fn rest(headless: &mut Headless, (x, y): (f32, f32)) {
    headless.hover(x, y);
    headless.settle();
    headless.advance(PAST_TOOLTIP_DELAY);
    headless.settle();
}

/// A click, then the pointer moved off the charts so no hover comes in the way.
fn click_away(headless: &mut Headless, (x, y): (f32, f32)) {
    headless.click(x, y);
    headless.hover(WIDTH as f32 - 1.0, HEIGHT as f32 - 1.0);
    headless.settle();
}

#[test]
fn the_harness_puts_the_plots_where_the_tokens_say() {
    let (_headless, harness) = open();

    assert_eq!(harness.get_inset(), INSET, "the inset is `space-32`");
    assert_eq!(harness.get_chart_width(), CHART, "`dialog-sm` wide");
    assert_eq!(harness.get_line_height(), LINE_HEIGHT, "`line-chart-h`");
    assert_eq!(harness.get_plot_x(), PLOT_X, "`chart-axis-w`");
    assert_eq!(harness.get_plot_width(), PLOT_WIDTH);
    assert_eq!(
        harness.get_plot_height(),
        PLOT_HEIGHT,
        "the x labels' line and gap under the plot"
    );
    assert_eq!(
        harness.get_scatter_height(),
        SCATTER_HEIGHT,
        "`scatter-chart-h`"
    );
    assert_eq!(harness.get_right_x(), RIGHT);
    assert_eq!(
        harness.get_cell_pitch(),
        PITCH,
        "`heatmap-cell` and `chart-bar-gap`"
    );
    assert_eq!(harness.get_cell_side(), PITCH - 2.0);
    assert_eq!(
        harness.get_heat_height(),
        7.0 * PITCH - 2.0,
        "seven rows, the last gap left out"
    );
    assert_eq!(harness.get_deltas_y(), INSET * 5.0);
    assert_eq!(harness.get_deltas_height(), 4.0 * ROW, "four rows of `row`");
    assert_eq!(harness.get_axis_x(), AXIS);
}

#[test]
fn the_grid_the_reference_and_the_trend_are_drawn_across_the_plot() {
    let (headless, harness) = open();
    let theme = harness.global::<Theme>();
    let floor = ground(&headless);
    // Away from the series' line, which is near the top at three quarters across.
    let x = PLOT_X + PLOT_WIDTH / 4.0 * 3.0;

    // The tick 50 is half way down the plot; the reference 80 is 80 % up; the trend 20 is 20 % up.
    assert_eq!(
        pixel_at(&headless, INSET, INSET, x, PLOT_HEIGHT / 2.0),
        rgba(theme.get_line()),
        "a grid line at the tick, in `line`"
    );
    assert_eq!(
        pixel_at(&headless, INSET, INSET, x, PLOT_HEIGHT * 0.2),
        rgba(theme.get_ink_muted()),
        "the reference line, in `ink-muted`"
    );
    let space = rgba(theme.get_chart_space());
    let faded = [space[0], space[1], space[2], (TREND * 255.0).round() as u8];
    assert!(
        near(
            pixel_at(&headless, INSET, INSET, x, PLOT_HEIGHT * 0.8 - 1.0),
            over(faded, floor)
        ),
        "the trend, lighter by `Opacity.chart-trend`"
    );
    assert_eq!(
        pixel_at(&headless, INSET, INSET, x, PLOT_HEIGHT * 0.7),
        floor,
        "nothing between"
    );
}

#[test]
fn the_line_runs_through_its_points() {
    let (headless, _harness) = open();
    let floor = ground(&headless);

    // From (5, 40) to (10, 100): three quarters across the plot, 70 % up.
    assert_ne!(
        between_last_two(&headless),
        floor,
        "the line crosses half way between its last two points"
    );
}

#[test]
fn an_active_dot_shows_under_the_pointer_and_its_ring_is_surface() {
    let (mut headless, harness) = open();
    let floor = ground(&headless);

    assert_eq!(aug_ring(&headless), floor, "at rest, no dot");
    rest(&mut headless, on_line(AUG.0, AUG.1));
    assert!(
        near(
            aug_ring(&headless),
            rgba(harness.global::<Theme>().get_surface())
        ),
        "under the pointer, the dot in its `surface` ring"
    );
    assert_eq!(harness.get_line_tooltip(), 1);
    assert_eq!(bubble(&harness).as_deref(), Some("Aug: 40 GB"));
}

#[test]
fn the_selected_point_is_ringed_in_accent() {
    let (mut headless, harness) = open();
    harness.set_line_selected_index(1);
    headless.settle();

    assert!(near(
        aug_ring(&headless),
        rgba(harness.global::<Theme>().get_accent())
    ));
}

#[test]
fn dots_always_shown_draw_at_rest() {
    let (mut headless, harness) = open();
    harness.set_line_dots(ChartDots::Always);
    headless.settle();

    assert!(near(
        aug_ring(&headless),
        rgba(harness.global::<Theme>().get_surface())
    ));
}

#[test]
fn a_point_without_a_tooltip_says_its_label() {
    let (mut headless, harness) = open();

    rest(&mut headless, on_line(PLOT_X + PLOT_WIDTH, 0.0));
    assert_eq!(harness.get_line_tooltip(), 2);
    assert_eq!(bubble(&harness).as_deref(), Some("Dec"));
}

#[test]
fn a_click_raises_its_point() {
    let (mut headless, harness) = open();

    click_away(&mut headless, on_line(PLOT_X, PLOT_HEIGHT));
    assert_eq!(harness.get_line_activated_index(), 0);
}

#[test]
fn the_right_arrow_reaches_the_next_point() {
    let (mut headless, harness) = open();
    click_away(&mut headless, on_line(PLOT_X, PLOT_HEIGHT));

    headless.press_key(Key::RightArrow);
    headless.press_key(Key::Return);
    assert_eq!(harness.get_line_activated_index(), 1);
}

#[test]
fn end_reaches_the_last_point_and_the_right_arrow_stops_there() {
    let (mut headless, harness) = open();
    click_away(&mut headless, on_line(PLOT_X, PLOT_HEIGHT));

    headless.press_key(Key::End);
    headless.press_key(Key::RightArrow);
    headless.press_key(Key::Space);
    assert_eq!(harness.get_line_activated_index(), 2);
}

#[test]
fn home_reaches_the_first_point() {
    let (mut headless, harness) = open();
    click_away(&mut headless, on_line(PLOT_X, PLOT_HEIGHT));

    headless.press_key(Key::End);
    headless.press_key(Key::Home);
    headless.press_key(Key::Return);
    assert_eq!(harness.get_line_activated_index(), 0);
}

#[test]
fn the_top_y_label_stays_inside_the_chart() {
    let (_headless, harness) = open();

    let (top, _) = text_rows(&harness, "100");
    assert!(
        top >= INSET,
        "the label of the tick at the plot's top starts at the chart's top, not above it: {top}"
    );
}

#[test]
fn the_lowest_y_label_stays_above_the_x_labels() {
    let (_headless, harness) = open();

    let (_, zero_bottom) = text_rows(&harness, "0");
    let (may_top, _) = text_rows(&harness, "May");
    assert!(
        zero_bottom <= INSET + PLOT_HEIGHT,
        "the label of the tick at the plot's bottom ends with the plot: {zero_bottom}"
    );
    assert!(
        zero_bottom <= may_top,
        "and never meets the first x label: {zero_bottom} over {may_top}"
    );
}

#[test]
fn a_reference_at_the_top_writes_its_label_under_its_line() {
    let (mut headless, harness) = open();
    harness.set_line_reference(100.0);
    headless.settle();

    let (top, _) = text_rows(&harness, "capacity");
    assert!(
        top > INSET,
        "no room above the line at the plot's top: the label under it, inside the chart: {top}"
    );
}

#[test]
fn a_single_point_draws_its_dot_and_no_line() {
    let (mut headless, harness) = open();
    let floor = ground(&headless);
    harness.set_line_corners(ModelRc::new(VecModel::from(vec![corner(5.0, 40.0)])));
    harness.set_line_points(ModelRc::new(VecModel::from(vec![corner(5.0, 40.0)])));
    harness.set_line_dots(ChartDots::Always);
    headless.settle();

    assert!(
        near(
            aug_ring(&headless),
            rgba(harness.global::<Theme>().get_surface())
        ),
        "its dot, in its `surface` ring"
    );
    assert_eq!(between_last_two(&headless), floor, "no line runs from it");
}

#[test]
fn equal_values_on_a_flat_axis_lie_along_the_plots_bottom() {
    let (mut headless, harness) = open();
    let floor = ground(&headless);
    harness.set_line_y_axis(ChartAxis {
        min: 40.0,
        max: 40.0,
        scale: ChartScale::Linear,
    });
    harness.set_line_corners(ModelRc::new(VecModel::from(vec![
        corner(0.0, 40.0),
        corner(10.0, 40.0),
    ])));
    headless.settle();

    let middle = PLOT_X + PLOT_WIDTH / 2.0;
    assert!(
        near(
            pixel_at(&headless, INSET, INSET, middle, PLOT_HEIGHT - 1.0),
            rgba(harness.global::<Theme>().get_chart_space())
        ),
        "the line along the plot's bottom edge, inside the chart"
    );
    assert_eq!(
        pixel_at(&headless, INSET, INSET, middle, PLOT_HEIGHT * 0.6),
        floor,
        "not at the values' height on an axis that has none"
    );
}

#[test]
fn tab_skips_a_chart_with_no_points() {
    let (mut headless, harness) = open();
    harness.set_line_points(ModelRc::default());
    headless.settle();

    headless.press_key(Key::Tab);
    headless.press_key(Key::Return);
    assert_eq!(
        harness.get_line_activated_index(),
        -1,
        "the empty line chart is no stop"
    );
    assert_eq!(
        harness.get_scatter_activated_index(),
        0,
        "the first stop is the scatter chart, on its first dot"
    );
}

#[test]
fn log_axes_give_every_decade_the_same_room() {
    let (headless, harness) = open();
    let theme = harness.global::<Theme>();
    let top = harness.get_scatter_y();
    // Three decades over 360 × 300: 10 is a third of the way on both axes, 100 two thirds.
    let small = (PLOT_X + PLOT_WIDTH / 3.0, SCATTER_HEIGHT / 3.0 * 2.0);

    assert_eq!(
        pixel_at(&headless, INSET, top, small.0, small.1),
        rgba(theme.get_bar_fill()),
        "a dot outside the quadrant is `bar-fill`, a third of the way on both log axes"
    );
    assert_eq!(
        old_dot(&headless, &harness),
        rgba(theme.get_ink()),
        "a dot inside the quadrant is `ink`, two thirds of the way"
    );
}

#[test]
fn a_dot_drawn_at_rest_shows_a_forced_hover() {
    let (mut headless, harness) = open();
    let still = old_dot(&headless, &harness);
    // The Kit forces the dot after the keyboard's: the second, «Old».
    harness.set_scatter_kit_state(KitState::Hover);
    headless.settle();
    headless.wait(PAST_FAST);

    assert_ne!(
        old_dot(&headless, &harness),
        still,
        "the hover veil over the dot"
    );
}

#[test]
fn a_dot_drawn_at_rest_shows_a_forced_press() {
    let (mut headless, harness) = open();
    let still = old_dot(&headless, &harness);
    harness.set_scatter_kit_state(KitState::Pressed);
    headless.settle();
    headless.wait(PAST_FAST);

    assert_ne!(
        old_dot(&headless, &harness),
        still,
        "the press veil over the dot"
    );
}

#[test]
fn the_quadrant_is_filled_hover() {
    let (headless, harness) = open();
    let top = harness.get_scatter_y();
    // Inside the quadrant (from 100 on both axes to their ends), below its name, beside the dot at its corner.
    let x = PLOT_X + PLOT_WIDTH / 3.0 * 2.0 + 20.0;

    assert_eq!(
        pixel_at(&headless, INSET, top, x, SCATTER_HEIGHT / 3.0 - 10.0),
        rgba(harness.global::<Theme>().get_hover())
    );
    assert_eq!(
        pixel_at(&headless, INSET, top, x, SCATTER_HEIGHT / 2.0),
        ground(&headless),
        "below 100, outside"
    );
}

#[test]
fn a_dot_takes_a_click_and_says_its_tooltip() {
    let (mut headless, harness) = open();
    let top = harness.get_scatter_y();
    let small = (
        INSET + PLOT_X + PLOT_WIDTH / 3.0,
        top + SCATTER_HEIGHT / 3.0 * 2.0,
    );

    rest(&mut headless, small);
    assert_eq!(bubble(&harness).as_deref(), Some("Small: 10 GB"));
    headless.click(small.0, small.1);
    assert_eq!(harness.get_scatter_activated_index(), 0);
}

#[test]
fn cells_stand_in_weeks_in_the_colour_of_their_level() {
    let (headless, harness) = open();
    let theme = harness.global::<Theme>();
    let at = |index: usize| {
        let (x, y) = cell(index);
        headless.pixel(x as usize, y as usize)
    };

    assert_eq!(at(0), rgba(theme.get_bar_track()), "level 0: `bar-track`");
    assert_eq!(at(1), rgba(theme.get_chart_heat_1()));
    assert_eq!(at(2), rgba(theme.get_chart_heat_2()));
    assert_eq!(at(3), rgba(theme.get_chart_heat_3()));
    assert_eq!(
        at(4),
        rgba(theme.get_chart_space()),
        "level 4: `chart-space`, at the top of the next week"
    );
    let (x, y) = cell(0);
    assert_eq!(
        headless.pixel(x as usize, (y + 5.0) as usize),
        ground(&headless),
        "two pixels of ground between two days"
    );
}

#[test]
fn cells_shrink_to_the_width_given() {
    let (mut headless, harness) = open();
    // Four weeks in 26 px: a pitch of 7, cells of 5.
    harness.set_heat_width(26.0);
    headless.settle();

    assert_eq!(harness.get_cell_pitch(), 7.0);
    assert_eq!(harness.get_cell_side(), 5.0);
    assert_eq!(
        headless.pixel((RIGHT + 7.0 + 2.0) as usize, (INSET + 2.0) as usize),
        rgba(harness.global::<Theme>().get_chart_space()),
        "the second week starts 7 px on"
    );
    // The first day (fourth row) ends at 5: then the gap.
    assert_eq!(
        headless.pixel((RIGHT + 5.0) as usize, (INSET + 3.0 * 7.0 + 2.0) as usize),
        ground(&headless)
    );
}

#[test]
fn a_first_row_outside_the_week_is_kept_at_its_nearer_end() {
    let (mut headless, harness) = open();
    let theme = harness.global::<Theme>();
    let (nothing, first_step) = (rgba(theme.get_bar_track()), rgba(theme.get_chart_heat_1()));

    // Past the week: the first day (level 0) on its last row, the second (level 1) at the top of the next week.
    harness.set_heat_first_row(9);
    headless.settle();
    assert_eq!(heat_at(&headless, 0, 6), nothing);
    assert_eq!(heat_at(&headless, 1, 0), first_step);
    // Before it: the first day at the top, the second under it.
    harness.set_heat_first_row(-2);
    headless.settle();
    assert_eq!(heat_at(&headless, 0, 0), nothing);
    assert_eq!(heat_at(&headless, 0, 1), first_step);
}

#[test]
fn the_arrows_walk_the_calendar_by_weeks_and_days() {
    let (mut headless, harness) = open();
    click_away(&mut headless, cell(0));

    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Return);
    assert_eq!(harness.get_heat_activated_index(), 1, "↓ the next day");
    headless.press_key(Key::UpArrow);
    headless.press_key(Key::UpArrow);
    headless.press_key(Key::Return);
    assert_eq!(
        harness.get_heat_activated_index(),
        0,
        "↑ the day before, and never before the first"
    );
    headless.press_key(Key::LeftArrow);
    headless.press_key(Key::RightArrow);
    headless.press_key(Key::Return);
    assert_eq!(
        harness.get_heat_activated_index(),
        7,
        "← stays in the first week, → the same day a week on"
    );
    click_away(&mut headless, cell(3));
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Return);
    assert_eq!(
        harness.get_heat_activated_index(),
        3,
        "↓ stops at the bottom of a week"
    );
    click_away(&mut headless, cell(19));
    headless.press_key(Key::RightArrow);
    headless.press_key(Key::Return);
    assert_eq!(
        harness.get_heat_activated_index(),
        19,
        "→ stays where the next week has no such day"
    );
}

#[test]
fn a_screen_reader_hears_the_cells_and_follows_the_days() {
    let (mut headless, harness) = open();

    assert_eq!(
        only(&harness, "Calendar", AccessibleRole::List).accessible_item_count(),
        Some(20)
    );
    assert_eq!(
        only(&harness, "d1", AccessibleRole::ListItem)
            .accessible_description()
            .as_deref(),
        Some("Day 1: 0.1 GB")
    );
    click_away(&mut headless, cell(0));
    headless.press_key(Key::DownArrow);
    assert_eq!(delegated_focus(harness.window()).as_deref(), Some("d1"));
}

#[test]
fn a_cell_says_its_tooltip() {
    let (mut headless, harness) = open();

    rest(&mut headless, cell(1));
    assert_eq!(harness.get_heat_tooltip(), 1);
    assert_eq!(bubble(&harness).as_deref(), Some("Day 1: 0.1 GB"));
}

#[test]
fn bars_grow_right_and_shrink_left_of_the_axis() {
    let (headless, harness) = open();
    let theme = harness.global::<Theme>();
    let floor = ground(&headless);
    let at = |x: f32, row: usize| headless.pixel((RIGHT + x) as usize, row_y(row) as usize);
    let up = rgba(theme.get_delta_up());
    let down = rgba(theme.get_delta_down());

    assert_eq!(
        at(AXIS, 0),
        rgba(theme.get_ink_faint()),
        "the axis, `ink-faint`"
    );
    // +10 is the widest: the whole reach right of the axis; +5 half of it.
    assert_eq!(
        at(AXIS + 1.0, 0),
        up,
        "grown: right of the axis, `delta-up`"
    );
    assert_eq!(at(AXIS + REACH, 0), up);
    assert_eq!(at(AXIS + REACH + 2.0, 0), floor, "and no longer");
    assert_eq!(
        at(AXIS + REACH / 2.0, 1),
        up,
        "half the change, half the length"
    );
    assert_eq!(at(AXIS + REACH / 2.0 + 2.0, 1), floor);
    // −2.5 is a quarter: 15 px left of the axis.
    assert_eq!(
        at(AXIS - 1.0, 2),
        down,
        "shrunk: left of the axis, `delta-down`"
    );
    assert_eq!(at(AXIS - REACH / 4.0, 2), down);
    assert_eq!(at(AXIS - REACH / 4.0 - 2.0, 2), floor);
    assert_eq!(at(AXIS + 3.0, 3), floor, "no change, no bar");
}

#[test]
fn a_rows_detail_is_written_in_ink_muted() {
    let (headless, harness) = open();
    let floor = ground(&headless);
    let faint = rgba(harness.global::<Theme>().get_ink_faint());
    // How far a pixel stands from the ground: text in `ink-faint` never stands further than `ink-faint` itself.
    let distance = |pixel: [u8; 4]| -> u32 {
        pixel
            .iter()
            .zip(floor)
            .map(|(&a, b)| u32::from(a.abs_diff(b)))
            .sum()
    };
    let detail = only(&harness, "ProgramData", AccessibleRole::Text);
    let (at, size) = (detail.absolute_position(), detail.size());
    let pixels = headless.pixels_in(
        at.x as usize..(at.x + size.width) as usize,
        at.y as usize..(at.y + size.height) as usize,
    );

    assert!(
        pixels
            .iter()
            .any(|&pixel| distance(pixel) > distance(faint)),
        "the detail stands out more than `ink-faint`: `ink-muted` (§ 4.7: text in `ink` / `ink-muted`)"
    );
}

#[test]
fn a_long_name_is_cut_inside_its_column() {
    let (mut headless, harness) = open();
    harness.set_first_delta_label(
        "a folder name far longer than the whole column of names and details".into(),
    );
    headless.settle();
    let floor = ground(&headless);
    let rows = (INSET * 5.0) as usize..(INSET * 5.0 + ROW) as usize;

    assert_eq!(
        headless.ink_columns(
            (RIGHT + NAMES - LABEL_GAP) as usize..(RIGHT + AXIS) as usize,
            rows,
            floor
        ),
        None,
        "nothing of the name between its column and the axis"
    );
    assert_eq!(
        only(&harness, "+10 GB", AccessibleRole::Text)
            .absolute_position()
            .x,
        RIGHT + AXIS + 1.0 + REACH + LABEL_GAP,
        "the value still beyond its bar's end"
    );
}

#[test]
fn a_row_says_its_name_and_value_and_a_screen_reader_its_detail() {
    let (mut headless, harness) = open();

    rest(&mut headless, (RIGHT + 100.0, row_y(0)));
    assert_eq!(harness.get_deltas_tooltip(), 0);
    assert_eq!(bubble(&harness).as_deref(), Some("docker: +10 GB"));
    assert_eq!(
        only(&harness, "Downloads", AccessibleRole::ListItem)
            .accessible_description()
            .as_deref(),
        Some("-2.5 GB, Users"),
        "the value, then where it is"
    );
    assert_eq!(
        only(&harness, "OBS", AccessibleRole::ListItem)
            .accessible_description()
            .as_deref(),
        Some("+5 GB"),
        "no detail, the value alone"
    );
}

#[test]
fn up_and_down_walk_the_rows() {
    let (mut headless, harness) = open();
    click_away(&mut headless, (RIGHT + 100.0, row_y(0)));
    assert_eq!(harness.get_deltas_activated_index(), 0);

    headless.press_key(Key::DownArrow);
    headless.press_key(Key::DownArrow);
    headless.press_key(Key::Return);
    assert_eq!(harness.get_deltas_activated_index(), 2, "↓ the next row");
    headless.press_key(Key::UpArrow);
    headless.press_key(Key::UpArrow);
    headless.press_key(Key::UpArrow);
    headless.press_key(Key::RightArrow);
    headless.press_key(Key::Return);
    assert_eq!(
        harness.get_deltas_activated_index(),
        0,
        "↑ stops at the first row, and → does not leave the column"
    );
}

#[test]
fn with_a_row_selected_the_other_bars_fade() {
    let (mut headless, harness) = open();
    let floor = ground(&headless);
    let up = rgba(harness.global::<Theme>().get_delta_up());
    harness.set_deltas_selected_index(0);
    headless.settle();

    let at = |row: usize| headless.pixel((RIGHT + AXIS + 4.0) as usize, row_y(row) as usize);
    assert_eq!(at(0), up, "the selected bar keeps its colour");
    let faded = [up[0], up[1], up[2], (DIMMED * 255.0).round() as u8];
    assert!(
        near(at(1), over(faded, floor)),
        "another fades by `Opacity.dimmed`"
    );
}

#[test]
fn the_light_theme_draws_its_own_deltas() {
    let (mut headless, harness) = open();
    let theme = harness.global::<Theme>();
    let dark = rgba(theme.get_delta_up());
    theme.set_mode(ThemeMode::Light);
    headless.settle();
    headless.wait(PAST_FAST);

    let light = rgba(theme.get_delta_up());
    assert_ne!(light, dark, "the token has a light value");
    assert_eq!(
        headless.pixel((RIGHT + AXIS + 4.0) as usize, row_y(0) as usize),
        light
    );
}
