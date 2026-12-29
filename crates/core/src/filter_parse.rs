//! The written filters of the search field (`docs/screens.md` § 6.6, Written filters): `ext:mp4 size:>1GB vacanze`.
//! A space means «and», a comma «or» inside a value, a minus in front excludes; keys in English or Italian. Double
//! quotes, which no Windows name holds, keep spaces and commas inside one value (`path:"Program Files"`). A wrong
//! word blocks nothing: it becomes an error (a code with its byte span, for the interface to underline and to word)
//! and the rest of the search still applies. No clock here: `age:` counts back from the `now` it is given, and a date
//! is a local day in the zone it is given, by the rule the Timeline counts its days with (`crate::local_day`).

use std::ops::{Range, RangeInclusive};

use crate::calendar::days_from_civil;
use crate::{AttrState, Attribute, Extension, FileCategory, Filter, OffsetAt, day_start};

/// A written filter's key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterKey {
    Ext,
    Type,
    Size,
    Modified,
    Age,
    Attr,
    Owner,
    Path,
}

impl FilterKey {
    /// Whether a minus in front means «without» (`-attr:system`, `-path:Windows`).
    pub(crate) fn excludable(self) -> bool {
        match self {
            FilterKey::Attr | FilterKey::Path => true,
            FilterKey::Ext
            | FilterKey::Type
            | FilterKey::Size
            | FilterKey::Modified
            | FilterKey::Age
            | FilterKey::Owner => false,
        }
    }

    /// The key as written in English (`ext`), the form the written filters use (the interface writes a file type's
    /// chip with it, `crates/ui/src/filters.rs`).
    pub fn name(self) -> &'static str {
        KEYS.iter()
            .find(|&&(_, key)| key == self)
            .map_or("", |&(name, _)| name)
    }
}

/// In front of a key: «without».
pub(crate) const WITHOUT: char = '-';
/// Ends a key; no Windows name holds one, so `key:` is always meant as a filter.
pub(crate) const KEY_END: char = ':';
/// Keeps a value with spaces or commas whole: no Windows name or account holds a double quote.
pub(crate) const QUOTE: char = '"';

/// Every way to write a key: the English names first (they win a typo's suggestion), then the Italian aliases.
pub(crate) const KEYS: [(&str, FilterKey); 15] = [
    ("ext", FilterKey::Ext),
    ("type", FilterKey::Type),
    ("size", FilterKey::Size),
    ("modified", FilterKey::Modified),
    ("age", FilterKey::Age),
    ("attr", FilterKey::Attr),
    ("owner", FilterKey::Owner),
    ("path", FilterKey::Path),
    ("est", FilterKey::Ext),
    ("tipo", FilterKey::Type),
    ("dim", FilterKey::Size),
    ("modificato", FilterKey::Modified),
    ("età", FilterKey::Age),
    ("proprietario", FilterKey::Owner),
    ("percorso", FilterKey::Path),
];

/// The categories as the Italian interface names them (`FileTypesTexts` in the Italian `.po`); the English ones are
/// `FileCategory::name`.
pub(crate) const ITALIAN_TYPES: [(&str, FileCategory); 12] = [
    ("video", FileCategory::Video),
    ("immagini", FileCategory::Image),
    ("audio", FileCategory::Audio),
    ("documenti", FileCategory::Document),
    ("giochi", FileCategory::Game),
    ("programmi", FileCategory::App),
    ("dati", FileCategory::Data),
    ("codice", FileCategory::Code),
    ("compilati", FileCategory::Build),
    ("archivi", FileCategory::Archive),
    ("sistema", FileCategory::System),
    ("altro", FileCategory::Other),
];

/// Indexed by `Attribute as usize`.
pub(crate) const ATTRIBUTES: [(&str, Attribute); Attribute::ALL.len()] = [
    ("hidden", Attribute::Hidden),
    ("system", Attribute::System),
    ("online", Attribute::Online),
    ("link", Attribute::Link),
    ("compressed", Attribute::Compressed),
    ("readonly", Attribute::ReadOnly),
    ("encrypted", Attribute::Encrypted),
    ("temporary", Attribute::Temporary),
    ("sparse", Attribute::Sparse),
];

/// Size units, as File Explorer counts them (by 1024), the smallest first.
pub(crate) const UNITS: [(&str, u64); 5] = [
    ("b", 1),
    ("kb", 1 << 10),
    ("mb", 1 << 20),
    ("gb", 1 << 30),
    ("tb", 1 << 40),
];

/// Seconds in a day: the age buckets and the written filters count whole days.
pub const DAY: u32 = 86_400;
/// `age:` units: a month counts 30 days, a year 365.
const AGES: [(char, u32); 4] = [
    ('d', DAY),
    ('w', 7 * DAY),
    ('m', 30 * DAY),
    ('y', 365 * DAY),
];

/// The most letters a typo may differ by and still get a suggestion (`sise:` → `size:`).
const MAX_TYPO: usize = 2;

/// What is wrong with a written filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterErrorKind {
    /// Not a key; the closest one as written in the key list, when a typo away.
    UnknownKey {
        suggestion: Option<&'static str>,
    },
    EmptyValue {
        key: FilterKey,
    },
    /// Not an extension: empty, with a dot inside, or longer than `stats::MAX_EXTENSION`.
    BadExtension,
    /// None of the twelve categories, in English or Italian.
    UnknownType,
    /// Not `>1GB`, `<4KB` or `100MB..1GB`: a comparison or a range, numbers with their unit.
    BadSize,
    /// Not `<2024`, `>2026-11-01`, `2025`, `2026-11` or `01/11/2026`.
    BadDate,
    /// Not `>1y` or `<7d`: a comparison, a whole number, d, w, m or y.
    BadAge,
    /// None of hidden, system, online, link, compressed, readonly, encrypted, temporary, sparse.
    UnknownAttribute,
    /// The minus works on `attr:` and `path:` only.
    NotExcludable {
        key: FilterKey,
    },
    /// No comma for this key: one size, date or age, and one attribute that must be there.
    NoAlternatives {
        key: FilterKey,
    },
}

/// A wrong word or value, and where: byte offsets into the text given to [`parse_search`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterError {
    pub kind: FilterErrorKind,
    pub span: Range<usize>,
}

/// The search field's text, understood.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParsedSearch {
    pub filter: Filter,
    /// The `owner:` names, for the interface to turn into `Filter::owners` once the drive's owners are known.
    pub owners: Vec<String>,
    /// The words that are no filter, one space between them: the name to search.
    pub text: String,
    pub errors: Vec<FilterError>,
}

/// Reads the search field's text; `now` (Unix seconds) is where `age:` counts back from. Dates are local days in the
/// zone `offset_at`: `modified:2026-11-24` runs from that day's local midnight to the next.
pub fn parse_search(input: &str, now: u32, offset_at: OffsetAt) -> ParsedSearch {
    let mut out = ParsedSearch::default();
    let mut text = Vec::new();
    for (at, word) in words(input) {
        let (excluded, body) = match word.strip_prefix(WITHOUT) {
            Some(rest) => (true, rest),
            None => (false, word),
        };
        let body_at = at + word.len() - body.len();
        let Some((name, value)) = body
            .split_once(KEY_END)
            .filter(|(name, _)| !name.is_empty())
        else {
            text.push(word);
            continue;
        };
        let value_at = body_at + name.len() + 1;
        match key_named(name) {
            Some(key) => out.apply(
                key,
                excluded,
                value,
                value_at,
                (now, offset_at),
                at..at + word.len(),
            ),
            None => out.error(
                FilterErrorKind::UnknownKey {
                    suggestion: closest_key(name),
                },
                body_at..value_at,
            ),
        }
    }
    out.text = text.join(" ");
    out
}

/// The words of `input` with their byte offsets: runs without spaces, where a double quote keeps the spaces up to the
/// next one inside the word (an unclosed quote runs to the end). The interface splits the search field's text with it
/// (its chips, `crates/ui/src/filters.rs`).
pub fn words(input: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut start = None;
    let mut quoted = false;
    for (at, c) in input.char_indices() {
        if c == QUOTE {
            quoted = !quoted;
        }
        if c.is_whitespace() && !quoted {
            if let Some(from) = start.take() {
                out.push((from, &input[from..at]));
            }
        } else if start.is_none() {
            start = Some(at);
        }
    }
    if let Some(from) = start {
        out.push((from, &input[from..]));
    }
    out
}

/// The comma-separated alternatives of a value, commas inside double quotes kept.
pub(crate) fn alternatives(value: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut from = 0;
    let mut quoted = false;
    for (at, c) in value.char_indices() {
        if c == QUOTE {
            quoted = !quoted;
        } else if c == ',' && !quoted {
            out.push(&value[from..at]);
            from = at + 1;
        }
    }
    out.push(&value[from..]);
    out
}

impl ParsedSearch {
    fn error(&mut self, kind: FilterErrorKind, span: Range<usize>) {
        self.errors.push(FilterError { kind, span });
    }

    /// Adds one `key:value` word, its value starting at byte `at`, with `parse_search`'s now and zone.
    fn apply(
        &mut self,
        key: FilterKey,
        excluded: bool,
        value: &str,
        at: usize,
        (now, offset_at): (u32, OffsetAt),
        word: Range<usize>,
    ) {
        let span = at..at + value.len();
        if value.is_empty() {
            return self.error(FilterErrorKind::EmptyValue { key }, word);
        }
        if excluded && !key.excludable() {
            return self.error(FilterErrorKind::NotExcludable { key }, word);
        }
        let single = match key {
            FilterKey::Size | FilterKey::Modified | FilterKey::Age => true,
            FilterKey::Attr => !excluded,
            FilterKey::Ext | FilterKey::Type | FilterKey::Owner | FilterKey::Path => false,
        };
        if single && alternatives(value).len() > 1 {
            return self.error(FilterErrorKind::NoAlternatives { key }, span);
        }
        match key {
            FilterKey::Size => match size_bounds(value) {
                Some((min, max)) => narrow(&mut self.filter.size, min, max),
                None => self.error(FilterErrorKind::BadSize, span),
            },
            FilterKey::Modified => match date_bounds(value, offset_at) {
                Some((min, max)) => narrow(&mut self.filter.modified, seconds(min), seconds(max)),
                None => self.error(FilterErrorKind::BadDate, span),
            },
            FilterKey::Age => match age_bounds(value, now) {
                Some((min, max)) => narrow(&mut self.filter.modified, min, max),
                None => self.error(FilterErrorKind::BadAge, span),
            },
            FilterKey::Ext
            | FilterKey::Type
            | FilterKey::Attr
            | FilterKey::Owner
            | FilterKey::Path => {
                let mut alt_at = at;
                for alt in alternatives(value) {
                    let alt_span = alt_at..alt_at + alt.len();
                    alt_at = alt_span.end + 1;
                    let alt = alt.replace(QUOTE, "");
                    if alt.is_empty() {
                        self.error(FilterErrorKind::EmptyValue { key }, alt_span);
                    } else if let Err(kind) = self.add(key, excluded, &alt) {
                        self.error(kind, alt_span);
                    }
                }
            }
        }
    }

    /// Adds one value of a key that takes several.
    fn add(&mut self, key: FilterKey, excluded: bool, value: &str) -> Result<(), FilterErrorKind> {
        let lower = value.to_lowercase();
        match key {
            FilterKey::Ext => {
                let bare = value.strip_prefix('.').unwrap_or(value);
                let extension = Extension::of(&format!(".{bare}"));
                if bare.contains('.') || extension.is_empty() {
                    return Err(FilterErrorKind::BadExtension);
                }
                self.filter.extensions.push(extension);
            }
            FilterKey::Type => {
                let category = FileCategory::ALL
                    .into_iter()
                    .find(|c| c.name() == lower)
                    .or_else(|| find(&ITALIAN_TYPES, &lower))
                    .ok_or(FilterErrorKind::UnknownType)?;
                self.filter.categories.push(category);
            }
            FilterKey::Attr => {
                let attribute =
                    find(&ATTRIBUTES, &lower).ok_or(FilterErrorKind::UnknownAttribute)?;
                self.filter.attributes[attribute as usize] = if excluded {
                    AttrState::Without
                } else {
                    AttrState::Only
                };
            }
            FilterKey::Owner => self.owners.push(value.to_owned()),
            FilterKey::Path if excluded => self.filter.excluded.push(value.to_owned()),
            FilterKey::Path => self.filter.inside.push(value.to_owned()),
            FilterKey::Size | FilterKey::Modified | FilterKey::Age => {}
        }
        Ok(())
    }
}

fn find<T: Copy>(table: &[(&str, T)], lower: &str) -> Option<T> {
    table
        .iter()
        .find(|(name, _)| *name == lower)
        .map(|(_, v)| *v)
}

/// The key written `name`, in English or Italian, any case; the interface names a chip by it
/// (`crates/ui/src/filters.rs`).
pub fn key_named(name: &str) -> Option<FilterKey> {
    find(&KEYS, &name.to_lowercase())
}

/// The key a typo away from `typed`, as written in the key list.
fn closest_key(typed: &str) -> Option<&'static str> {
    let typed = typed.to_lowercase();
    KEYS.iter()
        .map(|&(name, _)| (distance(&typed, name), name))
        .filter(|&(d, _)| d <= MAX_TYPO)
        .min_by_key(|&(d, _)| d)
        .map(|(_, name)| name)
}

/// Levenshtein distance, by chars.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (diagonal + usize::from(ca != cb))
                .min(row[j] + 1)
                .min(above + 1);
            diagonal = above;
        }
    }
    row[b.len()]
}

/// Keeps what both the range and `min..=max` hold: two filters of one key both hold.
fn narrow<T: Ord + Copy>(range: &mut RangeInclusive<T>, min: T, max: T) {
    *range = (*range.start()).max(min)..=(*range.end()).min(max);
}

/// `>1GB` (more than), `<4KB` (less than), `100MB..1GB` (both ends included), as inclusive bounds in bytes.
fn size_bounds(value: &str) -> Option<(u64, u64)> {
    if let Some(rest) = value.strip_prefix('>') {
        return Some((bytes(rest)?.saturating_add(1), u64::MAX));
    }
    if let Some(rest) = value.strip_prefix('<') {
        return Some(match bytes(rest)?.checked_sub(1) {
            Some(max) => (0, max),
            // Less than nothing: an empty range.
            None => (1, 0),
        });
    }
    let (from, to) = value.split_once("..")?;
    let (from, to) = (bytes(from)?, bytes(to)?);
    (from <= to).then_some((from, to))
}

/// `1GB`, `2.5TB`: a number and its unit.
fn bytes(text: &str) -> Option<u64> {
    let digits = text.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let unit = &text[digits.len()..];
    let (_, scale) = UNITS
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(unit))?;
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    let number: f64 = digits.parse().ok()?;
    Some((number * *scale as f64).round() as u64)
}

/// `<D` (before D), `>D` (after D), `D` (during D), as inclusive bounds in Unix seconds, D in local days of `offset_at`.
fn date_bounds(value: &str, offset_at: OffsetAt) -> Option<(i64, i64)> {
    let first_second =
        |(first, past): (i64, i64)| (day_start(first, offset_at), day_start(past, offset_at));
    if let Some(rest) = value.strip_prefix('<') {
        let (start, _) = first_second(period(rest)?);
        return Some((i64::MIN, start - 1));
    }
    if let Some(rest) = value.strip_prefix('>') {
        let (_, end) = first_second(period(rest)?);
        return Some((end, i64::MAX));
    }
    let (start, end) = first_second(period(value)?);
    Some((start, end - 1))
}

/// A year, a month or a day (`2025`, `2026-11`, `2026-11-01`, `01/11/2026`): its first day and the next period's, in
/// days since 1970-01-01.
fn period(text: &str) -> Option<(i64, i64)> {
    let slashed: Vec<&str> = text.split('/').collect();
    let dashed: Vec<&str> = text.split('-').collect();
    let (year, month, day) = match (slashed.as_slice(), dashed.as_slice()) {
        ([d, m, y], [_]) => (*y, Some(*m), Some(*d)),
        ([_], [y]) => (*y, None, None),
        ([_], [y, m]) => (*y, Some(*m), None),
        ([_], [y, m, d]) => (*y, Some(*m), Some(*d)),
        _ => return None,
    };
    let year = number(year, 4..=4)?;
    let Some(month) = month else {
        return Some((days_from_civil(year, 1, 1), days_from_civil(year + 1, 1, 1)));
    };
    let month = number(month, 1..=2).filter(|m| (1..=12).contains(m))?;
    let month_end = next_month(year, month);
    let Some(day) = day else {
        return Some((days_from_civil(year, month, 1), month_end));
    };
    let first = days_from_civil(year, month, number(day, 1..=2).filter(|&d| d >= 1)?);
    (first < month_end).then_some((first, first + 1))
}

/// A whole number written with `digits` digits.
fn number(text: &str, digits: RangeInclusive<usize>) -> Option<i64> {
    if !digits.contains(&text.len()) || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// The first day (since 1970-01-01) of the month after `month` of `year`.
pub(crate) fn next_month(year: i64, month: i64) -> i64 {
    if month == 12 {
        days_from_civil(year + 1, 1, 1)
    } else {
        days_from_civil(year, month + 1, 1)
    }
}

/// Unix seconds as `Tree::mtime` holds them.
fn seconds(s: i64) -> u32 {
    u32::try_from(s.clamp(0, i64::from(u32::MAX))).unwrap_or(u32::MAX)
}

/// `>1y` (longer ago than), `<7d` (more recently than), as inclusive bounds in Unix seconds.
fn age_bounds(value: &str, now: u32) -> Option<(u32, u32)> {
    let (older, rest) = match value.strip_prefix('>') {
        Some(rest) => (true, rest),
        None => (false, value.strip_prefix('<')?),
    };
    let unit = rest.chars().last()?;
    let (_, span) = AGES.iter().find(|(u, _)| *u == unit.to_ascii_lowercase())?;
    let count = number(&rest[..rest.len() - unit.len_utf8()], 1..=6)?;
    let edge = now.saturating_sub(u32::try_from(count).ok()?.saturating_mul(*span));
    Some(if older { (0, edge) } else { (edge, u32::MAX) })
}

#[cfg(test)]
mod tests {
    use super::{FilterError, FilterErrorKind, FilterKey, parse_search};
    use crate::testing::utc;
    use crate::{AttrState, Attribute, DAY, Extension, FileCategory, Filter};

    /// 2026-12-27 00:00 UTC, the «now» of the `age:` examples.
    const NOW: u32 = 1_798_329_600;
    const GB: u64 = 1 << 30;
    const MB: u64 = 1 << 20;
    const KB: u64 = 1 << 10;
    // First seconds of days, from `date -u -d <day> +%s`.
    const Y2024: u32 = 1_704_067_200;
    const Y2025: u32 = 1_735_689_600;
    const Y2026: u32 = 1_767_225_600;
    const NOV_1_2026: u32 = 1_793_491_200;
    const NOV_2_2026: u32 = 1_793_577_600;
    const DEC_1_2026: u32 = 1_796_083_200;

    /// The filter of a text that must parse without errors.
    fn filter(text: &str) -> Filter {
        let parsed = parse_search(text, NOW, utc);
        assert_eq!(parsed.errors, [], "{text}");
        parsed.filter
    }

    fn errors(text: &str) -> Vec<FilterError> {
        parse_search(text, NOW, utc).errors
    }

    fn error(kind: FilterErrorKind, at: usize, end: usize) -> Vec<FilterError> {
        vec![FilterError {
            kind,
            span: at..end,
        }]
    }

    #[test]
    fn the_spec_example_keeps_the_name() {
        let parsed = parse_search("ext:mp4 size:>1GB vacanze", NOW, utc);
        assert_eq!(parsed.errors, []);
        assert_eq!(parsed.text, "vacanze");
        assert_eq!(parsed.filter.extensions, [Extension::of("x.mp4")]);
        assert_eq!(parsed.filter.size, GB + 1..=u64::MAX);
        assert_eq!(
            parse_search("  holiday   photos ", NOW, utc).text,
            "holiday photos"
        );
    }

    #[test]
    fn ext_takes_a_comma_list() {
        assert_eq!(
            filter("ext:mp4,MKV").extensions,
            [Extension::of("x.mp4"), Extension::of("x.mkv")]
        );
        assert_eq!(filter("ext:.pdf").extensions, [Extension::of("x.pdf")]);
    }

    #[test]
    fn type_takes_a_category_in_english_or_italian() {
        assert_eq!(filter("type:video").categories, [FileCategory::Video]);
        assert_eq!(
            filter("type:Image,documenti").categories,
            [FileCategory::Image, FileCategory::Document]
        );
        assert_eq!(filter("tipo:programmi").categories, [FileCategory::App]);
    }

    #[test]
    fn size_compares_or_spans() {
        assert_eq!(filter("size:>1GB").size, GB + 1..=u64::MAX);
        assert_eq!(filter("size:<4KB").size, 0..=4 * KB - 1);
        assert_eq!(filter("size:100MB..1GB").size, 100 * MB..=GB);
        assert_eq!(
            filter("size:>2.5tb").size,
            5 * (GB << 10) / 2 + 1..=u64::MAX
        );
        assert_eq!(
            filter("size:>1MB size:<1GB").size,
            MB + 1..=GB - 1,
            "a space means and"
        );
    }

    #[test]
    fn modified_is_before_after_or_during() {
        assert_eq!(filter("modified:<2024").modified, 0..=Y2024 - 1);
        assert_eq!(
            filter("modified:>2026-11-01").modified,
            NOV_2_2026..=u32::MAX
        );
        assert_eq!(filter("modified:2025").modified, Y2025..=Y2026 - 1);
        assert_eq!(
            filter("modified:01/11/2026").modified,
            NOV_1_2026..=NOV_2_2026 - 1
        );
        assert_eq!(
            filter("modified:2026-11").modified,
            NOV_1_2026..=DEC_1_2026 - 1
        );
        assert_eq!(
            filter("modified:2024-02-29").modified.end() - Y2024,
            60 * DAY - 1,
            "a leap day"
        );
    }

    #[test]
    fn age_counts_back_from_now() {
        assert_eq!(filter("age:>1y").modified, 0..=NOW - 365 * DAY);
        assert_eq!(filter("age:<7d").modified, NOW - 7 * DAY..=u32::MAX);
        assert_eq!(filter("age:<2w").modified, NOW - 14 * DAY..=u32::MAX);
        assert_eq!(filter("age:>3m").modified, 0..=NOW - 90 * DAY);
    }

    #[test]
    fn attr_is_only_and_minus_is_without() {
        let f = filter(
            "attr:hidden -attr:system,compressed attr:online -attr:link attr:readonly \
             -attr:encrypted,sparse attr:temporary",
        );
        assert_eq!(
            f.attributes,
            [
                AttrState::Only,
                AttrState::Without,
                AttrState::Only,
                AttrState::Without,
                AttrState::Without,
                AttrState::Only,
                AttrState::Without,
                AttrState::Only,
                AttrState::Without,
            ]
        );
        assert_eq!(
            Attribute::ALL[1],
            Attribute::System,
            "the order the array is read in"
        );
    }

    #[test]
    fn owner_names_wait_for_the_interface() {
        let parsed = parse_search("owner:stefa,SYSTEM", NOW, utc);
        assert_eq!(parsed.owners, ["stefa", "SYSTEM"]);
        assert!(parsed.filter.owners.is_empty());
    }

    #[test]
    fn path_is_inside_and_minus_is_excluded() {
        let f = filter(r"path:Downloads path:Users\stefa -path:Windows");
        assert_eq!(f.inside, ["Downloads", r"Users\stefa"]);
        assert_eq!(f.excluded, ["Windows"]);
    }

    #[test]
    fn quotes_keep_spaces_and_commas_in_one_value() {
        let parsed = parse_search(
            r#"-path:"Program Files","Windows" owner:"NT AUTHORITY\SYSTEM" "al mare""#,
            NOW,
            utc,
        );
        assert_eq!(parsed.errors, []);
        assert_eq!(parsed.filter.excluded, ["Program Files", "Windows"]);
        assert_eq!(parsed.owners, [r"NT AUTHORITY\SYSTEM"]);
        assert_eq!(parsed.text, "\"al mare\"", "the name keeps its quotes");
        assert_eq!(
            errors(r#"path:"" x"#),
            error(
                FilterErrorKind::EmptyValue {
                    key: FilterKey::Path
                },
                5,
                7
            )
        );
        assert_eq!(
            parse_search(r#"path:"Program Files"#, NOW, utc)
                .filter
                .inside,
            ["Program Files"],
            "an unclosed quote runs to the end"
        );
    }

    #[test]
    fn italian_aliases_and_any_case() {
        let f = filter(
            r"est:mp4 TIPO:video dim:>1GB modificato:2025 età:<7d proprietario:stefa percorso:Musica",
        );
        assert_eq!(f.extensions, [Extension::of("x.mp4")]);
        assert_eq!(f.categories, [FileCategory::Video]);
        assert_eq!(f.size, GB + 1..=u64::MAX);
        // Both date filters hold: modified in 2025 and less than 7 days ago, which nothing can be.
        assert_eq!(
            (*f.modified.start(), *f.modified.end()),
            (NOW - 7 * DAY, Y2026 - 1),
            "both date filters hold"
        );
        assert!(f.modified.is_empty());
        assert_eq!(f.inside, ["Musica"]);
        assert_eq!(
            parse_search("proprietario:stefa", NOW, utc).owners,
            ["stefa"]
        );
    }

    #[test]
    fn an_unknown_key_suggests_the_closest() {
        assert_eq!(
            errors("holiday sise:1GB"),
            error(
                FilterErrorKind::UnknownKey {
                    suggestion: Some("size")
                },
                8,
                13
            )
        );
        assert_eq!(
            errors("percoso:Musica"),
            error(
                FilterErrorKind::UnknownKey {
                    suggestion: Some("percorso")
                },
                0,
                8
            )
        );
        assert_eq!(
            errors("-zzzzz:1"),
            error(FilterErrorKind::UnknownKey { suggestion: None }, 1, 7)
        );
        let parsed = parse_search(":colon -minus", NOW, utc);
        assert_eq!(
            (parsed.errors, parsed.text.as_str()),
            (vec![], ":colon -minus"),
            "no key: text"
        );
    }

    #[test]
    fn an_empty_value_is_an_error() {
        assert_eq!(
            errors("a ext:"),
            error(
                FilterErrorKind::EmptyValue {
                    key: FilterKey::Ext
                },
                2,
                6
            )
        );
        assert_eq!(
            errors("ext:mp4,"),
            error(
                FilterErrorKind::EmptyValue {
                    key: FilterKey::Ext
                },
                8,
                8
            )
        );
    }

    #[test]
    fn bad_values_are_errors_at_the_value() {
        assert_eq!(
            errors("ext:a.b"),
            error(FilterErrorKind::BadExtension, 4, 7)
        );
        let long = format!("ext:{}", "e".repeat(17));
        assert_eq!(errors(&long), error(FilterErrorKind::BadExtension, 4, 21));
        assert_eq!(
            errors("type:video,movie"),
            error(FilterErrorKind::UnknownType, 11, 16)
        );
        assert_eq!(
            errors("attr:shiny"),
            error(FilterErrorKind::UnknownAttribute, 5, 10)
        );
    }

    #[test]
    fn a_size_needs_a_comparison_numbers_and_units() {
        for bad in [
            "big", ">1", "10B", ">1XB", ">1.2.3GB", ">-1GB", ">inf", "2GB..1GB", "1GB..", ">",
        ] {
            assert_eq!(
                errors(&format!("size:{bad}")),
                error(FilterErrorKind::BadSize, 5, 5 + bad.len()),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_date_is_a_year_a_month_or_a_day() {
        for bad in [
            "24",
            "2025-13",
            "2025-02-29",
            "31/04/2026",
            "2026/11/01",
            "<",
            "yesterday",
            "2025-1-1-1",
        ] {
            assert_eq!(
                errors(&format!("modified:{bad}")),
                error(FilterErrorKind::BadDate, 9, 9 + bad.len()),
                "{bad}"
            );
        }
    }

    #[test]
    fn an_age_is_a_comparison_a_count_and_a_unit() {
        for bad in ["7d", ">1x", ">d", ">1.5y", "<"] {
            assert_eq!(
                errors(&format!("age:{bad}")),
                error(FilterErrorKind::BadAge, 4, 4 + bad.len()),
                "{bad}"
            );
        }
    }

    #[test]
    fn the_minus_works_on_attr_and_path_only() {
        assert_eq!(
            errors("-size:>1GB"),
            error(
                FilterErrorKind::NotExcludable {
                    key: FilterKey::Size
                },
                0,
                10
            )
        );
        assert_eq!(
            errors("x -ext:tmp"),
            error(
                FilterErrorKind::NotExcludable {
                    key: FilterKey::Ext
                },
                2,
                10
            )
        );
    }

    #[test]
    fn no_comma_where_one_value_is_meant() {
        assert_eq!(
            errors("size:>1GB,<1MB"),
            error(
                FilterErrorKind::NoAlternatives {
                    key: FilterKey::Size
                },
                5,
                14
            )
        );
        assert_eq!(
            errors("attr:hidden,system"),
            error(
                FilterErrorKind::NoAlternatives {
                    key: FilterKey::Attr
                },
                5,
                18
            )
        );
    }

    #[test]
    fn an_error_leaves_the_rest_of_the_search() {
        let parsed = parse_search("sise:1GB ext:mp4 type:movie,video vacanze", NOW, utc);
        assert_eq!(parsed.errors.len(), 2);
        assert_eq!(parsed.filter.extensions, [Extension::of("x.mp4")]);
        assert_eq!(parsed.filter.categories, [FileCategory::Video]);
        assert_eq!(parsed.text, "vacanze");
    }
}
