//! Timeline (`crates/ui/ui/screens/timeline.slint`, `docs/screens.md` § 4.5 «Timeline», § 4.7 «Calendar», § 6.6
//! «Where filters come from»): what the file dates of the drive shown say, counted on a worker from its scan as Explore
//! keeps it and under the tab's filters (`diskdome_core::views::dates`, by local day with each moment's own daylight
//! saving, `diskdome_core::LocalDays`: the rule the written filters read their dates with), as the Overview counts
//! (`crate::counting`, which shows it: `counting::refresh_shown`): one count at a time, the latest wanted waiting, each
//! drive's last count kept and shown at once while its scan, the scan's edits and the filter are the same, a count of a
//! scan replaced or closed dropped. The bars and cells reach `TimelineApi` with their labels and tooltips built from
//! `TimelineWords`. A bar or a cell drills into Explore with its day or month as a filter chip (`modified:2026-11-24`,
//! `modified:2026-11`, written by `Filter::written`), added to the filters in force; Back returns with the filters of
//! before (`navigation::drill_with_chip`). Nothing here changes a file (rule 3).

use std::cell::RefCell;
use std::ops::RangeInclusive;
use std::sync::Arc;

use diskdome_core::views::{CALENDAR_DAYS, DateBuckets, LAST_DAYS, MONTHS, dates, month_starts};
use diskdome_core::{
    Filter, FilteredTotals, LocalDays, SharedTree, age_bucket, civil_from_days, day_start,
};
use diskdome_platform::clock::offset_at;
use slint::{Color, ComponentHandle, SharedString, Weak};

use crate::counting::{self, Count, CountedSection, Counting, Job, Key};
use crate::explore_tree::read;
use crate::file_types::{Look, WindowLook};
use crate::generated::{
    ChartBar, ChartCell, Drive, MainWindow, Section, TimelineApi, TimelineWords,
};
use crate::model;
use crate::navigation;
use crate::scan_time::local_time;
use crate::table_cells::size_text;

const DAY: u32 = 86_400;
/// Days since 1970-01-01, a Thursday, plus this, modulo a week, count the weekday from Monday (0).
const MONDAY_SHIFT: i64 = 3;
const WEEK: i64 = 7;
/// The Calendar's steps above «nothing» (`ChartCell::level` 1 to 4, § 4.7: five steps).
const HEAT_STEPS: usize = 4;

/// What a worker counted: the buckets, seen at `now` (Unix seconds) on local day `today`.
pub(crate) struct Counted {
    key: Key,
    now: u32,
    today: i32,
    buckets: DateBuckets,
}

impl Count for Counted {
    fn key(&self) -> &Key {
        &self.key
    }
}

/// The count on screen: which, and the day its bars count back from, for the clicks.
struct Shown {
    key: Key,
    today: i32,
}

pub(crate) struct Timeline {
    window: Weak<MainWindow>,
    counting: Counting<Job, Counted>,
    shown: Option<Shown>,
}

thread_local! {
    // shortcut: one Timeline per thread, the main window's, as one Overview (`overview::OVERVIEW`).
    static TIMELINE: RefCell<Option<Timeline>> = const { RefCell::new(None) };
}

fn with<T>(act: impl FnOnce(&mut Timeline) -> T) -> Option<T> {
    TIMELINE.with_borrow_mut(|timeline| timeline.as_mut().map(act))
}

/// Wires the main window's `TimelineApi`, with nothing counted yet.
pub fn install(window: &MainWindow) {
    TIMELINE.set(Some(Timeline {
        window: window.as_weak(),
        counting: Counting::new(count, poll),
        shown: None,
    }));
    let api = window.global::<TimelineApi>();
    let weak = window.as_weak();
    api.on_day_activated(move |index| drill(&weak, day_chip(LAST_DAYS, index)));
    let weak = window.as_weak();
    api.on_calendar_activated(move |index| drill(&weak, day_chip(CALENDAR_DAYS, index)));
    let weak = window.as_weak();
    api.on_month_activated(move |index| {
        let chip = today().and_then(|today| {
            let starts = month_starts(today);
            match usize::try_from(index).ok()? {
                0 => Some(modified(0..=second(starts[0]) - 1)),
                bar if bar < MONTHS => {
                    let start = starts[bar - 1];
                    Some(modified(second(start)..=second(next_month(start)) - 1))
                }
                _ => None,
            }
        });
        drill(&weak, chip);
    });
}

/// The local day the bars on screen count back from; none before a count is shown.
fn today() -> Option<i32> {
    with(|t| t.shown.as_ref().map(|shown| shown.today)).flatten()
}

/// The chip of the day at `index` of `count` days ending today (a bar of the week, a cell of the Calendar); none outside
/// them or before a count is shown.
fn day_chip(count: usize, index: i32) -> Option<String> {
    let index = usize::try_from(index).ok().filter(|&i| i < count)?;
    let day = today()? - i32::try_from(count - 1 - index).ok()?;
    Some(modified(second(day)..=second(day + 1) - 1))
}

/// The first second of local day `day`, as the written filters read a date (`diskdome_core::parse_search`).
fn second(day: i32) -> u32 {
    u32::try_from(day_start(i64::from(day), offset_at)).unwrap_or(0)
}

/// The first day of the month after the one that starts on `start`: 31 days on always falls in it.
fn next_month(start: i32) -> i32 {
    let later = start + 31;
    let (_, _, day) = civil_from_days(i64::from(later));
    later - (day as i32 - 1)
}

/// `modified:` over `range`, as the search field writes it (`modified:2026-11`, `modified:<2025-01-01`).
fn modified(range: RangeInclusive<u32>) -> String {
    Filter {
        modified: range,
        ..Filter::default()
    }
    .written(&[], offset_at)
}

/// Explore with a bar's or a cell's `chip` added to the tab's filters (`navigation::drill_with_chip`).
fn drill(window: &Weak<MainWindow>, chip: Option<String>) {
    if let (Some(window), Some(chip)) = (window.upgrade(), chip) {
        navigation::drill_with_chip(&window, &chip);
    }
}

impl CountedSection for Timeline {
    const SECTION: Section = Section::Timeline;
    type Job = Job;
    type Counted = Counted;

    fn with_counting<T>(
        act: impl FnOnce(&mut Counting<Job, Counted>, Option<&Key>) -> T,
    ) -> Option<T> {
        with(|t| act(&mut t.counting, t.shown.as_ref().map(|s| &s.key)))
    }

    fn show_at_once(
        window: &MainWindow,
        drive: &Drive,
        _: &SharedTree,
        _: Option<&Arc<FilteredTotals>>,
    ) {
        window.global::<TimelineApi>().set_drive(drive.name.clone());
    }

    fn show_count(window: &MainWindow, at: usize) {
        show_kept(window, at);
    }

    fn uncounted(window: &MainWindow) {
        with(|t| t.shown = None);
        window.global::<TimelineApi>().set_counted(false);
    }

    fn job(_: &Drive, job: Job) -> Option<Job> {
        Some(job)
    }
}

/// The date buckets of `job`, on a worker.
fn count(job: Job) -> Counted {
    let tree = read(&job.tree);
    let local = LocalDays::new(offset_at);
    let buckets = dates(
        &tree,
        tree.root,
        job.filtered.as_deref(),
        job.now,
        &|moment| local.day(moment),
    );
    Counted {
        today: local.day(job.now),
        now: job.now,
        buckets,
        key: job.key,
    }
}

/// Every `scan::POLL` while a count runs: the count that ended shown when it is current (`Counting::ended_shown`) and
/// the section is shown.
fn poll() {
    let ended = with(|t| t.counting.ended_shown(&t.window)).flatten();
    counting::show_ended(ended, Section::Timeline, show_kept);
}

/// The count kept at `at` on screen: its bars and cells with their labels and tooltips.
fn show_kept(window: &MainWindow, at: usize) {
    let api = window.global::<TimelineApi>();
    let words = window.global::<TimelineWords>();
    let look = WindowLook(window.as_weak());
    with(|t| {
        let counted = &t.counting.counts[at];
        show_days(&api, &words, counted);
        show_months(&api, &words, &look, counted);
        show_calendar(&api, &words, counted);
        t.shown = Some(Shown {
            key: counted.key.clone(),
            today: counted.today,
        });
    });
    api.set_counted(true);
}

fn bytes(b: u64) -> SharedString {
    SharedString::from(size_text(b as f64))
}

/// A day's tooltip: its weekday, its date and its bytes.
fn day_tip(words: &TimelineWords, day: i32, b: u64) -> SharedString {
    words.invoke_tip(weekday(words, day), date_text(day).into(), bytes(b))
}

/// Modified in the last 7 days: a bar per day.
fn show_days(api: &TimelineApi, words: &TimelineWords, counted: &Counted) {
    let (buckets, today) = (&counted.buckets, counted.today);
    let days: Vec<ChartBar> = (0..LAST_DAYS)
        .zip(buckets.last_days)
        .map(|(slot, b)| {
            let day = today - (LAST_DAYS - 1 - slot) as i32;
            ChartBar {
                value: b as f32,
                label: weekday(words, day),
                tooltip: day_tip(words, day, b),
                // Bytes, in the chart's own `chart-space` (§ 4.7).
                color: Color::default(),
            }
        })
        .collect();
    api.set_days_text(bytes(buckets.last_days.iter().sum()));
    api.set_days(model(days));
}

/// When the space arrived: «earlier», then a bar per month.
fn show_months(
    api: &TimelineApi,
    words: &TimelineWords,
    look: &WindowLook<MainWindow>,
    counted: &Counted,
) {
    let (buckets, today) = (&counted.buckets, counted.today);
    let starts = month_starts(today);
    // Each month in the age of its newest day, the earlier bar in that of the day before the first month.
    let age = |newest: i32| {
        let ago = u32::try_from(today - newest).unwrap_or(0);
        look.age(age_bucket(
            counted.now.saturating_sub(ago * DAY),
            counted.now,
        ))
    };
    let month_name = |start: i32| {
        let (year, month, _) = civil_from_days(i64::from(start));
        (
            words.invoke_month(month as i32),
            SharedString::from(year.to_string()),
        )
    };
    let (first_month, first_year) = month_name(starts[0]);
    let mut months = vec![ChartBar {
        value: buckets.months[0] as f32,
        label: words.get_earlier(),
        tooltip: words.invoke_earlier_tip(first_month, first_year, bytes(buckets.months[0])),
        color: age(starts[0] - 1),
    }];
    months.extend(starts.iter().enumerate().map(|(slot, &start)| {
        let b = buckets.months[slot + 1];
        let (month, year) = month_name(start);
        let newest = starts.get(slot + 1).map_or(today, |next| next - 1);
        ChartBar {
            value: b as f32,
            label: month.clone(),
            tooltip: words.invoke_tip(month, year, bytes(b)),
            color: age(newest),
        }
    }));
    api.set_dated(buckets.months.iter().any(|&b| b > 0));
    api.set_months_text(bytes(buckets.months.iter().sum()));
    api.set_months(model(months));
}

/// The Calendar: a cell per day, in its step.
fn show_calendar(api: &TimelineApi, words: &TimelineWords, counted: &Counted) {
    let buckets = &counted.buckets;
    let first = counted.today - (CALENDAR_DAYS - 1) as i32;
    let levels = heat_levels(&buckets.calendar);
    let cells: Vec<ChartCell> = buckets
        .calendar
        .iter()
        .zip(levels)
        .enumerate()
        .map(|(slot, (&b, level))| {
            let day = first + slot as i32;
            ChartCell {
                level,
                label: date_text(day).into(),
                tooltip: day_tip(words, day, b),
            }
        })
        .collect();
    api.set_calendar_first_row(weekday_index(first));
    api.set_calendar_text(bytes(buckets.calendar.iter().sum()));
    api.set_calendar(model(cells));
}

/// The weekday of local day `day`, 0 Monday.
fn weekday_index(day: i32) -> i32 {
    (i64::from(day) + MONDAY_SHIFT).rem_euclid(WEEK) as i32
}

fn weekday(words: &TimelineWords, day: i32) -> SharedString {
    words.invoke_weekday(weekday_index(day))
}

/// Local day `day` as the interface writes a date (§ 4.1: «2026-11-24»): its date read with no offset.
fn date_text(day: i32) -> String {
    local_time(i64::from(day) * i64::from(DAY), 0).date_text()
}

/// Each day's step in the Calendar (§ 4.7: five steps): 0 with nothing; else 1 to 4 by the quarter of the days with
/// something it falls in, so one huge day does not leave every other one in the faintest step.
fn heat_levels(days: &[u64]) -> Vec<i32> {
    let mut active: Vec<u64> = days.iter().copied().filter(|&b| b > 0).collect();
    active.sort_unstable();
    let edges: Vec<u64> = (1..HEAT_STEPS)
        .map(|quarter| {
            active
                .get(active.len() * quarter / HEAT_STEPS)
                .copied()
                .unwrap_or(0)
        })
        .collect();
    days.iter()
        .map(|&b| {
            if b == 0 {
                0
            } else {
                1 + edges.iter().filter(|&&edge| b >= edge).count() as i32
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{heat_levels, modified, next_month, second, weekday_index};

    /// 2026-11-01 and 2026-12-01, in days (`diskdome_core::views` counts 2026-12-28 as 20 815).
    const NOV_1_2026: i32 = 20_758;
    const DEC_1_2026: i32 = 20_788;

    #[test]
    fn the_calendar_steps_by_quarters_of_the_days_with_something() {
        assert_eq!(heat_levels(&[0, 1, 2, 3, 4]), [0, 1, 2, 3, 4]);
        assert_eq!(
            heat_levels(&[0, 1, 1000]),
            [0, 2, 4],
            "one huge day leaves the other above the faintest"
        );
        assert_eq!(heat_levels(&[0, 0, 7]), [0, 0, 4]);
        assert_eq!(heat_levels(&[0, 0]), [0, 0]);
    }

    /// In this PC's zone, whichever it is: the chips are written and read with the same local days.
    #[test]
    fn a_day_a_month_and_before_are_written_as_the_search_field_reads_them() {
        let day = NOV_1_2026 + 23;
        assert_eq!(
            modified(second(day)..=second(day + 1) - 1),
            "modified:2026-11-24"
        );
        assert_eq!(next_month(NOV_1_2026), DEC_1_2026);
        assert_eq!(
            modified(second(NOV_1_2026)..=second(DEC_1_2026) - 1),
            "modified:2026-11"
        );
        assert_eq!(modified(0..=second(NOV_1_2026) - 1), "modified:<2026-11-01");
    }

    #[test]
    fn weekdays_count_from_monday() {
        assert_eq!(weekday_index(0), 3, "1970-01-01, a Thursday");
        assert_eq!(weekday_index(NOV_1_2026 + 23), 1, "2026-11-24, a Tuesday");
    }
}
