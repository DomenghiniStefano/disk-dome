//! The local day of a moment and the first moment of a local day, daylight saving of each moment included: the one rule
//! the Timeline's bars (`views::dates`) and the written filters' dates (`modified:2026-11-24`, [`crate::parse_search`],
//! `Filter::written`) share, so a file is in the bar of the day whose filter it passes (`docs/screens.md` § 4.5, § 6.6).
//! No clock here: the zone is a function the caller gives (`diskdome_platform::clock::offset_at` in the app, a fixed
//! one in the tests).

use std::cell::Cell;

use crate::DAY;

/// The local zone's offset from UTC at a Unix moment, in seconds east (+3600 in Rome in winter), with the daylight
/// saving of that moment.
pub type OffsetAt = fn(i64) -> i32;

/// The local day (days since 1970-01-01) of Unix moment `moment`, in the zone `offset_at`.
pub fn local_day(moment: i64, offset_at: OffsetAt) -> i64 {
    day_at(moment, offset_at(moment))
}

/// The first Unix second whose local day is `day`. Its midnight read as UTC, moved by the offset there, gives a moment
/// near it; the offset at that moment gives the midnight's own. Where a change skips midnight, that lands before the
/// change, in the day before: the day then starts at the change, where the offset before it ends. One limit, reached by
/// no zone's rules today: a fall back a little after midnight that sets the clock back across it (00:30 to 23:30)
/// repeats midnight, and this gives the second one, so the moments between the two are in the day's bar but pass the
/// day before's filter.
pub fn day_start(day: i64, offset_at: OffsetAt) -> i64 {
    let midnight = day * i64::from(DAY);
    let near = midnight - i64::from(offset_at(midnight));
    let start = midnight - i64::from(offset_at(near));
    if local_day(start, offset_at) < day {
        midnight - i64::from(offset_at(start))
    } else {
        start
    }
}

/// The local day of `moment` at `offset`: the one formula of [`local_day`] and [`LocalDays::day`].
fn day_at(moment: i64, offset: i32) -> i64 {
    (moment + i64::from(offset)).div_euclid(i64::from(DAY))
}

/// [`local_day`] for every file of a drive (`views::dates` asks it once per file): the zone is asked at both ends of the
/// moment's UTC day once per day, and for the moment itself only on a day the offset changes within.
pub struct LocalDays {
    offset_at: OffsetAt,
    /// Per UTC day since 1970: its offset all day, `UNKNOWN` until asked, `CHANGES` when it changes within the day.
    offsets: Vec<Cell<i32>>,
}

const UNKNOWN: i32 = i32::MIN;
const CHANGES: i32 = i32::MAX;

impl LocalDays {
    pub fn new(offset_at: OffsetAt) -> Self {
        Self {
            offset_at,
            offsets: vec![Cell::new(UNKNOWN); (u32::MAX / DAY) as usize + 1],
        }
    }

    /// The local day of `moment` (Unix seconds), as [`local_day`] gives it.
    pub fn day(&self, moment: u32) -> i32 {
        let utc_day = moment / DAY;
        let slot = &self.offsets[utc_day as usize];
        if slot.get() == UNKNOWN {
            let start = i64::from(utc_day) * i64::from(DAY);
            let (first, last) = (
                (self.offset_at)(start),
                (self.offset_at)(start + i64::from(DAY) - 1),
            );
            slot.set(if first == last { first } else { CHANGES });
        }
        let offset = match slot.get() {
            CHANGES => (self.offset_at)(i64::from(moment)),
            all_day => all_day,
        };
        day_at(i64::from(moment), offset) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::{LocalDays, day_start, local_day};
    use crate::testing::{MAR_29_2026, NOV_24_2026, NOW, OCT_25_2026, rome, utc};
    use crate::{DAY, Filter, parse_search};

    const HOUR: i64 = 3600;

    /// New York: −5 h all the year round in this test.
    fn new_york(_: i64) -> i32 {
        -5 * 3600
    }

    /// A zone at −4 h that moves to −3 h at its midnight of 2026-11-24, skipping it: that day starts at 01:00.
    fn skips_midnight(moment: i64) -> i32 {
        if moment >= SKIPPED_AT {
            -3 * 3600
        } else {
            -4 * 3600
        }
    }
    const SKIPPED_AT: i64 = NOV_24_2026 * DAY as i64 + 4 * HOUR;

    /// The first second of local day `day` in `zone` and the last, as `u32` moments.
    fn bounds(day: i64, zone: super::OffsetAt) -> (u32, u32) {
        let first = day_start(day, zone);
        let past = day_start(day + 1, zone);
        (first as u32, (past - 1) as u32)
    }

    /// At `local` seconds past the local midnight of `day` in `zone`, a Unix moment.
    fn at(day: i64, local: i64, zone: super::OffsetAt) -> u32 {
        (day_start(day, zone) + local) as u32
    }

    /// `modified:<day>` and the Timeline both put `moment` on local day `day` in `zone`.
    fn filter_and_bar_agree(moment: u32, day: i64, written: &str, zone: super::OffsetAt) {
        let parsed = parse_search(&format!("modified:{written}"), NOW, zone);
        assert_eq!(parsed.errors, [], "{written}");
        assert!(
            parsed.filter.modified.contains(&moment),
            "{moment} passes modified:{written}"
        );
        assert_eq!(
            i64::from(LocalDays::new(zone).day(moment)),
            day,
            "{moment} is in {written}'s bar"
        );
        let (first, last) = bounds(day, zone);
        let chip = Filter {
            modified: first..=last,
            ..Filter::default()
        }
        .written(&[], zone);
        assert_eq!(chip, format!("modified:{written}"), "the bar's chip");
    }

    #[test]
    fn a_file_at_23_30_local_passes_its_days_filter_and_is_in_its_bar() {
        // In New York 23:30 on 24 November is 04:30 UTC on the 25th.
        let moment = at(NOV_24_2026, 23 * HOUR + 30 * 60, new_york);
        assert_eq!(i64::from(moment) / i64::from(DAY), NOV_24_2026 + 1);
        filter_and_bar_agree(moment, NOV_24_2026, "2026-11-24", new_york);
        let next = parse_search("modified:2026-11-25", NOW, new_york);
        assert!(
            !next.filter.modified.contains(&moment),
            "not the next day's"
        );
        // In Rome 00:30 on 24 November is 23:30 UTC on the 23rd.
        let moment = at(NOV_24_2026, 30 * 60, rome);
        assert_eq!(i64::from(moment) / i64::from(DAY), NOV_24_2026 - 1);
        filter_and_bar_agree(moment, NOV_24_2026, "2026-11-24", rome);
    }

    #[test]
    fn across_a_daylight_saving_change_each_moment_keeps_its_day() {
        // 29 March: winter time until 02:00 local, summer time after; 00:30 is 23:30 UTC on the 28th.
        filter_and_bar_agree(
            at(MAR_29_2026, 30 * 60, rome),
            MAR_29_2026,
            "2026-03-29",
            rome,
        );
        // 23:30 local in summer time, 21:30 UTC: still the 29th, and the 30th starts 2 h before UTC's.
        let late = (MAR_29_2026 * i64::from(DAY) + 21 * HOUR + 30 * 60) as u32;
        filter_and_bar_agree(late, MAR_29_2026, "2026-03-29", rome);
        assert_eq!(
            day_start(MAR_29_2026 + 1, rome),
            (MAR_29_2026 + 1) * i64::from(DAY) - 2 * HOUR
        );
        // The day of the change has 23 hours, 25 October 25.
        let length = |day: i64| day_start(day + 1, rome) - day_start(day, rome);
        assert_eq!(length(MAR_29_2026), 23 * HOUR);
        assert_eq!(length(OCT_25_2026), 25 * HOUR);
        // 25 October: 00:30 summer time is 22:30 UTC on the 24th; 23:30 winter time is 22:30 UTC on the 25th.
        filter_and_bar_agree(
            at(OCT_25_2026, 30 * 60, rome),
            OCT_25_2026,
            "2026-10-25",
            rome,
        );
        let late = (OCT_25_2026 * i64::from(DAY) + 22 * HOUR + 30 * 60) as u32;
        filter_and_bar_agree(late, OCT_25_2026, "2026-10-25", rome);
        // A month across the change: from 1 March in winter time to 1 April in summer time.
        let march = parse_search("modified:2026-03", NOW, rome).filter.modified;
        assert_eq!(
            (i64::from(*march.start()), i64::from(*march.end()) + 1),
            (
                day_start(MAR_29_2026 - 28, rome),
                day_start(MAR_29_2026 + 3, rome)
            )
        );
        assert_eq!(
            day_start(MAR_29_2026 - 28, rome),
            (MAR_29_2026 - 28) * i64::from(DAY) - HOUR
        );
        // From the change day on, and up to the day after the other change: written as one bound and read back.
        let after = day_start(MAR_29_2026, rome) as u32..=u32::MAX;
        let before = 0..=(day_start(OCT_25_2026 + 1, rome) - 1) as u32;
        for (range, text) in [
            (after, "modified:>2026-03-28"),
            (before, "modified:<2026-10-26"),
        ] {
            let written = Filter {
                modified: range.clone(),
                ..Filter::default()
            }
            .written(&[], rome);
            assert_eq!(written, text);
            assert_eq!(
                parse_search(text, NOW, rome).filter.modified,
                range,
                "{text}"
            );
        }
    }

    #[test]
    fn a_day_whose_midnight_is_skipped_starts_at_the_change() {
        assert_eq!(day_start(NOV_24_2026, skips_midnight), SKIPPED_AT);
        assert_eq!(local_day(SKIPPED_AT - 1, skips_midnight), NOV_24_2026 - 1);
        assert_eq!(local_day(SKIPPED_AT, skips_midnight), NOV_24_2026);
        assert_eq!(
            day_start(NOV_24_2026 + 1, skips_midnight),
            (NOV_24_2026 + 1) * i64::from(DAY) + 3 * HOUR
        );
    }

    #[test]
    fn utc_days_are_whole_multiples_of_a_day() {
        assert_eq!(day_start(NOV_24_2026, utc), NOV_24_2026 * i64::from(DAY));
        assert_eq!(local_day(-1, utc), -1, "before 1970");
    }

    #[test]
    fn each_moment_takes_its_own_offset_even_on_the_day_it_changes() {
        let days = LocalDays::new(rome);
        let day = MAR_29_2026 as u32 * DAY;
        // 28 March 23:30 UTC is 00:30 on the 29th in winter time.
        assert_eq!(days.day(day - 1800), MAR_29_2026 as i32);
        // 29 March 00:30 UTC, before the change: 01:30 on the 29th.
        assert_eq!(days.day(day + 1800), MAR_29_2026 as i32);
        // 29 March 22:30 UTC, after it: 00:30 on the 30th.
        assert_eq!(days.day(day + 81_000), MAR_29_2026 as i32 + 1);
        for moment in [day - 1800, day + 1800, day + 81_000] {
            assert_eq!(
                i64::from(days.day(moment)),
                local_day(i64::from(moment), rome),
                "the cache gives the rule's day"
            );
        }
    }
}
