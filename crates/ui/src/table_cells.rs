//! Figures as the tables show them and the cells made of them (`docs/screens.md` § 4.1,
//! `crates/dome-ui/ui/components/table/table.slint`): a size with three figures and its unit, a percentage with one
//! decimal, a count shortened when it is long, a date, a missing value, and what their tooltips say exactly (the bytes,
//! the share, the second). Written with the interface language's separators (`follow_language`) and in the units chosen
//! (`set_units`); the words («bytes», the units) stay English.

use std::cell::Cell;

use diskdome_platform::clock::offset_at;
use slint::{Color, ComponentHandle, Global, ModelRc, SharedString};

use crate::generated::{InkTone, NumberTexts, TableCell, TableEntryKind, TableRow, TableRowState};
use crate::scan_time::{LocalTime, local_time};

/// A value the entry does not have (§ 4.1, Missing values: a file's file count, a date the file system does not have, a
/// link's size), drawn in `ink-faint`.
pub const MISSING: &str = "—";

/// The units a size is written in, as File Explorer labels them (binary or decimal steps)...
pub const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
/// ...and binary steps with their honest labels.
const BINARY_UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
/// Sizes step by 1024, or by 1000 in decimal units; counts by 1000.
const SIZE_STEP: f64 = 1024.0;
const DECIMAL_STEP: f64 = 1000.0;
/// One GiB in bytes, the unit File Explorer calls GB.
pub const GIB: f64 = SIZE_STEP * SIZE_STEP * SIZE_STEP;

/// How sizes are written (§ 4.1, Settings › General «Units», § 6.10): binary steps labelled as File Explorer does (the
/// default: «931 GB» for a 1 TB drive, the numbers Windows shows), binary with honest labels («931 GiB»), or decimal
/// («1.00 TB»).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Units {
    #[default]
    LikeExplorer,
    Binary,
    Decimal,
}

impl Units {
    pub const ALL: [Units; 3] = [Units::LikeExplorer, Units::Binary, Units::Decimal];

    /// A short lower-case name, for files and logs (never shown to the user).
    pub const fn key(self) -> &'static str {
        match self {
            Units::LikeExplorer => "like-explorer",
            Units::Binary => "binary",
            Units::Decimal => "decimal",
        }
    }

    const fn step(self) -> f64 {
        match self {
            Units::LikeExplorer | Units::Binary => SIZE_STEP,
            Units::Decimal => DECIMAL_STEP,
        }
    }

    const fn labels(self) -> &'static [&'static str; 5] {
        match self {
            Units::LikeExplorer | Units::Decimal => &UNITS,
            Units::Binary => &BINARY_UNITS,
        }
    }
}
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
/// A share's tooltip gives its percentage to four decimals, cut, never rounded up to the whole.
const PERCENT: f64 = 100.0;
const EXACT_DECIMALS: i32 = 4;

/// The marks a number is written with (§ 4.1): its decimal separator and its thousands separator.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Separators {
    pub decimal: char,
    pub thousands: char,
}

impl Separators {
    /// What the formatters write, and what `localised` turns into the interface language's.
    pub const ENGLISH: Self = Self {
        decimal: '.',
        thousands: ',',
    };
}

thread_local! {
    // shortcut: one value per thread, set on the UI thread where the figures are written; a formatter called on another
    // thread writes English separators, and a language switch at run time (none exists yet) must call
    // `follow_language` again and rebuild the texts already shown.
    static SEPARATORS: Cell<Separators> = const { Cell::new(Separators::ENGLISH) };
    // shortcut: as the separators, one value per thread, set on the UI thread by the settings (`settings.rs`); a size
    // already shown keeps its old units until its text is built again.
    static SIZE_UNITS: Cell<Units> = const { Cell::new(Units::LikeExplorer) };
}

/// Makes the formatters of this thread write sizes in `units` from now on.
pub fn set_units(units: Units) {
    SIZE_UNITS.set(units);
}

/// Makes the figures follow the interface language of `window`: its `NumberTexts` say the separators, which the
/// formatters of this thread write with from now on. Every window calls it once, when it opens.
pub fn follow_language<C>(window: &C)
where
    C: ComponentHandle,
    for<'a> NumberTexts<'a>: Global<'a, C>,
{
    let texts = window.global::<NumberTexts>();
    let first = |text: SharedString, english: char| text.chars().next().unwrap_or(english);
    use_separators(Separators {
        decimal: first(texts.get_decimal(), Separators::ENGLISH.decimal),
        thousands: first(texts.get_thousands(), Separators::ENGLISH.thousands),
    });
}

fn use_separators(separators: Separators) {
    SEPARATORS.set(separators);
}

/// `text`, written with English separators, with the interface language's.
fn localised(text: String) -> String {
    let separators = SEPARATORS.get();
    if separators == Separators::ENGLISH {
        return text;
    }
    text.chars()
        .map(|mark| match mark {
            '.' => separators.decimal,
            ',' => separators.thousands,
            other => other,
        })
        .collect()
}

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

/// The cell of a value the entry does not have: `MISSING` in `ink-faint` (§ 4.1).
pub fn missing_cell() -> TableCell {
    cell(MISSING.to_owned(), InkTone::Faint)
}

/// A count's cell with all its digits (the tables have room for them, § 4.1), or `MISSING` for none (a file's count of
/// files inside).
pub fn count_cell(count: Option<u32>) -> TableCell {
    count.map_or_else(missing_cell, |count| {
        cell(whole_count_text(u64::from(count)), InkTone::Normal)
    })
}

/// A date's cell (§ 4.1) of `unix` seconds in local time, with the daylight saving of that moment (a July date stays at
/// its summer hour in January): `MISSING` for 0, the value a file system without that date leaves.
pub fn date_cell(unix: u32) -> TableCell {
    if unix == 0 {
        return missing_cell();
    }
    let unix = i64::from(unix);
    local_date_cell(&local_time(unix, offset_at(unix)))
}

/// A date's cell of a local moment: the day and the minute, its tooltip down to the second.
pub fn local_date_cell(at: &LocalTime) -> TableCell {
    TableCell {
        tooltip: SharedString::from(at.exact_text()),
        ..cell(at.date_time_text(), InkTone::Normal)
    }
}

/// A percent's cell (§ 4.2): `part` of `whole` as a number and as the bar's fill, its tooltip the exact share
/// (`crates/dome-ui/ui/components/table/table.slint`).
pub fn percent_cell(part: u64, whole: u64) -> TableCell {
    let share = if whole == 0 {
        0.0
    } else {
        (part as f64 / whole as f64).min(1.0) as f32
    };
    TableCell {
        share,
        tooltip: SharedString::from(exact_percent_text(part, whole)),
        ..cell(percent_text(part, whole), InkTone::Normal)
    }
}

/// A row with no tree, no state and no badge: a flat list's (the Kit's tables, the Table's tests), or the start of a
/// tree's row (Explore's).
pub fn flat_row(cells: ModelRc<TableCell>, selected: bool) -> TableRow {
    TableRow {
        cells,
        selected,
        depth: 0,
        parent: -1,
        expandable: false,
        expanded: false,
        kind: TableEntryKind::File,
        swatch: Color::default(),
        state: TableRowState::Normal,
        progress: 0.0,
        after: SharedString::default(),
        badges: ModelRc::default(),
    }
}

/// A size's cell (§ 4.1): the number, and its unit in a slot of its own; its tooltip gives the exact bytes.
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
    let step = SIZE_UNITS.get().step();
    let mut value = bytes;
    let mut unit = 0;
    while value >= NEXT_UNIT_FROM && unit + 1 < UNITS.len() {
        value /= step;
        unit += 1;
    }
    (value, unit)
}

/// Three significant figures, in the units chosen (§ 4.1, `set_units`).
pub fn size_text(bytes: f64) -> String {
    localised(english_size_text(bytes))
}

fn english_size_text(bytes: f64) -> String {
    let (value, unit) = in_unit(bytes);
    let label = SIZE_UNITS.get().labels()[unit];
    if unit == 0 {
        return format!("{value:.0} {label}");
    }
    format!("{} {label}", three_figures(value))
}

/// A part of a whole as «1.20 of 4.20 GB» writes them (`crates/ui/ui/components/action-progress.slint`): the whole as
/// `size_text`, the part as a bare number in the whole's unit with as many decimals, so the two read together.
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
    let part_value = part
        / SIZE_UNITS
            .get()
            .step()
            .powi(i32::try_from(unit).unwrap_or(0));
    (localised(format!("{part_value:.decimals$}")), whole_text)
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

/// A size's exact bytes, as its tooltip says them: «1,234,567,890 bytes».
pub fn bytes_text(bytes: u64) -> String {
    if bytes == 1 {
        return "1 byte".to_owned();
    }
    format!("{} bytes", localised(grouped(bytes)))
}

/// A count with all its digits, grouped by thousands («3,789,066»): where there is room for it, as the scan's
/// counters (§ 4.1 shortens counts only in the narrow side panel and the status bar).
pub fn whole_count_text(count: u64) -> String {
    localised(grouped(count))
}

/// A count: its digits grouped by thousands, or from 100 000 on three figures with a letter (`13.8 M`), as the narrow
/// side panel and the status bar show it (§ 4.1).
pub fn count_text(count: u64) -> String {
    localised(english_count_text(count))
}

fn english_count_text(count: u64) -> String {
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
    localised(english_percent_text(part, whole))
}

fn english_percent_text(part: u64, whole: u64) -> String {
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

/// `part` of `whole` as a share's tooltip gives it: to four decimals, cut and not rounded, so less than the whole never
/// reads «100%» and a share that is not zero never reads «0%» («<0.0001%»).
pub fn exact_percent_text(part: u64, whole: u64) -> String {
    localised(english_exact_percent_text(part, whole))
}

fn english_exact_percent_text(part: u64, whole: u64) -> String {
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
        GIB, MISSING, Separators, Units, bytes_text, count_cell, count_text, date_cell,
        exact_percent_text, percent_text, set_units, size_cell, size_of_text, size_text,
        use_separators, whole_count_text,
    };
    use crate::generated::InkTone;
    use crate::scan_time::local_time;
    use diskdome_platform::clock::offset_at;

    /// § 4.1: a count keeps every digit in a table; a file has none, a dash in `ink-faint`.
    #[test]
    fn a_count_cell_has_every_digit_and_a_file_a_dash() {
        let cell = count_cell(Some(1_234_567));
        assert_eq!(
            (cell.text.as_str(), cell.tone),
            ("1,234,567", InkTone::Normal)
        );
        let none = count_cell(None);
        assert_eq!((none.text.as_str(), none.tone), (MISSING, InkTone::Faint));
    }

    /// § 4.1: a date is the local day and minute at that moment's own offset, its tooltip down to the second; 0 is a
    /// date the file system does not have.
    #[test]
    fn a_date_cell_reads_in_the_local_zone_and_zero_is_missing() {
        // 2026-07-15 21:14:05 UTC: summer time where the zone has one, whatever the season of the test.
        const MOMENT: u32 = 1_784_073_600 + 21 * 3600 + 14 * 60 + 5;
        let moment = i64::from(MOMENT);
        let local = local_time(moment, offset_at(moment));
        let cell = date_cell(MOMENT);
        assert_eq!(cell.text, local.date_time_text());
        assert_eq!(cell.tooltip, local.exact_text());
        let none = date_cell(0);
        assert_eq!((none.text.as_str(), none.tone), (MISSING, InkTone::Faint));
    }

    /// `crates/ui/ui/components/action-progress.slint`: «1.2 of 4.2 GB», the part in the whole's unit with the whole's
    /// decimals.
    #[test]
    fn a_part_is_written_in_its_wholes_unit() {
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
    fn a_whole_count_keeps_every_digit() {
        assert_eq!(whole_count_text(0), "0");
        assert_eq!(whole_count_text(3_789_066), "3,789,066");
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

    /// § 4.1 and § 6.10's example line: a 1 TB drive (10¹² bytes) is «931 GB» like File Explorer, «931 GiB» in binary
    /// units, «1.00 TB» in decimal; small sizes keep «B», and a part keeps its whole's unit and steps. Each test runs on
    /// its own thread, so the others keep File Explorer's units.
    #[test]
    fn sizes_follow_the_units_chosen() {
        const TERABYTE: f64 = 1e12;
        let table = [
            (Units::LikeExplorer, "931 GB", "1.00 KB", "0.50"),
            (Units::Binary, "931 GiB", "1.00 KiB", "0.50"),
            (Units::Decimal, "1.00 TB", "1.02 KB", "0.54"),
        ];
        for (units, drive, kilobyte, half) in table {
            set_units(units);
            assert_eq!(size_text(TERABYTE), drive, "{units:?}");
            assert_eq!(size_text(1024.0), kilobyte, "{units:?}");
            assert_eq!(size_text(512.0), "512 B", "{units:?}");
            assert_eq!(size_of_text(0.5 * GIB, GIB).0, half, "{units:?}");
        }
        set_units(Units::Binary);
        let cell = size_cell(1_234_567_890, InkTone::Normal);
        assert_eq!((cell.text.as_str(), cell.unit.as_str()), ("1.15", "GiB"));
    }

    /// § 4.1 in Italian: «1,23 KB», «13.817.523» grouped, «13,8 M» shortened, «42,7%»; each test runs on its own
    /// thread, so the others keep English.
    #[test]
    fn figures_take_the_interface_languages_separators() {
        use_separators(Separators {
            decimal: ',',
            thousands: '.',
        });
        assert_eq!(size_text(1260.0), "1,23 KB");
        assert_eq!(count_text(99_999), "99.999");
        assert_eq!(count_text(13_817_523), "13,8 M");
        assert_eq!(percent_text(427, 1000), "42,7%");
        assert_eq!(percent_text(1, 10_000), "<0,1%");
        assert_eq!(exact_percent_text(1, 100_000_000), "<0,0001%");
        assert_eq!(bytes_text(1_234_567_890), "1.234.567.890 bytes");
        assert_eq!(
            size_of_text(1.2 * GIB, 4.2 * GIB),
            ("1,20".into(), "4,20 GB".into())
        );
        let cell = size_cell(1_234_567_890, InkTone::Normal);
        assert_eq!((cell.text.as_str(), cell.unit.as_str()), ("1,15", "GB"));
    }
}
