//! Windows' FILETIME, 100 ns steps since 1601-01-01, to and from Unix time.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub(crate) const STEPS_PER_SECOND: u64 = 10_000_000;
/// Unix seconds start 11,644,473,600 s after 1601-01-01.
pub(crate) const UNIX_FROM_1601: u64 = 11_644_473_600;
const NANOS_PER_STEP: u64 = 100;

/// `filetime` as the model's Unix seconds: 0 before 1970, `u32::MAX` past 2106.
pub(crate) fn to_unix_secs(filetime: i64) -> u32 {
    let secs =
        (u64::try_from(filetime).unwrap_or(0) / STEPS_PER_SECOND).saturating_sub(UNIX_FROM_1601);
    u32::try_from(secs).unwrap_or(u32::MAX)
}

/// `filetime` as a time; `None` before 1970.
pub(crate) fn to_system_time(filetime: i64) -> Option<SystemTime> {
    let steps = u64::try_from(filetime).ok()?;
    let seconds = (steps / STEPS_PER_SECOND).checked_sub(UNIX_FROM_1601)?;
    let nanos = (steps % STEPS_PER_SECOND) * NANOS_PER_STEP;
    UNIX_EPOCH.checked_add(Duration::new(seconds, nanos as u32))
}

/// `unix` seconds as a FILETIME; `None` before 1970 or past what a FILETIME holds.
pub(crate) fn from_unix(unix: i64) -> Option<u64> {
    u64::try_from(unix)
        .ok()?
        .checked_add(UNIX_FROM_1601)?
        .checked_mul(STEPS_PER_SECOND)
}

/// Now, as a FILETIME.
pub(crate) fn now() -> u64 {
    let since_1970 = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    (since_1970.as_secs() + UNIX_FROM_1601) * STEPS_PER_SECOND
        + u64::from(since_1970.subsec_nanos()) / NANOS_PER_STEP
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, UNIX_EPOCH};

    use super::{STEPS_PER_SECOND, UNIX_FROM_1601, from_unix, now, to_system_time, to_unix_secs};

    /// 2001-09-09 01:46:40 UTC.
    const BILLION: u64 = 1_000_000_000;
    /// The same moment as a FILETIME, with 0.5 s more.
    const BILLION_FT: i64 =
        ((BILLION + UNIX_FROM_1601) * STEPS_PER_SECOND + STEPS_PER_SECOND / 2) as i64;

    #[test]
    fn a_filetime_reads_as_its_unix_second() {
        assert_eq!(to_unix_secs(BILLION_FT), BILLION as u32);
        assert_eq!(to_unix_secs(0), 0, "before 1970");
        assert_eq!(to_unix_secs(-1), 0, "a negative FILETIME");
        assert_eq!(to_unix_secs(i64::MAX), u32::MAX, "past 2106");
    }

    #[test]
    fn a_filetime_reads_as_its_time_to_the_step() {
        let half = Duration::from_millis(500);
        assert_eq!(
            to_system_time(BILLION_FT),
            Some(UNIX_EPOCH + Duration::from_secs(BILLION) + half)
        );
        assert_eq!(to_system_time(0), None, "before 1970");
    }

    #[test]
    fn unix_seconds_turn_into_a_filetime() {
        assert_eq!(
            from_unix(BILLION as i64),
            Some((BILLION + UNIX_FROM_1601) * STEPS_PER_SECOND)
        );
        assert_eq!(from_unix(-1), None);
        assert_eq!(from_unix(i64::MAX), None, "too large for a FILETIME");
    }

    #[test]
    fn now_is_after_the_unix_epoch() {
        assert!(now() > UNIX_FROM_1601 * STEPS_PER_SECOND);
    }
}
