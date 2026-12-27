//! ProgressBar and UsageBar off screen (`crates/dome-ui/ui/components/progress-bar/progress-bar.slint`,
//! `crates/dome-ui/ui/components/usage-bar/usage-bar.slint`), on their test window `KitProgressHarness`: a 2 px
//! determinate scan line that fills `value` of `maximum`, eases to a new value (at once with reduced motion), keeps
//! inside its track and says its value; an indeterminate one whose 30 % segment slides across the track over the frames
//! (by pixels) at an even pace, from just off the start to just off the end, and stays still over the start with
//! reduced motion; a paused or failed one in `warning` or `danger`, said as such, and an indeterminate one in either
//! still over its whole track; usage bars 6 px and 4 px tall in both densities, drawn at once, `bar-fill` on
//! `bar-track`, `warning` only above 90 %, saying their value or the screen's words.

use std::time::Duration;

dome_ui_harness::test_window!("kit-progress-harness");

use crate::generated::{
    KitProgressHarness, ProgressBarMode, ProgressBarState, ProgressBarTone, Size, Theme,
};
use dome_ui_headless::Headless;
use dome_ui_headless::access::{description, only, value};
use dome_ui_headless::pixels::rgba;
use dome_ui_headless::waits::PAST_BASE;
use i_slint_backend_testing::AccessibleRole;
use slint::ComponentHandle;

/// The names a screen reader hears for the determinate bar and the first usage bar (`kit-progress-harness.slint`).
const PROGRESS: &str = "Analysis of C:";
/// The indeterminate bar's.
const SWEEP: &str = "Reading the MFT";
const USED: &str = "C: used";
/// The usage bar 91 % full, above its warning share.
const FULL: &str = "E: used";

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// Where the harness puts the bars: x = `space-32`, one `space-32` below the other, `dialog-sm` (400) wide.
const INSET: f32 = 32.0;
const BAR: f32 = 400.0;
/// `crates/dome-ui/ui/components/progress-bar/progress-bar.slint`,
/// `crates/dome-ui/ui/components/usage-bar/usage-bar.slint`: the scan line is 2 px; usage bars 6 px on the drive cards,
/// 4 px in the picker.
const LINE: f32 = 2.0;
const USAGE: f32 = 6.0;
const USAGE_SMALL: f32 = 4.0;
/// `crates/dome-ui/ui/components/progress-bar/progress-bar.slint`: the indeterminate segment covers 30 % of the track:
/// 0.30 × 400 = 120.
const SEGMENT: f32 = 120.0;
/// Half of `Motion.base`: with `ease-out` the fill is past half its way by then (~97 % of it), linear it would be at
/// half.
const HALF_EASE: Duration = Duration::from_millis(70);
/// Between two looks at the sliding segment: it crosses 400 + 120 px in `slow` × 6 = 1200 ms, linear, so 43.3 px a
/// look, and starts over 520 px back. Thirteen looks span the whole sweep, so one of them sees it start over.
const STEP: Duration = Duration::from_millis(100);
const LOOKS: usize = 13;
const SWEEP_STEP: f32 = (BAR + SEGMENT) * 100.0 / 1200.0;

/// What a screen reader hears as the value of the bar it knows as `label`.
fn said(harness: &KitProgressHarness, label: &str) -> String {
    value(harness, label, AccessibleRole::ProgressIndicator)
}

/// Which columns of a bar's track are lit (not the window's ground), along one row of pixels.
fn lit(headless: &Headless, y: f32, ground: [u8; 4]) -> Vec<bool> {
    (0..BAR as usize)
        .map(|column| headless.pixel(INSET as usize + column, y as usize) != ground)
        .collect()
}

fn open() -> (Headless, KitProgressHarness) {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitProgressHarness::new().expect("the harness compiles");
    // The words are checked in English whatever the PC's language is.
    slint::select_bundled_translation("en").expect("English is the source");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.settle();
    (headless, harness)
}

/// The window's ground, left of every bar.
fn window_ground(headless: &Headless, harness: &KitProgressHarness) -> [u8; 4] {
    headless.pixel(INSET as usize / 2, harness.get_progress_y() as usize)
}

#[test]
fn the_harness_puts_the_bars_where_the_tokens_say() {
    let (_headless, harness) = open();

    assert_eq!(
        harness.get_inset(),
        INSET,
        "the harness's inset is `space-32`"
    );
    assert_eq!(
        harness.get_bar_width(),
        BAR,
        "the bars are `dialog-sm` wide"
    );
    assert_eq!(harness.get_progress_x(), INSET, "the first bar's place");
}

#[test]
fn a_determinate_line_fills_its_share_in_accent_and_says_its_value() {
    let (headless, harness) = open();
    let accent = rgba(harness.global::<Theme>().get_accent());
    let ground = window_ground(&headless, &harness);

    // 2 px, 25 of 100 fills 100 of 400 px, in `accent`, the rest of the track transparent.
    assert_eq!(harness.get_progress_height(), LINE, "the scan line is 2 px");
    assert_eq!(harness.get_progress_fill(), 100.0, "25 % of 400 px");
    assert_eq!(harness.get_progress_state(), ProgressBarState::Loading);
    assert_eq!(
        said(&harness, PROGRESS),
        "25 %",
        "a screen reader says the filled share as a percentage"
    );
    let line_y = harness.get_progress_y() as usize;
    assert_eq!(
        headless.pixel(INSET as usize + 50, line_y),
        accent,
        "the fill is `accent`"
    );
    assert_eq!(
        headless.pixel(INSET as usize + 200, line_y),
        ground,
        "the track is transparent"
    );
}

#[test]
fn a_new_value_eases_in() {
    let (mut headless, harness) = open();

    // `base`, `docs/slint.md` › Motion: not yet there in the next frame, there after the ease.
    harness.set_progress_value(75.0);
    headless.settle();
    assert!(
        harness.get_progress_fill() < 300.0,
        "the fill eases to a new value, it does not jump"
    );
    headless.wait(HALF_EASE);
    let half = harness.get_progress_fill();
    assert!(
        half > 250.0 && half < 300.0,
        "`ease-out`: at half the ease the fill is well past half its way (200), at {half}"
    );
    headless.wait(PAST_BASE);
    assert_eq!(harness.get_progress_fill(), 300.0, "75 % of 400 px");
}

#[test]
fn a_value_outside_the_range_shows_full_or_empty() {
    let (mut headless, harness) = open();

    harness.set_progress_value(150.0);
    headless.wait(PAST_BASE);
    assert_eq!(
        harness.get_progress_fill(),
        BAR,
        "past the maximum it is full"
    );
    assert_eq!(harness.get_progress_state(), ProgressBarState::Complete);
    assert_eq!(said(&harness, PROGRESS), "100 %", "said within the range");
    harness.set_progress_value(-10.0);
    headless.wait(PAST_BASE);
    assert_eq!(harness.get_progress_fill(), 0.0, "below 0 it is empty");
    assert_eq!(said(&harness, PROGRESS), "0 %", "said within the range");
}

#[test]
fn the_fill_is_the_values_share_of_the_maximum() {
    let (mut headless, harness) = open();

    harness.set_progress_maximum(200.0);
    harness.set_progress_value(50.0);
    headless.wait(PAST_BASE);
    assert_eq!(harness.get_progress_fill(), 100.0, "50 of 200 is a quarter");
}

#[test]
fn a_maximum_of_0_or_less_fills_nothing() {
    let (mut headless, harness) = open();

    harness.set_progress_maximum(0.0);
    headless.wait(PAST_BASE);
    assert_eq!(
        harness.get_progress_fill(),
        0.0,
        "a maximum of 0 fills nothing"
    );
    // A negative value over a negative maximum would fill a quarter if only 0 were refused.
    harness.set_progress_value(-50.0);
    harness.set_progress_maximum(-200.0);
    headless.wait(PAST_BASE);
    assert_eq!(
        harness.get_progress_fill(),
        0.0,
        "a maximum below 0 fills nothing"
    );
}

/// `docs/slint.md` › Accessibility and languages: «62 percent», never the raw float (a third is 33.333332).
#[test]
fn a_progress_bar_says_its_share_of_the_maximum_as_a_whole_percentage() {
    let (mut headless, harness) = open();

    harness.set_progress_maximum(3.0);
    harness.set_progress_value(1.0);
    headless.settle();
    assert_eq!(said(&harness, PROGRESS), "33 %", "a third, rounded down");
}

/// ProgressBar 1 of the component QA, round 2: a scan near its end is still running, so it is not said done.
#[test]
fn a_progress_bar_near_its_end_is_not_said_done() {
    let (mut headless, harness) = open();

    harness.set_progress_value(99.6);
    headless.settle();
    assert_eq!(said(&harness, PROGRESS), "99 %", "rounded down, not to 100");
}

/// And one that has started is not said at 0.
#[test]
fn a_progress_bar_just_started_is_not_said_at_0() {
    let (mut headless, harness) = open();

    harness.set_progress_value(0.4);
    headless.settle();
    assert_eq!(said(&harness, PROGRESS), "1 %", "up to 1 below 1 %");
}

/// QA round 3: an exact share is said exactly, never one percent too few (`53 / 100` as a `float` ratio floors to 52).
#[test]
fn an_exact_share_is_said_exactly() {
    let (mut headless, harness) = open();

    harness.set_progress_value(53.0);
    headless.settle();
    assert_eq!(said(&harness, PROGRESS), "53 %", "53 of 100");
}

/// The range a screen reader gets is the said share's, 0 to 100 per cent, whatever the screen's `maximum` (a byte
/// count), so the number and the range agree; the usage bar's too.
#[test]
fn a_bars_range_is_in_percent_as_its_value_is_said() {
    let (mut headless, harness) = open();

    harness.set_progress_maximum(4_200.0);
    harness.set_usage_maximum(953.0);
    headless.settle();
    for label in [PROGRESS, USED] {
        let bar = only(&harness, label, AccessibleRole::ProgressIndicator);
        assert_eq!(
            (
                bar.accessible_value_minimum(),
                bar.accessible_value_maximum()
            ),
            (Some(0.0), Some(100.0)),
            "{label}: 0 to 100 per cent"
        );
    }
}

#[test]
fn a_progress_bar_says_the_screens_own_words() {
    let (mut headless, harness) = open();

    harness.set_progress_words("1.2 of 4.2 GB".into());
    headless.settle();
    assert_eq!(
        said(&harness, PROGRESS),
        "1.2 of 4.2 GB",
        "the screen's own words"
    );
}

#[test]
fn an_indeterminate_bar_says_no_value() {
    let (mut headless, harness) = open();
    // Words set, so it is seen that not even those are said.
    harness.set_progress_words("1.2 of 4.2 GB".into());
    headless.settle();

    harness.set_progress_mode(ProgressBarMode::Indeterminate);
    headless.settle();
    assert_eq!(
        harness.get_progress_state(),
        ProgressBarState::Indeterminate
    );
    assert_eq!(said(&harness, PROGRESS), "", "no value while indeterminate");
}

/// Looked at by pixels over the frames, the lit columns change at every look and are never more than the segment; once
/// wholly inside the track, they are it; partly off it, nothing shows past its ends.
#[test]
fn an_indeterminate_segment_sweeps_the_track_at_an_even_pace() {
    let (mut headless, harness) = open();
    let ground = window_ground(&headless, &harness);

    assert_eq!(harness.get_sweep_state(), ProgressBarState::Indeterminate);
    // 0.30 has no exact `f32`: 0.30 × 400 comes out a few millionths over 120.
    assert!(
        (harness.get_sweep_width() - SEGMENT).abs() < 0.001,
        "the segment is 30 % of the track"
    );
    let sweep_y = harness.get_sweep_y();
    let mut looks = Vec::new();
    let mut places = Vec::new();
    let mut whole = 0;
    for _ in 0..LOOKS {
        headless.wait(STEP);
        let x = harness.get_sweep_x();
        places.push(x);
        let row = lit(&headless, sweep_y, ground);
        let count = row.iter().filter(|on| **on).count() as f32;
        assert!(count <= SEGMENT + 1.0, "never more than the segment is lit");
        // `lit` reads only the track's own columns, so the clipping is read just outside its ends.
        if x < 0.0 || x + SEGMENT > BAR {
            let beside = |column: f32| headless.pixel(column as usize, sweep_y as usize);
            assert_eq!(
                (beside(INSET - 2.0), beside(INSET + BAR + 1.0)),
                (ground, ground),
                "partly off the track, the segment is clipped by it (at {x})"
            );
        }
        if x >= 1.0 && x + SEGMENT <= BAR - 1.0 {
            assert!(
                (count - SEGMENT).abs() <= 1.0,
                "inside the track, the whole segment shows"
            );
            whole += 1;
        }
        looks.push(row);
    }
    // Linear, crossing in `progress-sweep`: the same step at every look, or the same step less the whole crossing
    // where it starts over, which it does once in the sweep.
    let moves: Vec<f32> = places.windows(2).map(|pair| pair[1] - pair[0]).collect();
    assert!(
        moves.iter().all(|step| (step - SWEEP_STEP).abs() < 0.5
            || (step - (SWEEP_STEP - BAR - SEGMENT)).abs() < 0.5),
        "it moves at an even pace and crosses in `progress-sweep`: {moves:?}"
    );
    assert_eq!(
        moves.iter().filter(|step| **step < 0.0).count(),
        1,
        "it starts over once a sweep"
    );
    let first = places.iter().copied().fold(f32::MAX, f32::min);
    let last = places.iter().copied().fold(f32::MIN, f32::max);
    // Looks one step apart over a whole sweep: one of them is within a step of each end of the crossing, the
    // segment wholly before the start (−120) and wholly past the end (400).
    assert!(
        first <= SWEEP_STEP - SEGMENT + 0.5 && last >= BAR - SWEEP_STEP - 0.5,
        "it enters from just off the start and leaves just off the end: {first} … {last}"
    );
    assert!(
        looks.windows(2).all(|pair| pair[0] != pair[1]),
        "the segment moves at every look"
    );
    assert!(whole > 0, "the segment was seen wholly inside the track");
}

#[test]
fn with_reduced_motion_a_new_value_is_reached_at_once() {
    let (mut headless, harness) = open();
    // A settled bar of 50 of 200 to move from.
    harness.set_progress_maximum(200.0);
    harness.set_progress_value(50.0);
    headless.wait(PAST_BASE);

    harness.set_reduced(true);
    headless.settle();
    harness.set_progress_value(100.0);
    headless.settle();
    assert_eq!(harness.get_progress_fill(), 200.0, "100 of 200, at once");
}

#[test]
fn with_reduced_motion_the_segment_stays_still_over_the_start() {
    let (mut headless, harness) = open();
    let ground = window_ground(&headless, &harness);
    let sweep_y = harness.get_sweep_y();

    harness.set_reduced(true);
    headless.settle();
    headless.wait(STEP);
    assert_eq!(
        harness.get_sweep_x(),
        0.0,
        "the still segment sits at the start"
    );
    let still = lit(&headless, sweep_y, ground);
    assert!(
        still[0] && still[SEGMENT as usize - 2],
        "it covers the first 30 %"
    );
    assert!(!still[SEGMENT as usize + 2], "and nothing past it");
    headless.wait(STEP * 3);
    assert_eq!(lit(&headless, sweep_y, ground), still, "it does not move");
}

/// Fluent's ShowPaused / ShowError: a scan waiting fills in `warning`, one stopped by a failure in `danger`.
#[test]
fn a_paused_bar_fills_in_warning_and_a_failed_one_in_danger() {
    let (mut headless, harness) = open();
    let warning = rgba(harness.global::<Theme>().get_warning());
    let danger = rgba(harness.global::<Theme>().get_danger());
    let line_y = harness.get_progress_y() as usize;

    harness.set_progress_tone(ProgressBarTone::Paused);
    headless.settle();
    assert_eq!(
        headless.pixel(INSET as usize + 50, line_y),
        warning,
        "paused: `warning`"
    );
    harness.set_progress_tone(ProgressBarTone::Danger);
    headless.settle();
    assert_eq!(
        headless.pixel(INSET as usize + 50, line_y),
        danger,
        "error: `danger`"
    );
}

/// Never colour alone (`docs/slint.md` › Colour): the tone is said after the bar's name.
#[test]
fn a_paused_or_failed_bar_says_so() {
    let (mut headless, harness) = open();
    let said_tone = |harness: &KitProgressHarness| {
        description(harness, PROGRESS, AccessibleRole::ProgressIndicator)
    };

    assert_eq!(said_tone(&harness), "", "a running bar says no tone");
    harness.set_progress_tone(ProgressBarTone::Paused);
    headless.settle();
    assert_eq!(said_tone(&harness), "Paused");
    harness.set_progress_tone(ProgressBarTone::Danger);
    headless.settle();
    assert_eq!(said_tone(&harness), "Error");
}

/// WinUI's IndeterminatePaused: a paused indeterminate bar stops sliding and fills its whole track in `warning`.
#[test]
fn a_paused_indeterminate_bar_stands_still_over_its_whole_track() {
    let (headless, harness) = standing_still(ProgressBarTone::Paused);
    let warning = rgba(harness.global::<Theme>().get_warning());
    assert_eq!(
        headless.pixel(INSET as usize + 200, harness.get_sweep_y() as usize),
        warning,
        "in `warning`"
    );
    assert_eq!(
        description(&harness, SWEEP, AccessibleRole::ProgressIndicator),
        "Paused",
        "with no value to say, the tone is still said"
    );
}

/// Stopped by a failure, the bar stands still over its whole track as when paused (Fluent's ShowError).
#[test]
fn an_error_indeterminate_bar_stands_still_over_its_whole_track() {
    let (headless, harness) = standing_still(ProgressBarTone::Danger);
    let danger = rgba(harness.global::<Theme>().get_danger());
    assert_eq!(
        headless.pixel(INSET as usize + 200, harness.get_sweep_y() as usize),
        danger,
        "in `danger`"
    );
}

/// The indeterminate bar in `tone`, checked to stand at the start over its whole track, every column lit, and not to
/// move three steps later.
fn standing_still(tone: ProgressBarTone) -> (Headless, KitProgressHarness) {
    let (mut headless, harness) = open();
    let ground = window_ground(&headless, &harness);
    let sweep_y = harness.get_sweep_y();

    harness.set_sweep_tone(tone);
    headless.wait(STEP);
    assert_eq!(harness.get_sweep_x(), 0.0, "it stands at the start");
    assert_eq!(harness.get_sweep_width(), BAR, "it covers the whole track");
    let still = lit(&headless, sweep_y, ground);
    assert!(
        still.iter().all(|on| *on),
        "every column of the track is lit"
    );
    headless.wait(STEP * 3);
    assert_eq!(harness.get_sweep_x(), 0.0, "it does not move");
    (headless, harness)
}

#[test]
fn usage_bars_are_6_and_4_px_tall_in_both_densities() {
    let (mut headless, harness) = open();

    assert_eq!(harness.get_used_height(), USAGE, "a drive card's usage bar");
    assert_eq!(
        harness.get_picker_height(),
        USAGE_SMALL,
        "the drive picker's usage bar"
    );
    harness.global::<Size>().set_compact(true);
    headless.settle();
    assert_eq!(harness.get_used_height(), USAGE, "the same in compact");
    assert_eq!(
        harness.get_picker_height(),
        USAGE_SMALL,
        "the same in compact"
    );
}

#[test]
fn a_usage_bar_fills_its_share_in_bar_fill_on_bar_track() {
    let (headless, harness) = open();
    let bar_fill = rgba(harness.global::<Theme>().get_bar_fill());
    let bar_track = rgba(harness.global::<Theme>().get_bar_track());

    // 50 of 100 fills half.
    assert_eq!(harness.get_used_fill(), BAR / 2.0, "half the drive");
    assert_eq!(
        harness.get_picker_fill(),
        BAR / 2.0,
        "half the drive, small"
    );
    assert_eq!(
        said(&harness, USED),
        "50 %",
        "a screen reader says the percentage"
    );
    let used_y = (harness.get_used_y() + USAGE / 2.0) as usize;
    assert_eq!(
        headless.pixel(INSET as usize + 100, used_y),
        bar_fill,
        "the fill"
    );
    assert_eq!(
        headless.pixel(INSET as usize + 300, used_y),
        bar_track,
        "the track"
    );
}

#[test]
fn a_usage_bar_says_the_screens_own_words() {
    let (mut headless, harness) = open();

    harness.set_usage_words("931 GB of 953 GB".into());
    headless.settle();
    assert_eq!(
        said(&harness, USED),
        "931 GB of 953 GB",
        "a usage bar says the screen's own words"
    );
}

#[test]
fn a_usage_value_outside_the_range_shows_full_or_empty() {
    let (mut headless, harness) = open();

    // Read as the progress bar's values are.
    harness.set_usage_value(150.0);
    headless.settle();
    assert_eq!(
        harness.get_used_fill(),
        BAR,
        "past the drive's size it is full"
    );
    harness.set_usage_value(-10.0);
    headless.settle();
    assert_eq!(harness.get_used_fill(), 0.0, "below 0 it is empty");
}

/// The data never moves (`docs/slint.md` › Motion).
#[test]
fn a_usage_bar_draws_a_new_value_at_once() {
    let (mut headless, harness) = open();

    harness.set_usage_value(25.0);
    headless.settle();
    assert_eq!(harness.get_used_fill(), BAR / 4.0, "drawn at once");
    assert!(!harness.get_used_warning(), "a quarter full does not warn");
}

/// Exactly 90 stays `bar-fill`, 91 turns `warning`.
#[test]
fn a_usage_bar_warns_only_above_90_percent() {
    let (headless, harness) = open();
    let bar_fill = rgba(harness.global::<Theme>().get_bar_fill());
    let warning = rgba(harness.global::<Theme>().get_warning());

    assert!(!harness.get_edge_warning(), "exactly 90 % does not warn");
    assert!(harness.get_full_warning(), "above 90 % warns");
    let edge_y = (harness.get_edge_y() + USAGE / 2.0) as usize;
    let full_y = (harness.get_full_y() + USAGE / 2.0) as usize;
    assert_eq!(
        headless.pixel(INSET as usize + 100, edge_y),
        bar_fill,
        "90 %: `bar-fill`"
    );
    assert_eq!(
        headless.pixel(INSET as usize + 100, full_y),
        warning,
        "91 %: `warning`"
    );
}

/// Never colour alone (`docs/slint.md` › Colour): a warning fill is also said.
#[test]
fn a_usage_bar_above_its_warning_share_says_almost_full() {
    let (_headless, harness) = open();

    assert_eq!(
        said(&harness, FULL),
        "91 %, almost full",
        "91 % warns, and says so"
    );
    assert_eq!(
        said(&harness, USED),
        "50 %",
        "half full says only the share"
    );
}
