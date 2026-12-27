//! The local clock: how far this PC's time zone is from UTC at a given moment, daylight saving of that moment included,
//! for the interface to say when a drive was scanned («scanned today at 21:14», `docs/screens.md` § 2.2) and to write
//! the tables' dates (§ 4.1). The day and time arithmetic itself is the interface's.

/// The local time zone's offset from UTC now, in seconds (east positive: +3600 in Rome in winter), daylight saving
/// included; 0 when the system cannot answer.
pub fn local_offset_seconds() -> i32 {
    use std::time::{SystemTime, UNIX_EPOCH};

    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|now| i64::try_from(now.as_secs()).ok())
        .map_or(0, offset_at)
}

/// The local time zone's offset from UTC at `unix` seconds, in seconds east, with the daylight saving rules of that
/// moment's year (a July file in Rome +7200 even read in January); 0 when Windows cannot answer. Reads the zone on
/// every call, so a zone changed while the app runs is followed; allocates nothing.
#[cfg(windows)]
pub fn offset_at(unix: i64) -> i32 {
    use windows_sys::Win32::System::Time::{
        DYNAMIC_TIME_ZONE_INFORMATION, GetDynamicTimeZoneInformation, TIME_ZONE_ID_INVALID,
    };

    let mut zone = DYNAMIC_TIME_ZONE_INFORMATION::default();
    // SAFETY: the pointer is to a local struct that outlives the call.
    if unsafe { GetDynamicTimeZoneInformation(&mut zone) } == TIME_ZONE_ID_INVALID {
        return 0;
    }
    offset_in(&zone, unix).unwrap_or(0)
}

/// The local time zone's offset from UTC at a moment: not read on this platform yet, so the offset now, which is UTC.
#[cfg(not(windows))]
pub fn offset_at(_unix: i64) -> i32 {
    0
}

/// `zone`'s offset at `unix` seconds: the moment as a UTC calendar time, turned into `zone`'s local time by Windows with
/// that year's rules (`SystemTimeToTzSpecificLocalTimeEx`; `FileTimeToLocalFileTime` would apply today's offset), and
/// the difference of the two.
#[cfg(windows)]
fn offset_in(
    zone: &windows_sys::Win32::System::Time::DYNAMIC_TIME_ZONE_INFORMATION,
    unix: i64,
) -> Option<i32> {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{
        FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTimeEx,
    };

    use crate::{FILETIME_STEPS_PER_SECOND as STEPS_PER_SECOND, UNIX_FROM_1601};

    let steps = u64::try_from(unix)
        .ok()?
        .checked_add(UNIX_FROM_1601)?
        .checked_mul(STEPS_PER_SECOND)?;
    let utc = FILETIME {
        dwLowDateTime: steps as u32,
        dwHighDateTime: (steps >> 32) as u32,
    };
    let (mut utc_parts, mut local_parts) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    let mut local = FILETIME::default();
    // SAFETY: every pointer is to a local value that outlives the calls.
    let converted = unsafe {
        FileTimeToSystemTime(&utc, &mut utc_parts) != 0
            && SystemTimeToTzSpecificLocalTimeEx(zone, &utc_parts, &mut local_parts) != 0
            && SystemTimeToFileTime(&local_parts, &mut local) != 0
    };
    if !converted {
        return None;
    }
    let local_steps = (u64::from(local.dwHighDateTime) << 32) | u64::from(local.dwLowDateTime);
    let seconds = (i128::from(local_steps) - i128::from(steps)) / i128::from(STEPS_PER_SECOND);
    i32::try_from(seconds).ok()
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

    #[cfg(windows)]
    mod windows {
        use windows_sys::Win32::System::Time::{
            DYNAMIC_TIME_ZONE_INFORMATION, EnumDynamicTimeZoneInformation,
            GetDynamicTimeZoneInformation, TIME_ZONE_ID_INVALID,
        };

        use super::super::{offset_at, offset_in};

        /// Central Europe's zone in Windows' time zone database, on every Windows.
        const ROME: &str = "W. Europe Standard Time";
        /// 2026-03-29, the day Central Europe moves to summer time at 01:00 UTC: 00:30 and 01:30 UTC.
        const BEFORE_SPRING: i64 = 1_774_744_200;
        const AFTER_SPRING: i64 = BEFORE_SPRING + 3600;
        /// 2026-01-15 and 2026-07-15, 12:00 UTC.
        const JANUARY: i64 = 1_768_478_400;
        const JULY: i64 = 1_784_116_800;
        const HOUR: i32 = 3600;

        /// The zone named `key` in Windows' database, if it has one.
        fn zone(key: &str) -> Option<DYNAMIC_TIME_ZONE_INFORMATION> {
            let wanted: Vec<u16> = key.encode_utf16().collect();
            (0..)
                .map_while(|index| {
                    let mut zone = DYNAMIC_TIME_ZONE_INFORMATION::default();
                    // SAFETY: the pointer is to a local struct that outlives the call.
                    let found = unsafe { EnumDynamicTimeZoneInformation(index, &mut zone) } == 0;
                    found.then_some(zone)
                })
                .find(|zone| {
                    let name = &zone.TimeZoneKeyName;
                    let len = name.iter().position(|&c| c == 0).unwrap_or(name.len());
                    name[..len] == wanted[..]
                })
        }

        /// § 4.1: a moment is written with the offset of its own side of a daylight saving change, in a zone the test
        /// picks.
        #[test]
        fn the_two_sides_of_a_dst_change_get_their_own_offsets() {
            let Some(rome) = zone(ROME) else {
                eprintln!("no {ROME} in this Windows' time zones: skipped");
                return;
            };
            assert_eq!(offset_in(&rome, BEFORE_SPRING), Some(HOUR), "winter time");
            assert_eq!(
                offset_in(&rome, AFTER_SPRING),
                Some(2 * HOUR),
                "summer time"
            );
            assert_eq!(offset_in(&rome, JANUARY), Some(HOUR));
            assert_eq!(offset_in(&rome, JULY), Some(2 * HOUR));
        }

        /// On this machine: a July and a January moment differ by the zone's daylight bias when it has daylight saving
        /// (skipped otherwise). Southern zones have their summer in January, so the difference is compared unsigned.
        #[test]
        fn july_and_january_differ_by_this_zones_daylight_bias() {
            let mut zone = DYNAMIC_TIME_ZONE_INFORMATION::default();
            // SAFETY: the pointer is to a local struct that outlives the call.
            let id = unsafe { GetDynamicTimeZoneInformation(&mut zone) };
            assert_ne!(id, TIME_ZONE_ID_INVALID);
            if zone.DaylightDate.wMonth == 0 || zone.DynamicDaylightTimeDisabled {
                eprintln!("this machine's zone has no daylight saving: skipped");
                return;
            }
            let bias_seconds = (zone.DaylightBias - zone.StandardBias).abs() * 60;
            let difference = (offset_at(JULY) - offset_at(JANUARY)).abs();
            assert_eq!(difference, bias_seconds);
        }
    }
}
