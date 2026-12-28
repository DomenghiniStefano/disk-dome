//! The Timeline's numbers from the file dates (`docs/screens.md` § 4.5 Timeline: Modified in the last 7 days, When the
//! space arrived; § 4.7 Calendar) and the six age buckets' totals (Colours: Age, `crate::age`): the bytes of the files
//! by local day and month of their last modification, in one pass.

use crate::views::Scope;
use crate::{AGES, FilteredTotals, Totals, Tree, age_bucket, civil_from_days};

/// Modified in the last 7 days: one bar per day.
pub const LAST_DAYS: usize = 7;
/// When the space arrived: the last 24 months and, before them, one bar «earlier».
pub const MONTHS: usize = 25;
/// The calendar's 53 weeks of 7 days.
pub const CALENDAR_DAYS: usize = 53 * 7;

/// Logical bytes of the files by their last modification. A file without a date (`mtime` 0) is in none; a date after
/// `now` counts as now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DateBuckets {
    /// The last seven local days, the oldest first, today last.
    pub last_days: [u64; LAST_DAYS],
    /// Local months: «earlier» first, then the last 24 months, the current one last.
    pub months: [u64; MONTHS],
    /// The last [`CALENDAR_DAYS`] local days, the oldest first, today last.
    pub calendar: Vec<u64>,
    /// The six age buckets of `crate::age`, the newest first.
    pub ages: [Totals; AGES],
}

/// The date buckets of the files below `root` that pass `filtered`, seen at `now` (Unix seconds). `local_day` gives the
/// local day of a moment (days since 1970-01-01), with the daylight saving of that moment: a file modified at 00:30 in
/// July belongs to that day even when read in January. It is called once per file, so it must be cheap.
pub fn dates(
    tree: &Tree,
    root: u32,
    filtered: Option<&FilteredTotals>,
    now: u32,
    local_day: &dyn Fn(u32) -> i32,
) -> DateBuckets {
    let today = local_day(now);
    let month_starts = month_starts(today);
    let cluster = u64::from(tree.cluster_size);
    let mut out = DateBuckets {
        last_days: [0; LAST_DAYS],
        months: [0; MONTHS],
        calendar: vec![0; CALENDAR_DAYS],
        ages: [Totals::default(); AGES],
    };
    Scope::new(tree, root, filtered).files(|i| {
        let mtime = tree.mtime[i];
        if mtime == 0 {
            return;
        }
        let size = tree.size[i];
        let day = local_day(mtime).min(today);
        let ago = (today - day) as usize;
        if let Some(slot) = LAST_DAYS.checked_sub(ago + 1) {
            out.last_days[slot] += size;
        }
        if let Some(slot) = CALENDAR_DAYS.checked_sub(ago + 1) {
            out.calendar[slot] += size;
        }
        out.months[month_starts.partition_point(|&start| start <= day)] += size;
        out.ages[age_bucket(mtime, now)].add(size, u64::from(tree.alloc[i]) * cluster);
    });
    out
}

/// The first day of each of the last 24 months, the oldest first, the current month's last: a file's month is then
/// found by comparing day numbers, with no calendar arithmetic per file. Public for the bars' months and their filters
/// (the interface's Timeline, `crates/ui/src/timeline.rs`): `DateBuckets::months[k]` starts on the `k - 1`th.
pub fn month_starts(today: i32) -> [i32; MONTHS - 1] {
    let mut starts = [0; MONTHS - 1];
    let mut start = first_of_month(today);
    for slot in starts.iter_mut().rev() {
        *slot = start;
        start = first_of_month(start - 1);
    }
    starts
}

fn first_of_month(day: i32) -> i32 {
    let (_, _, day_of_month) = civil_from_days(i64::from(day));
    day - (day_of_month as i32 - 1)
}

#[cfg(test)]
mod tests {
    use super::{CALENDAR_DAYS, dates};
    use crate::Tree;
    use crate::testing::add;

    const DAY: u32 = 86_400;
    /// Day numbers since 1970-01-01, from `date -u -d <day> +%s` / 86 400.
    const DEC_28_2026: u32 = 20_815;
    const JAN_1_2025: u32 = 20_089;
    const MAR_29_2026: u32 = 20_541;

    fn utc_day(t: u32) -> i32 {
        (t / DAY) as i32
    }

    /// A file of `size` bytes modified at `mtime`, under `root`.
    fn file(t: &mut Tree, root: u32, size: u64, mtime: u32) {
        let i = add(t, "f.dat", root, size, false);
        t.mtime[i as usize] = mtime;
    }

    #[test]
    fn files_fall_in_their_day_month_and_age() {
        let mut t = Tree {
            cluster_size: 1,
            ..Tree::default()
        };
        let root = add(&mut t, ".", 0, 0, true);
        let noon = |day: u32| day * DAY + DAY / 2;
        file(&mut t, root, 10, noon(DEC_28_2026)); // today
        file(&mut t, root, 20, noon(DEC_28_2026 - 6)); // the oldest of the seven days
        file(&mut t, root, 40, noon(DEC_28_2026 - 7)); // just before them
        file(&mut t, root, 100, noon(DEC_28_2026 - 28)); // 30 November
        file(&mut t, root, 1000, noon(JAN_1_2025)); // the oldest of the 24 months
        file(&mut t, root, 2000, noon(JAN_1_2025 - 1)); // earlier
        file(&mut t, root, 5, 0); // no date
        file(&mut t, root, 7, noon(DEC_28_2026 + 3)); // ahead of the clock
        let folder = add(&mut t, "d", root, 0, true);
        t.mtime[folder as usize] = noon(DEC_28_2026);
        t.finish(root);

        let b = dates(&t, root, None, noon(DEC_28_2026), &utc_day);
        assert_eq!(b.last_days, [20, 0, 0, 0, 0, 0, 17]);
        assert_eq!(b.calendar.len(), CALENDAR_DAYS);
        let last = CALENDAR_DAYS - 1;
        assert_eq!(
            (b.calendar[last], b.calendar[last - 6], b.calendar[last - 7]),
            (17, 20, 40)
        );
        assert_eq!(b.calendar[last - 28], 100);
        assert_eq!(b.calendar.iter().sum::<u64>(), 177, "a year back only");
        assert_eq!(b.months[24], 77, "December 2026");
        assert_eq!(b.months[23], 100, "November");
        assert_eq!(b.months[1], 1000, "January 2025");
        assert_eq!(b.months[0], 2000, "earlier");
        assert_eq!(b.months.iter().sum::<u64>(), 3177, "every dated file once");
        let ages: Vec<(u64, u64)> = b.ages.iter().map(|a| (a.files, a.size)).collect();
        assert_eq!(
            ages,
            [(4, 77), (1, 100), (0, 0), (0, 0), (2, 3000), (0, 0)],
            "a week exactly is still the newest bucket"
        );
    }

    #[test]
    fn days_follow_the_local_offset_of_each_moment() {
        // Rome: +1 h in winter, +2 h from 29 March 2026, 01:00 UTC.
        let summer = MAR_29_2026 * DAY + 3600;
        let rome = move |t: u32| {
            let offset = if t >= summer { 7200 } else { 3600 };
            ((i64::from(t) + offset).div_euclid(i64::from(DAY))) as i32
        };
        let mut t = Tree::default();
        let root = add(&mut t, ".", 0, 0, true);
        // 29 March 22:30 UTC is 00:30 on the 30th in Rome's summer time (23:30 on the 29th with the winter offset).
        file(&mut t, root, 1, MAR_29_2026 * DAY + 81_000);
        // 28 March 23:30 UTC is 00:30 on the 29th in Rome's winter time.
        file(&mut t, root, 2, MAR_29_2026 * DAY - 1800);
        t.finish(root);
        let now = (MAR_29_2026 + 1) * DAY + DAY / 2;
        let b = dates(&t, root, None, now, &rome);
        assert_eq!(b.last_days[6], 1, "today, 30 March");
        assert_eq!(b.last_days[5], 2, "29 March");
        let utc = dates(&t, root, None, now, &utc_day);
        assert_eq!(
            (utc.last_days[5], utc.last_days[4]),
            (1, 2),
            "the closure decides"
        );
    }
}
