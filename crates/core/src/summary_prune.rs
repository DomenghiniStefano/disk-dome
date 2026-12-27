//! Which of a volume's saved scan summaries go (`docs/screens.md` § 4.8): the last [`KEPT_LAST`] stay, and of the
//! older ones the newest of each calendar month. Times only; the files are the caller's to delete
//! (`diskdome_platform::summaries`).

use crate::civil_from_days;

/// How many of the newest summaries are all kept.
pub const KEPT_LAST: usize = 30;
const SECONDS_PER_DAY: u64 = 86_400;

/// Of the summaries scanned at `times` (Unix seconds, any order), the times of the ones to delete, newest first. Months
/// are UTC's, so the choice does not move with the PC's time zone. A time given twice counts once.
pub fn to_prune(times: &[u64]) -> Vec<u64> {
    let mut newest_first = times.to_vec();
    newest_first.sort_unstable_by(|a, b| b.cmp(a));
    newest_first.dedup();
    let mut older = newest_first.split_off(newest_first.len().min(KEPT_LAST));
    let mut month_kept = None;
    // In order, newest first: the first of each month stays.
    older.retain(|&time| {
        let (year, month, _) = civil_from_days((time / SECONDS_PER_DAY) as i64);
        month_kept.replace((year, month)) == Some((year, month))
    });
    older
}

#[cfg(test)]
mod tests {
    use super::{KEPT_LAST, SECONDS_PER_DAY, to_prune};

    /// 2025-01-01 00:00 UTC.
    const JAN_2025: u64 = 1_735_689_600;

    fn day(n: u64) -> u64 {
        JAN_2025 + n * SECONDS_PER_DAY
    }

    #[test]
    fn the_last_thirty_stay_and_then_one_a_month() {
        // 100 summaries, one every 4 days: January 2025 to 1 February 2026, 14 months.
        let times: Vec<u64> = (0..100).map(|i| day(i * 4)).collect();
        let pruned = to_prune(&times);
        let kept: Vec<u64> = times
            .into_iter()
            .filter(|time| !pruned.contains(time))
            .collect();
        // The newest of January to September 2025 and, of October, the newest older than the last thirty; then the
        // last thirty, 8 October 2025 on.
        let monthly = [28, 56, 88, 116, 148, 180, 208, 240, 272, 276];
        let last = (70..100).map(|i| i * 4);
        let expected: Vec<u64> = monthly.into_iter().chain(last).map(day).collect();
        assert_eq!(kept, expected);
    }

    #[test]
    fn the_same_month_of_two_years_is_two_months() {
        // Thirty recent ones, then 1 January 2025 and 1 January 2026.
        let mut times: Vec<u64> = (0..KEPT_LAST as u64).map(|i| day(500 + i)).collect();
        times.extend([day(0), day(365)]);
        assert_eq!(to_prune(&times), Vec::<u64>::new());
    }

    #[test]
    fn an_equal_time_counts_once_and_is_never_both_kept_and_deleted() {
        // Thirty-two in one month, each given twice: the two oldest are past the last thirty, the newer of them stays.
        let times: Vec<u64> = (0..32).flat_map(|i| [day(0) + i, day(0) + i]).collect();
        assert_eq!(to_prune(&times), [day(0)]);
    }
}
