//! Figures as the tables show them and the cells made of them (`docs/screens.md` § 4.1,
//! `crates/dome-ui/ui/components/table/table.slint`): a size with three figures and its unit, a percentage with one
//! decimal, a count shortened when it is long, and what their tooltips say exactly
//! (`crates/dome-ui/ui/components/table/table.slint`: the bytes, the share). English separators and words until the
//! interface language reaches Rust.

use slint::{ModelRc, SharedString};

use crate::generated::{InkTone, TableCell};

const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
/// Sizes step by 1024 (labelled as File Explorer does); counts by 1000.
const SIZE_STEP: f64 = 1024.0;
const COUNT_STEP: f64 = 1000.0;
const COUNT_UNITS: [&str; 4] = ["", "K", "M", "B"];
/// A size or a count shows three significant figures (§ 4.1)...
const FIGURES: usize = 3;
/// ...so from here, where it rounds to 1000, it is shown in the next unit.
const NEXT_UNIT_FROM: f64 = 999.5;
/// From here a count is shortened to three figures (§ 4.1: «13,8 M»).
const SHORT_COUNT: u64 = 100_000;
/// A count groups its digits by this many.
const GROUP: usize = 3;
/// A percentage has one decimal: ten steps to the percent, a thousand to the whole.
const STEPS_PER_PERCENT: f64 = 10.0;
const STEPS_IN_WHOLE: f64 = 1000.0;
/// A share's tooltip gives its percentage to four decimals, cut, never rounded up to the whole
/// (`crates/dome-ui/ui/components/table/table.slint`).
const PERCENT: f64 = 100.0;
const EXACT_DECIMALS: i32 = 4;

/// A cell with a text and its tone; the other fields empty.
pub fn cell(text: String, tone: InkTone) -> TableCell {
    TableCell {
        text: SharedString::from(text),
        tone,
        tooltip: SharedString::default(),
        unit: SharedString::default(),
        share: 0.0,
        actions: ModelRc::default(),
    }
}

/// A size's cell (§ 4.1): the number, and its unit in a slot of its own; its tooltip gives the exact bytes
/// (`crates/dome-ui/ui/components/table/table.slint`).
pub fn size_cell(bytes: u64, tone: InkTone) -> TableCell {
    let text = size_text(bytes as f64);
    let (number, unit) = text.rsplit_once(' ').unwrap_or((text.as_str(), ""));
    TableCell {
        unit: SharedString::from(unit),
        tooltip: SharedString::from(bytes_text(bytes)),
        ..cell(number.to_owned(), tone)
    }
}

/// The digits of `value` (under `NEXT_UNIT_FROM`) with the decimals three significant figures leave, judged on the
/// value as rounded: 9.996 is «10.0», not «10.00».
fn three_figures(value: f64) -> String {
    (0..FIGURES)
        .rev()
        .map(|decimals| format!("{value:.decimals$}"))
        // The figures and the decimal point.
        .find(|text| text.len() <= FIGURES + 1)
        .unwrap_or_else(|| format!("{value:.0}"))
}

/// The unit `bytes` is shown in (its place in `UNITS`), and the value in it.
fn in_unit(bytes: f64) -> (f64, usize) {
    let mut value = bytes;
    let mut unit = 0;
    while value >= NEXT_UNIT_FROM && unit + 1 < UNITS.len() {
        value /= SIZE_STEP;
        unit += 1;
    }
    (value, unit)
}

/// Three significant figures, binary steps labelled as File Explorer does (§ 4.1).
pub fn size_text(bytes: f64) -> String {
    let (value, unit) = in_unit(bytes);
    if unit == 0 {
        return format!("{value:.0} {}", UNITS[unit]);
    }
    format!("{} {}", three_figures(value), UNITS[unit])
}

/// A part of a whole as «1.20 of 4.20 GB» writes them (§ 5.29): the whole as `size_text`, the part as a bare number in
/// the whole's unit with as many decimals, so the two read together.
pub fn size_of_text(part: f64, whole: f64) -> (String, String) {
    let whole_text = size_text(whole);
    let (whole_value, unit) = in_unit(whole);
    let decimals = if unit == 0 {
        0
    } else {
        three_figures(whole_value)
            .split_once('.')
            .map_or(0, |(_, decimals)| decimals.len())
    };
    let part_value = part / SIZE_STEP.powi(i32::try_from(unit).unwrap_or(0));
    (format!("{part_value:.decimals$}"), whole_text)
}

/// The digits of `value` grouped by thousands: «1,234,567».
fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let first = digits.len() % GROUP;
    let mut out = String::with_capacity(digits.len() + digits.len() / GROUP);
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && at % GROUP == first {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// A size's exact bytes, as its tooltip says them (`crates/dome-ui/ui/components/table/table.slint`): «1,234,567,890
/// bytes».
pub fn bytes_text(bytes: u64) -> String {
    if bytes == 1 {
        return "1 byte".to_owned();
    }
    format!("{} bytes", grouped(bytes))
}

/// A count: its digits grouped by thousands, or from 100 000 on three figures with a letter (`13.8 M`), as the narrow
/// side panel and the status bar show it (§ 4.1).
pub fn count_text(count: u64) -> String {
    if count < SHORT_COUNT {
        return grouped(count);
    }
    let mut value = count as f64;
    let mut unit = 0;
    // 999 999 is «1.00 M», not «1000 K».
    while value >= NEXT_UNIT_FROM && unit + 1 < COUNT_UNITS.len() {
        value /= COUNT_STEP;
        unit += 1;
    }
    format!("{} {}", three_figures(value), COUNT_UNITS[unit])
}

/// `part` of `whole` as § 4.1 writes a percentage: one decimal, «<0.1%» for a share that is not zero but rounds to
/// it, «100%» only for the whole, never «100.0%» for less.
pub fn percent_text(part: u64, whole: u64) -> String {
    if whole == 0 || part == 0 {
        return "0.0%".to_owned();
    }
    if part >= whole {
        return "100%".to_owned();
    }
    let steps = (part as f64 * STEPS_IN_WHOLE / whole as f64).round();
    if steps < 1.0 {
        return "<0.1%".to_owned();
    }
    format!(
        "{:.1}%",
        steps.min(STEPS_IN_WHOLE - 1.0) / STEPS_PER_PERCENT
    )
}

/// `part` of `whole` as a share's tooltip gives it (`crates/dome-ui/ui/components/table/table.slint`): to four
/// decimals, cut and not rounded, so less than the whole never reads «100%» and a share that is not zero never reads
/// «0%» («<0.0001%»).
pub fn exact_percent_text(part: u64, whole: u64) -> String {
    if whole == 0 || part == 0 {
        return "0%".to_owned();
    }
    if part >= whole {
        return "100%".to_owned();
    }
    let scale = 10f64.powi(EXACT_DECIMALS);
    let steps = (part as f64 * PERCENT / whole as f64 * scale).floor();
    if steps < 1.0 {
        return format!("<{}%", 1.0 / scale);
    }
    let text = format!("{:.*}", EXACT_DECIMALS as usize, steps / scale);
    format!("{}%", text.trim_end_matches('0').trim_end_matches('.'))
}

#[cfg(test)]
mod tests {
    use super::{
        bytes_text, count_text, exact_percent_text, percent_text, size_cell, size_of_text,
        size_text,
    };
    use crate::generated::InkTone;

    /// § 5.29: «1.2 of 4.2 GB», the part in the whole's unit with the whole's decimals.
    #[test]
    fn a_part_is_written_in_its_wholes_unit() {
        const GIB: f64 = (1u64 << 30) as f64;
        assert_eq!(
            size_of_text(1.2 * GIB, 4.2 * GIB),
            ("1.20".into(), "4.20 GB".into())
        );
        assert_eq!(
            size_of_text(0.6 * GIB, 123.0 * GIB),
            ("1".into(), "123 GB".into())
        );
        assert_eq!(size_of_text(300.0, 900.0), ("300".into(), "900 B".into()));
        assert_eq!(
            size_of_text(0.0, 12.3 * GIB),
            ("0.0".into(), "12.3 GB".into())
        );
    }

    #[test]
    fn sizes_keep_three_figures() {
        assert_eq!(size_text(0.0), "0 B");
        assert_eq!(size_text(512.0), "512 B");
        assert_eq!(size_text(1260.0), "1.23 KB");
        assert_eq!(size_text(2.0e12), "1.82 TB");
    }

    /// § 4.1: a value is rounded to three figures before its decimals and its unit are chosen, so no boundary shows
    /// four («10.00 KB», «1000 KB»). Units step by 1024, so 1000 of one unit is 0.98 of the next.
    #[test]
    fn sizes_keep_three_figures_at_every_boundary() {
        assert_eq!(size_text(999.0), "999 B");
        assert_eq!(size_text(999.6), "0.98 KB", "rounds to 1000 B");
        assert_eq!(size_text(1023.0), "1.00 KB", "0.999 KB");
        assert_eq!(size_text(10_230.0), "9.99 KB");
        assert_eq!(size_text(10_236.0), "10.0 KB", "9.996 KB");
        assert_eq!(size_text(102_349.0), "100 KB", "99.95 KB");
        assert_eq!(size_text(1_023_000.0), "999 KB");
        assert_eq!(size_text(1_023_900.0), "0.98 MB", "999.9 KB");
        assert_eq!(size_text(1_048_064.0), "1.00 MB", "1023.5 KB");
    }

    #[test]
    fn counts_keep_three_figures_at_every_boundary() {
        assert_eq!(count_text(100_000), "100 K");
        assert_eq!(count_text(999_499), "999 K");
        assert_eq!(count_text(9_994_000), "9.99 M");
        assert_eq!(count_text(9_996_000), "10.0 M");
        assert_eq!(count_text(99_960_000), "100 M");
        assert_eq!(count_text(999_600_000), "1.00 B");
    }

    #[test]
    fn counts_group_their_digits_and_long_ones_shorten() {
        assert_eq!(count_text(0), "0");
        assert_eq!(count_text(999), "999");
        assert_eq!(count_text(1_000), "1,000");
        assert_eq!(count_text(99_999), "99,999");
        assert_eq!(count_text(123_456), "123 K");
        assert_eq!(count_text(999_999), "1.00 M");
        assert_eq!(count_text(13_817_523), "13.8 M");
        assert_eq!(count_text(4_100_000), "4.10 M");
    }

    #[test]
    fn percentages_have_one_decimal_and_two_special_cases() {
        assert_eq!(percent_text(427, 1000), "42.7%");
        assert_eq!(percent_text(0, 1000), "0.0%");
        assert_eq!(percent_text(1, 10_000), "<0.1%");
        assert_eq!(percent_text(1, 1000), "0.1%");
        assert_eq!(percent_text(1000, 1000), "100%");
        assert_eq!(
            percent_text(9996, 10_000),
            "99.9%",
            "less than the whole is never 100"
        );
    }

    #[test]
    fn a_size_says_its_exact_bytes() {
        assert_eq!(bytes_text(0), "0 bytes");
        assert_eq!(bytes_text(1), "1 byte");
        assert_eq!(bytes_text(999), "999 bytes");
        assert_eq!(bytes_text(1_234_567_890), "1,234,567,890 bytes");
        let cell = size_cell(1_234_567_890, InkTone::Normal);
        assert_eq!((cell.text.as_str(), cell.unit.as_str()), ("1.15", "GB"));
        assert_eq!(
            cell.tooltip, "1,234,567,890 bytes",
            "the size cell's tooltip"
        );
    }

    #[test]
    fn an_exact_share_is_cut_never_rounded_to_its_ends() {
        assert_eq!(exact_percent_text(427_183, 1_000_000), "42.7183%");
        assert_eq!(exact_percent_text(1, 3), "33.3333%");
        assert_eq!(exact_percent_text(1, 2), "50%");
        assert_eq!(exact_percent_text(0, 10), "0%");
        assert_eq!(exact_percent_text(10, 10), "100%");
        assert_eq!(
            exact_percent_text(999_999_999, 1_000_000_000),
            "99.9999%",
            "never 100 for less"
        );
        assert_eq!(
            exact_percent_text(1, 100_000_000),
            "<0.0001%",
            "never 0 for some"
        );
    }
}
