//! A filter written back as the search field's text (`docs/screens.md` § 6.6, Written filters): the filters set in the
//! panel, a saved filter or a drill-down from another section (§ 6.11) shown in the field, and read back by
//! [`crate::parse_search`] into the same filter. Dates are written as whole local days, in the zone the parser reads
//! them in: a period when the range is one year, month (a Timeline month, `modified:2026-11`) or day, else its first
//! day after `>` and its first day past it after `<`.

use std::ops::RangeInclusive;

use crate::calendar::days_from_civil;
use crate::filter_parse::{ATTRIBUTES, KEY_END, QUOTE, UNITS, WITHOUT, next_month};
use crate::{
    AttrState, Extension, Filter, FilterKey, OffsetAt, civil_from_days, day_start, local_day,
};

impl Filter {
    /// The filter as the search field writes it, the name search last, its dates as local days in the zone `offset_at`.
    /// `owners` are the names of `Filter::owners`, which holds only the drive's owner numbers (`Tree::owner`); they are
    /// written as given and `Filter::owners` is not. `parse_search` in the same zone reads the text back into this
    /// filter, its name search as `ParsedSearch::text` and the owners as `ParsedSearch::owners`, with two limits: a date
    /// bound that is not a local midnight widens to its whole day, and a size above 2^53 bytes that is no multiple of a
    /// unit may round.
    pub fn written(&self, owners: &[String], offset_at: OffsetAt) -> String {
        let mut words = Vec::new();
        let categories = self.categories.iter().map(|c| c.name());
        list(&mut words, FilterKey::Type.name(), categories);
        let extensions = self.extensions.iter().map(Extension::as_str);
        list(&mut words, FilterKey::Ext.name(), extensions);
        size_words(&mut words, &self.size);
        date_words(&mut words, &self.modified, offset_at);
        let attr = FilterKey::Attr.name();
        let with = |state: AttrState| {
            ATTRIBUTES
                .iter()
                .filter(move |&&(_, a)| self.attributes[a as usize] == state)
                .map(|&(name, _)| name)
        };
        for name in with(AttrState::Only) {
            words.push(format!("{attr}{KEY_END}{name}"));
        }
        list(
            &mut words,
            &format!("{WITHOUT}{attr}"),
            with(AttrState::Without),
        );
        list(
            &mut words,
            FilterKey::Owner.name(),
            owners.iter().map(String::as_str),
        );
        let path = FilterKey::Path.name();
        list(&mut words, path, self.inside.iter().map(String::as_str));
        let excluded = self.excluded.iter().map(String::as_str);
        list(&mut words, &format!("{WITHOUT}{path}"), excluded);
        if let Some(name) = self.name.as_ref().filter(|q| !q.text().is_empty()) {
            words.push(name.text().to_owned());
        }
        words.join(" ")
    }
}

/// `key:a,b,c`, nothing when there is no value.
fn list<'a>(words: &mut Vec<String>, key: &str, values: impl Iterator<Item = &'a str>) {
    let values: Vec<String> = values.map(quoted).collect();
    if !values.is_empty() {
        words.push(format!("{key}{KEY_END}{}", values.join(",")));
    }
}

/// A value with a space or a comma inside double quotes, which keep it whole.
pub(crate) fn quoted(value: &str) -> String {
    if value.contains(|c: char| c.is_whitespace() || c == ',') {
        format!("{QUOTE}{value}{QUOTE}")
    } else {
        value.to_owned()
    }
}

/// `size:100MB..1GB` when bounded at both ends, else `size:>…` and `size:<…` for the bounds it has.
fn size_words(words: &mut Vec<String>, size: &RangeInclusive<u64>) {
    let key = FilterKey::Size.name();
    let (min, max) = (*size.start(), *size.end());
    if min > 0 && max < u64::MAX && min <= max {
        words.push(format!("{key}{KEY_END}{}..{}", amount(min), amount(max)));
        return;
    }
    if min > 0 {
        words.push(format!("{key}{KEY_END}>{}", amount(min - 1)));
    }
    if max < u64::MAX {
        words.push(format!("{key}{KEY_END}<{}", amount(max + 1)));
    }
}

/// Bytes in the largest unit that divides them (`1GB`, `1536KB`, `7B`), as a written filter says them: the Filters
/// panel writes its size fields so too.
pub fn amount(bytes: u64) -> String {
    let (unit, scale) = UNITS
        .iter()
        .rev()
        .find(|&&(_, scale)| bytes != 0 && bytes.is_multiple_of(scale))
        .unwrap_or(&UNITS[0]);
    format!("{}{}", bytes / scale, unit.to_uppercase())
}

/// `modified:2025`, `modified:2026-11`, `modified:2026-11-01` for one period, else `modified:>…` and `modified:<…`.
fn date_words(words: &mut Vec<String>, modified: &RangeInclusive<u32>, offset_at: OffsetAt) {
    let key = FilterKey::Modified.name();
    let (start, end) = (i64::from(*modified.start()), i64::from(*modified.end()));
    // The first second in, and the first second past the end.
    let lower = (start > 0).then_some(start);
    let upper = (end < i64::from(u32::MAX)).then_some(end + 1);
    let whole = lower
        .zip(upper)
        .and_then(|(from, past)| period(from, past, offset_at));
    if let Some(whole) = whole {
        words.push(format!("{key}{KEY_END}{whole}"));
        return;
    }
    if let Some(from) = lower {
        // `>D` starts at the midnight after D.
        words.push(format!(
            "{key}{KEY_END}>{}",
            date(local_day(from, offset_at) - 1)
        ));
    }
    if let Some(past) = upper {
        // `<D` ends at the midnight that starts D.
        let day = local_day(past, offset_at);
        let midnight = day_start(day, offset_at) == past;
        words.push(format!(
            "{key}{KEY_END}<{}",
            date(day + i64::from(!midnight))
        ));
    }
}

/// The year, month or day exactly from `from` to `past`, local midnights of `offset_at`, if they are one.
fn period(from: i64, past: i64, offset_at: OffsetAt) -> Option<String> {
    let first = local_day(from, offset_at);
    let start = |day: i64| day_start(day, offset_at);
    if start(first) != from {
        return None;
    }
    let (y, m, d) = civil_from_days(first);
    if past == start(first + 1) {
        return Some(date(first));
    }
    if d == 1 && past == start(next_month(y, m)) {
        return Some(format!("{y:04}-{m:02}"));
    }
    (m == 1 && d == 1 && past == start(days_from_civil(y + 1, 1, 1))).then(|| format!("{y:04}"))
}

/// `2026-11-01`, from days since 1970-01-01.
fn date(days: i64) -> String {
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use std::ops::RangeInclusive;

    use crate::filter_parse::DAY;
    use crate::testing::{rome, utc};
    use crate::{
        AttrState, Attribute, Extension, FileCategory, Filter, MatchMode, NameQuery, OffsetAt,
        day_start, parse_search,
    };

    /// 2026-12-27 00:00 UTC.
    const NOW: u32 = 1_798_329_600;
    const GB: u64 = 1 << 30;
    // First seconds of days, from `date -u -d <day> +%s`.
    const Y2025: u32 = 1_735_689_600;
    const Y2026: u32 = 1_767_225_600;
    const NOV_1_2026: u32 = 1_793_491_200;
    const NOV_2_2026: u32 = 1_793_577_600;
    const DEC_1_2026: u32 = 1_796_083_200;

    fn owners(names: &[&str]) -> Vec<String> {
        names.iter().map(|&n| n.to_owned()).collect()
    }

    #[test]
    fn the_spec_examples_are_written_as_the_spec_writes_them() {
        let f = Filter {
            extensions: vec![Extension::of("x.mp4"), Extension::of("x.mkv")],
            size: GB + 1..=u64::MAX,
            name: Some(NameQuery::new("vacanze", MatchMode::Words, false).expect("words")),
            ..Filter::default()
        };
        assert_eq!(f.written(&[], utc), "ext:mp4,mkv size:>1GB vacanze");
        let mut f = Filter {
            categories: vec![FileCategory::Video],
            size: 100 << 20..=GB,
            inside: vec![r"Users\stefa".to_owned()],
            excluded: vec!["Windows".to_owned(), "Program Files".to_owned()],
            ..Filter::default()
        };
        f.attributes[Attribute::Hidden as usize] = AttrState::Only;
        f.attributes[Attribute::System as usize] = AttrState::Without;
        f.attributes[Attribute::Sparse as usize] = AttrState::Without;
        assert_eq!(
            f.written(&owners(&["stefa"]), utc),
            r#"type:video size:100MB..1GB attr:hidden -attr:system,sparse owner:stefa path:Users\stefa -path:Windows,"Program Files""#
        );
        assert_eq!(Filter::default().written(&[], utc), "");
    }

    #[test]
    fn a_period_is_written_as_a_year_a_month_or_a_day() {
        let written = |modified| {
            Filter {
                modified,
                ..Filter::default()
            }
            .written(&[], utc)
        };
        assert_eq!(written(Y2025..=Y2026 - 1), "modified:2025");
        assert_eq!(
            written(NOV_1_2026..=DEC_1_2026 - 1),
            "modified:2026-11",
            "a Timeline month"
        );
        assert_eq!(written(NOV_1_2026..=NOV_2_2026 - 1), "modified:2026-11-01");
        assert_eq!(written(0..=Y2025 - 1), "modified:<2025-01-01");
        assert_eq!(written(NOV_2_2026..=u32::MAX), "modified:>2026-11-01");
        assert_eq!(
            written(RangeInclusive::new(NOV_1_2026, Y2026 + 40 * DAY - 1)),
            "modified:>2026-10-31 modified:<2026-02-10",
            "an empty range keeps both bounds"
        );
        assert_eq!(
            written(0..=NOW - 365 * DAY + 1),
            "modified:<2025-12-28",
            "an age widens to its whole day"
        );
    }

    #[test]
    fn sizes_take_the_largest_unit_that_divides_them() {
        let written = |size| {
            Filter {
                size,
                ..Filter::default()
            }
            .written(&[], utc)
        };
        assert_eq!(written(0..=4095), "size:<4KB");
        assert_eq!(written(0..=0), "size:<1B", "empty files");
        assert_eq!(written(1537..=u64::MAX), "size:>1536B");
        assert_eq!(
            written(RangeInclusive::new(1, 0)),
            "size:>0B size:<1B",
            "nothing can pass"
        );
    }

    /// A small seeded generator (xorshift64*): the same filters on every run, no dependency.
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }

        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }

        fn chance(&mut self) -> bool {
            self.next() & 1 == 0
        }

        /// Up to three items of `from`, repeats allowed.
        fn some<T: Clone>(&mut self, from: &[T]) -> Vec<T> {
            (0..self.below(4))
                .map(|_| from[self.below(from.len())].clone())
                .collect()
        }
    }

    const PATHS: [&str; 5] = ["Downloads", r"Users\stefa", "Program Files", "a,b", "Città"];
    const OWNERS: [&str; 3] = ["stefa", "SYSTEM", r"NT AUTHORITY\SYSTEM"];
    const NAMES: [&str; 5] = [
        "vacanze",
        "*.psd",
        "foto mare",
        "\"al mare\"",
        "IMG_????.jpg",
    ];
    /// Below 2^53 bytes, where every count of bytes is exact in the parser's arithmetic.
    const MAX_BYTES: u64 = 1 << 53;
    const MAX_DAY: u64 = 40_000;

    fn bytes(rng: &mut Rng) -> u64 {
        let unit = [1, 1 << 10, 1 << 20, 1 << 30][rng.below(4)];
        (rng.next() % (MAX_BYTES / unit)).max(1) * unit - u64::from(rng.chance())
    }

    /// A local midnight of `zone`.
    fn midnight(rng: &mut Rng, zone: OffsetAt) -> u32 {
        day_start((rng.next() % MAX_DAY) as i64 + 1, zone) as u32
    }

    fn generated(rng: &mut Rng, zone: OffsetAt) -> (Filter, Vec<String>) {
        let mut f = Filter {
            categories: rng.some(&FileCategory::ALL),
            extensions: rng
                .some(&["mp4", "MKV", "7z", "tar"].map(|e| Extension::of(&format!(".{e}")))),
            inside: rng.some(&PATHS.map(str::to_owned)),
            excluded: rng.some(&PATHS.map(str::to_owned)),
            ..Filter::default()
        };
        let (min, max) = (bytes(rng), bytes(rng));
        f.size = match rng.below(4) {
            0 => 0..=u64::MAX,
            1 => min..=u64::MAX,
            2 => 0..=max,
            _ => min..=max,
        };
        let (from, to) = (midnight(rng, zone), midnight(rng, zone) - 1);
        f.modified = match rng.below(4) {
            0 => 0..=u32::MAX,
            1 => from..=u32::MAX,
            2 => 0..=to,
            _ => from..=to,
        };
        for state in &mut f.attributes {
            *state = [AttrState::All, AttrState::Only, AttrState::Without][rng.below(3)];
        }
        if rng.chance() {
            let text = NAMES[rng.below(NAMES.len())];
            f.name = Some(NameQuery::new(text, MatchMode::Words, false).expect("words"));
        }
        (f, rng.some(&OWNERS.map(str::to_owned)))
    }

    /// In UTC and in a zone with daylight saving: the writer and the parser share the local day's rule.
    #[test]
    fn parse_search_reads_back_every_written_filter() {
        let mut rng = Rng(0x0D15_C0DE_D0E5_0265);
        for zone in [utc as OffsetAt, rome] {
            read_back(&mut rng, zone);
        }
    }

    fn read_back(rng: &mut Rng, zone: OffsetAt) {
        for _ in 0..2_000 {
            let (f, owners) = generated(rng, zone);
            let text = f.written(&owners, zone);
            let parsed = parse_search(&text, NOW, zone);
            assert_eq!(parsed.errors, [], "{text}");
            let name = f.name.as_ref().map_or("", NameQuery::text);
            assert_eq!(parsed.text, name, "{text}");
            assert_eq!(parsed.owners, owners, "{text}");
            let without_name = Filter {
                name: None,
                ..f.clone()
            };
            assert_eq!(parsed.filter, without_name, "{text}");
        }
    }
}
