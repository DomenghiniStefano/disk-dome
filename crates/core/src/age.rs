//! The six age buckets of a file's last-modified date (`docs/slint.md` › Data: age; `docs/screens.md` § 4.5 Colours: Age
//! and Timeline): 7 days, 1 month, 6 months, 1 year, 3 years, older. Written once for the map's colours and the views'
//! totals.

use crate::filter_parse::DAY;

/// How many buckets, the newest first.
pub const AGES: usize = 6;

/// Where each bucket but the last ends, in days back from now: a month counts 30 days and a year 365, as `age:` counts
/// them, so a bucket and its filter agree.
pub const AGE_EDGES_DAYS: [u32; AGES - 1] = [7, 30, 180, 365, 1095];

/// The bucket of a file modified at `mtime`, seen at `now` (both Unix seconds), the newest 0: a date exactly on an edge
/// goes in the newer bucket, a date after `now` in the newest.
pub fn age_bucket(mtime: u32, now: u32) -> usize {
    let age = now.saturating_sub(mtime);
    AGE_EDGES_DAYS.partition_point(|&days| days.saturating_mul(DAY) < age)
}

#[cfg(test)]
mod tests {
    use super::{AGE_EDGES_DAYS, age_bucket};
    use crate::filter_parse::DAY;

    /// 2026-12-27 00:00 UTC.
    const NOW: u32 = 1_798_329_600;

    #[test]
    fn an_edge_goes_in_the_newer_bucket() {
        for (k, &days) in AGE_EDGES_DAYS.iter().enumerate() {
            let edge = NOW - days * DAY;
            assert_eq!(age_bucket(edge, NOW), k, "{days} days exactly");
            assert_eq!(
                age_bucket(edge - 1, NOW),
                k + 1,
                "a second past {days} days"
            );
        }
    }

    #[test]
    fn now_and_the_future_are_the_newest() {
        assert_eq!(age_bucket(NOW, NOW), 0);
        assert_eq!(age_bucket(NOW + 10 * DAY, NOW), 0);
        assert_eq!(age_bucket(0, NOW), 5, "the oldest date");
    }
}
