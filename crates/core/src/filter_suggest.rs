//! The list under the search field while a written filter is typed (`docs/screens.md` § 6.6, Suggestions): the keys
//! with an example, then the values really on the drive (extensions and categories with their totals, the owners, the
//! attributes) and common sizes and ages. Structured data: the interface words and draws each entry.

use std::ops::Range;

use crate::filter_parse::{
    ATTRIBUTES, ITALIAN_TYPES, KEY_END, KEYS, QUOTE, WITHOUT, alternatives, key_named, words,
};
use crate::filter_written::quoted;
use crate::{Attribute, FileCategory, FilterKey, Stats, Totals};

/// The most values offered for one key: the list stays one glance long.
const MAX_VALUES: usize = 8;
/// The Filters panel's sizes (§ 6.6, File size), as `size:` writes them.
const COMMON_SIZES: [&str; 4] = [">100MB", ">1GB", ">10GB", "<1MB"];
/// A week, a month, a year and five years.
const COMMON_AGES: [&str; 4] = ["<7d", "<1m", ">1y", ">5y"];

/// One entry of the list: the bytes of the field's text it replaces and what goes in their place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    /// The key being typed (after a minus), or the value after the colon or the last comma, up to the cursor.
    pub replace: Range<usize>,
    /// `size:` for a key, `mp4` for a value.
    pub text: String,
    pub kind: SuggestionKind,
}

/// What a suggestion is, for the interface to draw beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuggestionKind {
    /// A key, with an example of its use.
    Key {
        key: FilterKey,
        example: &'static str,
    },
    /// An extension on the drive, with its files' totals.
    Extension(Totals),
    /// A category with files on the drive (named in English or Italian, as typed).
    Category {
        category: FileCategory,
        totals: Totals,
    },
    Attribute(Attribute),
    Owner,
    /// A common size or age.
    Common,
}

impl FilterKey {
    /// The first example of the key in § 6.6's table.
    fn example(self) -> &'static str {
        match self {
            FilterKey::Ext => "ext:mp4,mkv",
            FilterKey::Type => "type:video",
            FilterKey::Size => "size:>1GB",
            FilterKey::Modified => "modified:2025",
            FilterKey::Age => "age:>1y",
            FilterKey::Attr => "attr:hidden",
            FilterKey::Owner => "owner:SYSTEM",
            FilterKey::Path => "path:Downloads",
        }
    }
}

/// What to offer for the word that ends at byte `cursor` of `input`: the keys it starts, or the values of its key that
/// start like its last alternative. `stats` are the drive's (or what the filters let through), `owners` the drive's
/// owners by name. Nothing for a name, an unknown key, or a cursor inside a character.
pub fn suggest(input: &str, cursor: usize, stats: &Stats, owners: &[String]) -> Vec<Suggestion> {
    let Some(before) = input.get(..cursor) else {
        return Vec::new();
    };
    let start = words(before)
        .last()
        .filter(|&&(at, word)| at + word.len() == cursor)
        .map_or(cursor, |&(at, _)| at);
    let excluded = before[start..].starts_with(WITHOUT);
    let body_at = start + if excluded { WITHOUT.len_utf8() } else { 0 };
    let body = &before[body_at..];
    let Some((name, value)) = body.split_once(KEY_END) else {
        return keys(body, body_at..cursor, excluded);
    };
    let Some(key) = key_named(name).filter(|key| !excluded || key.excludable()) else {
        return Vec::new();
    };
    let last = alternatives(value).last().copied().unwrap_or_default();
    let replace = cursor - last.len()..cursor;
    let prefix = last.replace(QUOTE, "").to_lowercase();
    values(key, &prefix, stats, owners)
        .into_iter()
        .take(MAX_VALUES)
        .map(|(text, kind)| Suggestion {
            replace: replace.clone(),
            text,
            kind,
        })
        .collect()
}

/// The keys whose name starts with `typed`, each once, written as the first name that does (English before Italian).
fn keys(typed: &str, replace: Range<usize>, excluded: bool) -> Vec<Suggestion> {
    let typed = typed.to_lowercase();
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for &(name, key) in &KEYS {
        if seen.contains(&key) || !name.starts_with(&typed) || (excluded && !key.excludable()) {
            continue;
        }
        seen.push(key);
        out.push(Suggestion {
            replace: replace.clone(),
            text: format!("{name}{KEY_END}"),
            kind: SuggestionKind::Key {
                key,
                example: key.example(),
            },
        });
    }
    out
}

/// The values of `key` that start with `prefix` (lower case), most useful first.
fn values(
    key: FilterKey,
    prefix: &str,
    stats: &Stats,
    owners: &[String],
) -> Vec<(String, SuggestionKind)> {
    match key {
        FilterKey::Ext => stats
            .extensions
            .iter()
            .filter(|row| {
                let ext = row.extension.as_str();
                row.totals.files > 0 && !ext.is_empty() && ext.starts_with(prefix)
            })
            .map(|row| {
                let ext = row.extension.as_str().to_owned();
                (ext, SuggestionKind::Extension(row.totals))
            })
            .collect(),
        FilterKey::Type => FileCategory::ALL
            .into_iter()
            .filter(|&category| stats.category(category).files > 0)
            .filter_map(|category| {
                let italian = ITALIAN_TYPES
                    .iter()
                    .find(|&&(_, c)| c == category)
                    .map(|&(name, _)| name);
                let name = [Some(category.name()), italian]
                    .into_iter()
                    .flatten()
                    .find(|name| name.starts_with(prefix))?;
                let totals = stats.category(category);
                Some((
                    name.to_owned(),
                    SuggestionKind::Category { category, totals },
                ))
            })
            .collect(),
        FilterKey::Attr => ATTRIBUTES
            .iter()
            .filter(|&&(name, _)| name.starts_with(prefix))
            .map(|&(name, a)| (name.to_owned(), SuggestionKind::Attribute(a)))
            .collect(),
        FilterKey::Owner => owners
            .iter()
            .filter(|owner| owner.to_lowercase().starts_with(prefix))
            .map(|owner| (quoted(owner), SuggestionKind::Owner))
            .collect(),
        FilterKey::Size => common(&COMMON_SIZES, prefix),
        FilterKey::Age => common(&COMMON_AGES, prefix),
        // Any date or folder can be written: nothing to pick from.
        FilterKey::Modified | FilterKey::Path => Vec::new(),
    }
}

fn common(values: &[&str], prefix: &str) -> Vec<(String, SuggestionKind)> {
    values
        .iter()
        .filter(|value| value.to_lowercase().starts_with(prefix))
        .map(|&value| (value.to_owned(), SuggestionKind::Common))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Suggestion, SuggestionKind, suggest};
    use crate::stats::ExtensionRow;
    use crate::{Attribute, Extension, FileCategory, FilterKey, Stats, Totals};

    fn totals(files: u64, size: u64) -> Totals {
        Totals {
            files,
            size,
            alloc: size,
        }
    }

    /// Videos (`mp4`, `mkv`), a document (`md`) and an image (`png`), the largest first.
    fn drive() -> Stats {
        let row = |ext: &str, category, files, size| ExtensionRow {
            extension: Extension::of(&format!(".{ext}")),
            category,
            totals: totals(files, size),
        };
        let mut categories = [Totals::default(); 12];
        categories[FileCategory::Video as usize] = totals(3, 900);
        categories[FileCategory::Document as usize] = totals(1, 50);
        categories[FileCategory::Image as usize] = totals(1, 10);
        Stats {
            extensions: vec![
                row("mp4", FileCategory::Video, 2, 800),
                row("mkv", FileCategory::Video, 1, 100),
                row("md", FileCategory::Document, 1, 50),
                row("png", FileCategory::Image, 1, 10),
            ],
            categories,
        }
    }

    fn texts(input: &str) -> Vec<String> {
        suggest(input, input.len(), &drive(), &[])
            .into_iter()
            .map(|s| s.text)
            .collect()
    }

    #[test]
    fn a_new_word_offers_every_key_with_an_example() {
        let all = suggest("vacanze ", 8, &drive(), &[]);
        let keys: Vec<&str> = all.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(
            keys,
            [
                "ext:",
                "type:",
                "size:",
                "modified:",
                "age:",
                "attr:",
                "owner:",
                "path:"
            ]
        );
        assert_eq!(all[2].replace, 8..8);
        assert_eq!(
            all[2].kind,
            SuggestionKind::Key {
                key: FilterKey::Size,
                example: "size:>1GB"
            }
        );
    }

    #[test]
    fn a_started_key_offers_the_keys_it_starts_in_english_or_italian() {
        let s = suggest("foto S", 6, &drive(), &[]);
        assert_eq!(s.len(), 1);
        assert_eq!((s[0].text.as_str(), s[0].replace.clone()), ("size:", 5..6));
        assert_eq!(texts("pe"), ["percorso:"]);
        assert_eq!(texts("-"), ["attr:", "path:"], "only keys a minus works on");
        assert!(texts("vac").is_empty(), "a name");
    }

    #[test]
    fn extensions_come_from_the_drive_largest_first() {
        let s = suggest("ext:mp4,m", 9, &drive(), &[]);
        let found: Vec<(&str, SuggestionKind)> =
            s.iter().map(|s| (s.text.as_str(), s.kind)).collect();
        assert_eq!(
            found,
            [
                ("mp4", SuggestionKind::Extension(totals(2, 800))),
                ("mkv", SuggestionKind::Extension(totals(1, 100))),
                ("md", SuggestionKind::Extension(totals(1, 50))),
            ]
        );
        assert!(
            s.iter().all(|s| s.replace == (8..9)),
            "the last alternative"
        );
    }

    #[test]
    fn categories_with_files_in_the_language_typed() {
        assert_eq!(texts("type:"), ["video", "image", "document"]);
        assert_eq!(
            suggest("tipo:IMM", 8, &drive(), &[]),
            [Suggestion {
                replace: 5..8,
                text: "immagini".to_owned(),
                kind: SuggestionKind::Category {
                    category: FileCategory::Image,
                    totals: totals(1, 10)
                }
            }]
        );
        assert!(texts("type:audio").is_empty(), "no audio on the drive");
    }

    #[test]
    fn attributes_owners_sizes_and_ages() {
        let s = suggest("-attr:s", 7, &drive(), &[]);
        let attributes: Vec<SuggestionKind> = s.iter().map(|s| s.kind).collect();
        assert_eq!(
            attributes,
            [
                SuggestionKind::Attribute(Attribute::System),
                SuggestionKind::Attribute(Attribute::Sparse)
            ]
        );
        let owners = [r"NT AUTHORITY\SYSTEM".to_owned(), "stefa".to_owned()];
        let s = suggest("owner:nt", 8, &drive(), &owners);
        assert_eq!(s.len(), 1);
        assert_eq!(
            s[0].text, r#""NT AUTHORITY\SYSTEM""#,
            "quoted: it holds a space"
        );
        assert_eq!(texts("size:>1"), [">100MB", ">1GB", ">10GB"]);
        assert_eq!(texts("età:>"), [">1y", ">5y"]);
    }

    #[test]
    fn nothing_for_a_key_without_values_an_unknown_key_or_a_bad_cursor() {
        assert!(texts("modified:20").is_empty());
        assert!(texts("zzz:a").is_empty());
        assert!(
            texts("-size:>").is_empty(),
            "the minus does not work on size"
        );
        assert!(suggest("età", 3, &drive(), &[]).is_empty(), "inside «à»");
        assert!(suggest("ext", 9, &drive(), &[]).is_empty(), "past the end");
        assert_eq!(
            suggest("ext:mp4 x", 5, &drive(), &[])[0].replace,
            4..5,
            "up to the cursor"
        );
    }
}
