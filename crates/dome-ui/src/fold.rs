//! Text folded as a search compares it (§ 6.19: case and accents do not matter): the menus' and the table's
//! type-ahead ([`crate::typeahead`]), the searchable Select ([`crate::select::matches`]) and the app's own searches.

/// A text as a search compares it: lowercase, its accents dropped, so «e» finds «Èxtra» and «perche» finds «perché».
/// shortcut: Latin-1's accented letters and the combining accents only (Italian, French, German, Spanish,
/// Portuguese); a full fold (`unicode-normalization`'s NFD) when a language outside them needs it.
pub fn fold(text: &str) -> String {
    folded(text).collect()
}

/// [`fold`]'s characters one by one, so a comparison stops at the first that differs and copies nothing. Each
/// character is folded on its own, so a text can be folded in pieces (`crate::table_typeahead`).
pub(crate) fn folded(text: &str) -> impl Iterator<Item = char> + '_ {
    text.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| !COMBINING_ACCENTS.contains(c))
        .map(base_letter)
}

/// Whether `text`, folded, starts with `search` (already folded).
pub(crate) fn folded_starts_with(text: &str, search: &str) -> bool {
    let mut letters = folded(text);
    search.chars().all(|c| letters.next() == Some(c))
}

/// Unicode's block of combining diacritical marks: an accent written after its letter.
const COMBINING_ACCENTS: std::ops::RangeInclusive<char> = '\u{0300}'..='\u{036F}';

/// A lowercase Latin-1 letter without its accent; any other character as it is.
fn base_letter(c: char) -> char {
    match c {
        'à'..='å' => 'a',
        'ç' => 'c',
        'è'..='ë' => 'e',
        'ì'..='ï' => 'i',
        'ñ' => 'n',
        'ò'..='ö' | 'ø' => 'o',
        'ù'..='ü' => 'u',
        'ý' | 'ÿ' => 'y',
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::{fold, folded, folded_starts_with};

    /// A name compared as it is folded: the same answer as folding it whole.
    #[test]
    fn a_folded_prefix_is_found_without_a_copy() {
        assert!(folded_starts_with("Perché.txt", "perche"));
        assert!(!folded_starts_with("Perché.txt", "perchex"));
        assert!(
            !folded_starts_with("Pe", "perche"),
            "a name shorter than the search"
        );
        assert_eq!(folded("Èxtra").next(), Some('e'));
        assert_eq!(folded("").next(), None);
    }

    #[test]
    fn fold_drops_case_and_accents() {
        assert_eq!(fold("Perché"), "perche");
        assert_eq!(fold("ÀÉÎÕÜÇÑ"), "aeioucn");
        assert_eq!(fold("e\u{0301}"), "e", "a combining accent goes too");
        assert_eq!(
            fold("Straße"),
            "straße",
            "a letter that is not an accented one stays"
        );
    }
}
