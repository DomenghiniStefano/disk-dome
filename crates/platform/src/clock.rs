//! The local clock: how far this PC's time zone is from UTC now, for the interface to say when a drive was scanned
//! («scanned today at 21:14», `docs/screens.md` § 2.2). The day and time arithmetic itself is the interface's.

/// The local time zone's offset from UTC now, in seconds (east positive: +3600 in Rome in winter), daylight saving
/// included; 0 when Windows cannot answer.
#[cfg(windows)]
pub fn local_offset_seconds() -> i32 {
    use std::time::{SystemTime, UNIX_EPOCH};
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::Storage::FileSystem::FileTimeToLocalFileTime;

    /// A FILETIME counts 100 ns steps since 1601-01-01; Unix seconds start 11,644,473,600 s later.
    const STEPS_PER_SECOND: u64 = 10_000_000;
    const UNIX_FROM_1601: u64 = 11_644_473_600;

    let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) else {
        return 0;
    };
    let steps = (now.as_secs() + UNIX_FROM_1601) * STEPS_PER_SECOND;
    let utc = FILETIME {
        dwLowDateTime: steps as u32,
        dwHighDateTime: (steps >> 32) as u32,
    };
    let mut local = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    // SAFETY: both pointers are to local FILETIMEs that outlive the call.
    if unsafe { FileTimeToLocalFileTime(&utc, &mut local) } == 0 {
        return 0;
    }
    let local_steps = (u64::from(local.dwHighDateTime) << 32) | u64::from(local.dwLowDateTime);
    let seconds = (i128::from(local_steps) - i128::from(steps)) / i128::from(STEPS_PER_SECOND);
    i32::try_from(seconds).unwrap_or(0)
}

/// The local time zone's offset from UTC: not read on this platform yet, so UTC.
#[cfg(not(windows))]
pub fn local_offset_seconds() -> i32 {
    0
}

#[cfg(test)]
mod tests {
    /// Real time zones run from UTC−12 to UTC+14.
    const WIDEST: i32 = 14 * 3600;

    #[test]
    fn the_offset_is_a_real_time_zones() {
        let offset = super::local_offset_seconds();
        assert!(offset.abs() <= WIDEST, "{offset} s");
        assert_eq!(offset % 60, 0, "time zones are whole minutes");
    }
}
