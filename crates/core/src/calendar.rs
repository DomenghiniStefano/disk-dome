//! The calendar date of a count of days since 1970-01-01, UTC or local as the caller counted them, and back: Howard
//! Hinnant's `civil_from_days` and `days_from_civil` (https://howardhinnant.github.io/date_algorithms.html), whose
//! numbers are the algorithms' own: days from 0000-03-01 to 1970-01-01, the days of a 400-year era, and the month
//! lengths counted from March. Also the day's length and the rough month and year that ages count in.

/// Seconds in a day: the age buckets and the written filters count whole days.
pub const DAY: u32 = 86_400;
/// An age's month: `age:3m`, the age buckets and Clean-up count a month as 30 days.
pub(crate) const MONTH_DAYS: u32 = 30;
/// An age's year: 365 days, as a month is 30.
pub(crate) const YEAR_DAYS: u32 = 365;

const EPOCH_SHIFT: i64 = 719_468;
const DAYS_PER_ERA: i64 = 146_097;
const YEARS_PER_ERA: i64 = 400;

/// The proleptic Gregorian date (year, month, day) of `days` since 1970-01-01.
pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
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

/// Days since 1970-01-01 of the proleptic Gregorian date `year`-`month`-`day`, the inverse of [`civil_from_days`].
pub(crate) fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(YEARS_PER_ERA);
    let year_of_era = y - era * YEARS_PER_ERA;
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * DAYS_PER_ERA + day_of_era - EPOCH_SHIFT
}

/// The first day (since 1970-01-01) of the month after `month` of `year`.
pub(crate) fn next_month(year: i64, month: i64) -> i64 {
    if month == 12 {
        days_from_civil(year + 1, 1, 1)
    } else {
        days_from_civil(year, month + 1, 1)
    }
}
