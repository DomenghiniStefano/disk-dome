//! The Kit's written filters (`docs/slint.md` › The Kit,
//! `crates/dome-ui/ui/components/search-field/search-field.slint`: suggestions and chips): a fake parser of `key:value`
//! words behind the live SearchField of the Kit's filters section. It suggests the keys, then a key's values; a
//! complete filter becomes a chip; an unknown key, or a finished word with a wrong value, is the field's error. It also
//! holds the recent searches' field's list and drops the one the field asks to. Only with the `kit` feature; its texts
//! are the Kit's own, not translated.

use std::rc::Rc;

use diskdome_core::FileCategory;
use slint::{ComponentHandle, Image, Model, ModelRc, SharedString, VecModel};

use crate::generated::{
    Icons, KitSearchFiltersData, KitWindow, MenuEntry, MenuEntryKind, SearchFieldChip, TextJoin,
};
use crate::table_cells::UNITS;

/// Between a filter's key and its value, and between the words of the text.
const SEPARATOR: char = ':';
const SPACE: char = ' ';

/// A written filter's key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    Extension,
    Size,
    Type,
}

impl Key {
    const ALL: [Key; 3] = [Key::Extension, Key::Size, Key::Type];

    fn name(self) -> &'static str {
        match self {
            Key::Extension => "ext",
            Key::Size => "size",
            Key::Type => "type",
        }
    }

    fn from_name(name: &str) -> Option<Key> {
        Key::ALL
            .into_iter()
            .find(|key| key.name().eq_ignore_ascii_case(name))
    }

    /// The title over its values in the list.
    fn title(self) -> &'static str {
        match self {
            Key::Extension => "Extensions",
            Key::Size => "Sizes",
            Key::Type => "File types",
        }
    }

    /// The key's suggestion's hint: what it filters, with an example.
    fn hint(self) -> &'static str {
        match self {
            Key::Extension => "extension, ext:mp4",
            Key::Size => "size, size:>1GB",
            Key::Type => "file type, type:video",
        }
    }

    fn icon(self, icons: &Icons) -> Image {
        match self {
            Key::Extension => icons.get_file(),
            Key::Size => icons.get_hard_drive(),
            Key::Type => icons.get_layers(),
        }
    }

    /// The values suggested after the key; others may be written too (`accepts`).
    fn values(self) -> Vec<&'static str> {
        match self {
            Key::Extension => vec!["iso", "jpg", "mkv", "mp4", "pdf", "png", "zip"],
            Key::Size => vec![">100MB", ">1GB", ">10GB", "<1MB"],
            Key::Type => FileCategory::ALL
                .iter()
                .map(|category| category.name())
                .collect(),
        }
    }

    fn accepts(self, value: &str) -> bool {
        match self {
            Key::Extension => !value.is_empty() && value.chars().all(char::is_alphanumeric),
            Key::Size => is_size(value),
            Key::Type => FileCategory::ALL
                .iter()
                .any(|category| category.name().eq_ignore_ascii_case(value)),
        }
    }

    /// Why a value is wrong, and what to write instead.
    fn wants(self) -> String {
        match self {
            Key::Extension => "\"ext:\" wants an extension, such as ext:mp4".to_owned(),
            Key::Size => "\"size:\" wants a size, such as size:>1GB or size:<100MB".to_owned(),
            Key::Type => format!("\"type:\" is one of {}", Key::Type.values().join(", ")),
        }
    }
}

/// `>1GB`, `<100MB`, `2.5TB`: an optional comparison, a number, a unit.
fn is_size(value: &str) -> bool {
    let number = value.strip_prefix(['<', '>']).unwrap_or(value);
    let digits = number.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let unit = &number[digits.len()..];
    !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit() || c == '.')
        && digits.parse::<f64>().is_ok()
        && UNITS.iter().any(|known| known.eq_ignore_ascii_case(unit))
}

/// The text up to its last word (with the space before it), and that word.
fn last_word(text: &str) -> (&str, &str) {
    let at = text
        .rfind(SPACE)
        .map_or(0, |space| space + SPACE.len_utf8());
    text.split_at(at)
}

/// A word `key:value` with a known key and a value it accepts, written with the key in lower case.
fn filter(word: &str) -> Option<String> {
    let (name, value) = word.split_once(SEPARATOR)?;
    let key = Key::from_name(name)?;
    key.accepts(value)
        .then(|| format!("{}{SEPARATOR}{value}", key.name()))
}

/// What the list under the field offers for the word being typed: the keys it starts, then a key's values.
#[derive(Debug, PartialEq, Eq)]
struct Suggestion {
    /// The word that replaces the typed one: a key (`ext:`) or a whole filter (`ext:mp4`).
    word: String,
    /// The key it belongs to, for its icon; none on a value.
    key: Option<Key>,
    hint: &'static str,
}

/// The list's title, then its suggestions; empty when nothing matches.
fn suggest(text: &str) -> (&'static str, Vec<Suggestion>) {
    let (_, word) = last_word(text);
    if word.is_empty() {
        return ("", Vec::new());
    }
    match word.split_once(SEPARATOR) {
        None => {
            let keys = Key::ALL
                .into_iter()
                .filter(|key| starts_with(key.name(), word))
                .map(|key| Suggestion {
                    word: format!("{}{SEPARATOR}", key.name()),
                    key: Some(key),
                    hint: key.hint(),
                })
                .collect();
            ("Filters", keys)
        }
        Some((name, value)) => {
            let Some(key) = Key::from_name(name) else {
                return ("", Vec::new());
            };
            let values = key
                .values()
                .into_iter()
                .filter(|known| starts_with(known, value))
                .map(|known| Suggestion {
                    word: format!("{}{SEPARATOR}{known}", key.name()),
                    key: None,
                    hint: "",
                })
                .collect();
            (key.title(), values)
        }
    }
}

fn starts_with(known: &str, typed: &str) -> bool {
    known.len() >= typed.len()
        && known.is_char_boundary(typed.len())
        && known[..typed.len()].eq_ignore_ascii_case(typed)
}

/// A suggestion chosen: a key replaces the typed word and waits for its value; a whole filter becomes a chip and
/// leaves the rest of the text.
fn choose(text: &str, word: &str) -> (String, Option<String>) {
    let (before, _) = last_word(text);
    if word.ends_with(SEPARATOR) {
        (format!("{before}{word}"), None)
    } else {
        (before.trim_end().to_owned(), Some(word.to_owned()))
    }
}

/// Space or Enter after a complete filter: the chip, and the text without it.
fn request(text: &str) -> Option<(String, String)> {
    let (before, word) = last_word(text);
    filter(word).map(|chip| (before.trim_end().to_owned(), chip))
}

/// The field's error: an unknown key as soon as its `:` is typed, a wrong value once its word is finished.
fn problem(text: &str) -> String {
    let words: Vec<&str> = text.split(SPACE).collect();
    let last = words.len().saturating_sub(1);
    for (at, word) in words.iter().enumerate() {
        let Some((name, value)) = word.split_once(SEPARATOR) else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        match Key::from_name(name) {
            None => {
                let keys: Vec<String> = Key::ALL
                    .iter()
                    .map(|key| format!("{}{SEPARATOR}", key.name()))
                    .collect();
                return format!(
                    "\"{name}{SEPARATOR}\" is not a filter: use {}",
                    keys.join(", ")
                );
            }
            Some(key) if at < last && !key.accepts(value) => return key.wants(),
            Some(_) => {}
        }
    }
    String::new()
}

/// What the field searched for: its chips, then its text, `join` between them (`TextJoin.dot`).
fn searched(chips: &[String], text: &str, join: &str) -> String {
    let text = text.trim();
    let quoted = (!text.is_empty()).then(|| format!("\"{text}\""));
    chips
        .iter()
        .cloned()
        .chain(quoted)
        .collect::<Vec<_>>()
        .join(join)
}

fn chip_of(text: &str, icons: &Icons) -> SearchFieldChip {
    let key = text
        .split_once(SEPARATOR)
        .and_then(|(name, _)| Key::from_name(name));
    SearchFieldChip {
        text: SharedString::from(text),
        icon: key.map(|key| key.icon(icons)).unwrap_or_default(),
        ..Default::default()
    }
}

fn entries(text: &str, icons: &Icons) -> Vec<MenuEntry> {
    let (title, suggestions) = suggest(text);
    if suggestions.is_empty() {
        return Vec::new();
    }
    let title = MenuEntry {
        kind: MenuEntryKind::Section,
        label: SharedString::from(title),
        ..Default::default()
    };
    std::iter::once(title)
        .chain(suggestions.into_iter().map(|suggestion| {
            MenuEntry {
                id: SharedString::from(suggestion.word.as_str()),
                label: SharedString::from(suggestion.word),
                hint: SharedString::from(suggestion.hint),
                icon: suggestion
                    .key
                    .map(|key| key.icon(icons))
                    .unwrap_or_default(),
                ..Default::default()
            }
        }))
        .collect()
}

/// The recent searches' field's list when the Kit opens, newest first.
const RECENT: [&str; 3] = ["holiday", "ext:mp4 size:>1GB", "node_modules"];

/// The row at `index` (a chip, a recent search), taken out of the model; none past its end.
fn take<T: Clone + 'static>(rows: &VecModel<T>, index: i32) -> Option<T> {
    let index = usize::try_from(index)
        .ok()
        .filter(|&index| index < rows.row_count())?;
    Some(rows.remove(index))
}

pub fn install(kit: &KitWindow) {
    let data = kit.global::<KitSearchFiltersData>();
    let chips = Rc::new(VecModel::<SearchFieldChip>::default());
    data.set_chips(ModelRc::from(chips.clone()));

    let recent = Rc::new(VecModel::from(RECENT.map(SharedString::from).to_vec()));
    data.set_recent(ModelRc::from(recent.clone()));
    data.on_recent_removed(move |index| {
        take(&recent, index);
    });

    let weak = kit.as_weak();
    data.on_suggestions(move |text| {
        let Some(kit) = weak.upgrade() else {
            return ModelRc::default();
        };
        ModelRc::new(VecModel::from(entries(&text, &kit.global::<Icons>())))
    });
    data.on_problem(|text| SharedString::from(problem(&text)));

    let (weak, model) = (kit.as_weak(), chips.clone());
    data.on_choose(move |word| {
        let Some(kit) = weak.upgrade() else {
            return;
        };
        let data = kit.global::<KitSearchFiltersData>();
        let (text, chip) = choose(&data.get_text(), &word);
        if let Some(chip) = chip {
            model.push(chip_of(&chip, &kit.global::<Icons>()));
        }
        data.set_text(SharedString::from(text));
    });

    let (weak, model) = (kit.as_weak(), chips.clone());
    data.on_chip_requested(move |text| {
        let Some(kit) = weak.upgrade() else {
            return false;
        };
        let Some((rest, chip)) = request(&text) else {
            return false;
        };
        model.push(chip_of(&chip, &kit.global::<Icons>()));
        kit.global::<KitSearchFiltersData>()
            .set_text(SharedString::from(rest));
        true
    });

    let model = chips.clone();
    data.on_chip_removed(move |index| {
        take(&model, index);
    });

    // A click puts the filter back at the text's end, to edit it.
    let (weak, model) = (kit.as_weak(), chips.clone());
    data.on_chip_clicked(move |index| {
        let (Some(kit), Some(chip)) = (weak.upgrade(), take(&model, index)) else {
            return;
        };
        let data = kit.global::<KitSearchFiltersData>();
        let text = data.get_text();
        let text = [text.trim(), chip.text.as_str()].join(" ");
        data.set_text(SharedString::from(text.trim_start()));
    });

    let model = chips.clone();
    data.on_chips_cleared(move || model.set_vec(Vec::new()));

    let (weak, model) = (kit.as_weak(), chips);
    data.on_search(move |text| {
        let Some(kit) = weak.upgrade() else {
            return;
        };
        let chips: Vec<String> = model.iter().map(|chip| chip.text.to_string()).collect();
        kit.global::<KitSearchFiltersData>()
            .set_searched(SharedString::from(searched(
                &chips,
                &text,
                &kit.global::<TextJoin>().get_dot(),
            )));
    });
}

#[cfg(test)]
mod tests {
    use super::{Key, choose, filter, is_size, last_word, problem, request, searched, suggest};

    /// `TextJoin.dot`, as the Kit hands it.
    const DOT: &str = " · ";

    fn words(text: &str) -> Vec<String> {
        suggest(text).1.into_iter().map(|s| s.word).collect()
    }

    #[test]
    fn the_last_word_is_after_the_last_space() {
        assert_eq!(last_word("holiday ext:mp"), ("holiday ", "ext:mp"));
        assert_eq!(last_word("ext"), ("", "ext"));
        assert_eq!(last_word("holiday "), ("holiday ", ""));
    }

    #[test]
    fn keys_then_values_are_suggested() {
        assert!(words("").is_empty(), "nothing typed, no list");
        assert_eq!(words("s"), ["size:"]);
        assert_eq!(words("holiday T"), ["type:"], "the last word, any case");
        assert_eq!(suggest("e").0, "Filters");
        assert_eq!(words("ext:m"), ["ext:mkv", "ext:mp4"]);
        assert_eq!(suggest("ext:m").0, "Extensions");
        assert_eq!(
            words("type:"),
            Key::Type
                .values()
                .iter()
                .map(|v| format!("type:{v}"))
                .collect::<Vec<_>>()
        );
        assert!(words("sise:").is_empty(), "an unknown key has no values");
        assert!(words("zzz").is_empty());
    }

    #[test]
    fn a_key_waits_for_its_value_and_a_value_makes_a_chip() {
        assert_eq!(
            choose("holiday e", "ext:"),
            ("holiday ext:".to_owned(), None)
        );
        assert_eq!(
            choose("holiday ext:m", "ext:mp4"),
            ("holiday".to_owned(), Some("ext:mp4".to_owned()))
        );
    }

    #[test]
    fn a_complete_filter_is_a_known_key_and_an_accepted_value() {
        assert_eq!(filter("EXT:mp4").as_deref(), Some("ext:mp4"));
        assert_eq!(filter("size:>1GB").as_deref(), Some("size:>1GB"));
        assert_eq!(filter("type:Video").as_deref(), Some("type:Video"));
        assert_eq!(filter("ext:"), None);
        assert_eq!(filter("type:movie"), None);
        assert_eq!(filter("sise:1GB"), None);
        assert_eq!(filter("holiday"), None);
        assert_eq!(
            request("holiday size:<100mb"),
            Some(("holiday".to_owned(), "size:<100mb".to_owned()))
        );
        assert_eq!(request("holiday size:"), None);
    }

    #[test]
    fn a_size_is_a_comparison_a_number_and_a_unit() {
        for good in [">1GB", "<100MB", "2.5TB", "10kb", "1B"] {
            assert!(is_size(good), "{good}");
        }
        for bad in [
            "", ">", "GB", ">1", "1XB", "1.2.3GB", "inf", ">-1GB", "1 GB",
        ] {
            assert!(!is_size(bad), "{bad}");
        }
    }

    #[test]
    fn an_unknown_key_at_once_a_wrong_value_once_finished() {
        assert_eq!(problem("holiday"), "");
        assert_eq!(
            problem("size:>1"),
            "",
            "a value being typed is not wrong yet"
        );
        assert_eq!(
            problem("sise:"),
            "\"sise:\" is not a filter: use ext:, size:, type:"
        );
        assert_eq!(problem("size:big holiday"), Key::Size.wants());
        assert_eq!(problem("type:movie "), Key::Type.wants());
        assert_eq!(problem(":colon"), "", "a word without a key is text");
    }

    #[test]
    fn the_search_says_the_chips_then_the_text() {
        let chips = ["ext:mp4".to_owned(), "size:>1GB".to_owned()];
        assert_eq!(
            searched(&chips, " holiday ", DOT),
            "ext:mp4 · size:>1GB · \"holiday\""
        );
        assert_eq!(searched(&chips, "", DOT), "ext:mp4 · size:>1GB");
        assert_eq!(searched(&[], "", DOT), "");
    }
}
