//! Moments as the interface writes them (`docs/screens.md` § 4.1, Dates): when a drive was scanned, as the status bar
//! says it (§ 2.2 «Ready»: «scanned today at 21:14», another day «scanned on 2026-11-12 at 21:14»), and a file's dates
//! in the tables' Modified and Created columns (`crate::table_cells::date_cell`): a moment's local day, minute and
//! second, and whether two moments fall on the same local day. Pure arithmetic on Unix seconds and the local offset
//! (`diskdome_platform::clock`); the words are Slint's (`ScanLook.scanned`).

use std::time::{SystemTime, UNIX_EPOCH};

const SECONDS_PER_MINUTE: i64 = 60;
const MINUTES_PER_HOUR: i64 = 60;
const SECONDS_PER_DAY: i64 = 86_400;

/// A moment as the local calendar and clock read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    pub year: i64,
    pub month: i64,
    pub day: i64,
    pub hour: i64,
    pub minute: i64,
    pub second: i64,
}

impl LocalTime {
    /// § 4.1 writes dates in the OS short format, ISO when it cannot be read; the OS format is not read yet, so ISO:
    /// «2026-11-12».
    pub fn date_text(&self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// 24-hour time (§ 4.1): «21:14».
    pub fn time_text(&self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }

    /// A table's date (§ 4.1): the day and the minute, «2026-11-12 21:14».
    pub fn date_time_text(&self) -> String {
        format!("{} {}", self.date_text(), self.time_text())
    }

    /// A table date's tooltip: down to the second, «2026-11-12 21:14:05».
    pub fn exact_text(&self) -> String {
        format!("{}:{:02}", self.date_time_text(), self.second)
    }

    pub fn same_day(&self, other: &LocalTime) -> bool {
        (self.year, self.month, self.day) == (other.year, other.month, other.day)
    }
}

/// Now, in Unix seconds; 0 if the clock is set before 1970.
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| i64::try_from(since.as_secs()).unwrap_or(0))
}

/// The local day, minute and second of `unix` seconds, `offset` seconds east of UTC.
pub fn local_time(unix: i64, offset: i32) -> LocalTime {
    let local = unix + i64::from(offset);
    let days = local.div_euclid(SECONDS_PER_DAY);
    let seconds = local.rem_euclid(SECONDS_PER_DAY);
    let minutes = seconds / SECONDS_PER_MINUTE;
    let (year, month, day) = civil_from_days(days);
    LocalTime {
        year,
        month,
        day,
        hour: minutes / MINUTES_PER_HOUR,
        minute: minutes % MINUTES_PER_HOUR,
        second: seconds % SECONDS_PER_MINUTE,
    }
}

/// The proleptic Gregorian date of `days` since 1970-01-01: Howard Hinnant's `civil_from_days`
/// (https://howardhinnant.github.io/date_algorithms.html), whose numbers are the algorithm's own: days from
/// 0000-03-01 to 1970-01-01, the days of a 400-year era, and the month lengths counted from March.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    const EPOCH_SHIFT: i64 = 719_468;
    const DAYS_PER_ERA: i64 = 146_097;
    const YEARS_PER_ERA: i64 = 400;
    let z = days + EPOCH_SHIFT;
    let era = z.div_euclid(DAYS_PER_ERA);
    let day_of_era = z.rem_euclid(DAYS_PER_ERA);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let march_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * march_month + 2) / 5 + 1;
    let month = if march_month < 10 {
        march_month + 3
    } else {
        march_month - 9
    };
    let year = year_of_era + era * YEARS_PER_ERA + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::{LocalTime, local_time};

    /// 2026-11-12 00:00 UTC and 21:14 that day.
    const NOV_12: i64 = 1_794_441_600;
    const AT_21_14: i64 = NOV_12 + 21 * 3600 + 14 * 60;
    /// Rome in winter, New York in winter.
    const ROME: i32 = 3600;
    const NEW_YORK: i32 = -5 * 3600;

    fn at(year: i64, month: i64, day: i64, hour: i64, minute: i64) -> LocalTime {
        LocalTime {
            year,
            month,
            day,
            hour,
            minute,
            second: 0,
        }
    }

    #[test]
    fn the_epoch_is_new_years_day_1970() {
        assert_eq!(local_time(0, 0), at(1970, 1, 1, 0, 0));
    }

    #[test]
    fn a_moment_reads_in_the_local_zone() {
        assert_eq!(local_time(AT_21_14, 0), at(2026, 11, 12, 21, 14));
        assert_eq!(local_time(AT_21_14, ROME), at(2026, 11, 12, 22, 14));
    }

    #[test]
    fn the_offset_can_cross_midnight_both_ways() {
        assert_eq!(
            local_time(NOV_12 + 23 * 3600 + 59 * 60, ROME),
            at(2026, 11, 13, 0, 59)
        );
        assert_eq!(local_time(NOV_12, NEW_YORK), at(2026, 11, 11, 19, 0));
    }

    #[test]
    fn a_leap_day_is_a_day() {
        // 2024-02-29 00:00 UTC.
        assert_eq!(local_time(1_709_164_800, 0), at(2024, 2, 29, 0, 0));
        assert_eq!(local_time(1_709_164_800 + 86_400, 0), at(2024, 3, 1, 0, 0));
    }

    #[test]
    fn dates_are_iso_and_times_24_hour() {
        let moment = at(2026, 3, 5, 9, 7);
        assert_eq!(moment.date_text(), "2026-03-05");
        assert_eq!(moment.time_text(), "09:07");
    }

    /// § 4.1: a table's date is the day and the minute, its tooltip down to the second.
    #[test]
    fn a_tables_date_has_the_minute_and_its_tooltip_the_second() {
        let moment = local_time(AT_21_14 + 5, ROME);
        assert_eq!(moment.second, 5);
        assert_eq!(moment.date_time_text(), "2026-11-12 22:14");
        assert_eq!(moment.exact_text(), "2026-11-12 22:14:05");
    }

    #[test]
    fn today_is_the_same_local_day() {
        let evening = local_time(AT_21_14, 0);
        assert!(evening.same_day(&local_time(NOV_12, 0)));
        assert!(!evening.same_day(&local_time(NOV_12 - 1, 0)));
    }
}
