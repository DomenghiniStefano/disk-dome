//! The name search (`docs/screens.md` § 6.6, Search): the words of the search field, or a regular expression, matched
//! against an entry's name with the `SearchField`'s two toggles, match case and regular expression. Names are matched
//! as the bytes the tree stores, so no name is decoded or copied.

use std::ops::Range;

use regex::bytes::{Regex, RegexBuilder};
use regex_syntax::ast::Span;
use regex_syntax::ast::parse::Parser;
use regex_syntax::hir::translate::TranslatorBuilder;

use crate::filter_parse::{QUOTE, words};

/// How the search field's text is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchMode {
    /// Every word must be in the name; a word with `*` (any run) or `?` (one character) must be the whole name, as
    /// File Explorer's search reads them. A double-quoted phrase is one word.
    Words,
    /// A regular expression found anywhere in the name.
    Regex,
}

/// Whether letter case counts: the search field's «Match case» toggle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Case {
    /// Case ignored, Unicode-aware (`città` finds `CITTÀ`).
    Ignore,
    /// Case must match.
    Match,
}

/// Why a regular expression cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameQueryErrorKind {
    /// Not a regular expression (an unclosed group, a repetition of nothing, an unknown escape…).
    Syntax,
    /// Valid, but larger than the regular expression engine accepts.
    TooLarge,
}

/// A regular expression that cannot be used, and where: byte offsets into the text given to [`NameQuery::new`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameQueryError {
    pub kind: NameQueryErrorKind,
    pub span: Range<usize>,
}

/// A name search, compiled once and matched against every name of a filter recompute.
#[derive(Debug, Clone)]
pub struct NameQuery {
    text: String,
    mode: MatchMode,
    case: Case,
    /// One per word (all must match), or the one regular expression.
    patterns: Vec<Pattern>,
}

/// A compiled word or regular expression, and the plain test that replaces the engine where the two agree.
#[derive(Debug, Clone)]
struct Pattern {
    regex: Regex,
    suffix: Option<Suffix>,
}

/// A word that is `*` and plain text, as `*.mp4`: the end of the name compared byte by byte, which the engine, held
/// to the whole name, must reach by reading all of it. Ignoring case it holds only for ASCII text, and answers only on
/// an ASCII end: Unicode folding brings non-ASCII letters to ASCII ones (the Kelvin sign to `k`), which only the engine
/// knows.
#[derive(Debug, Clone)]
struct Suffix {
    text: Box<[u8]>,
    case: Case,
}

/// Two queries are the same search when written the same way: the compiled patterns follow from it.
impl PartialEq for NameQuery {
    fn eq(&self, other: &Self) -> bool {
        (&self.text, self.mode, self.case) == (&other.text, other.mode, other.case)
    }
}

impl Eq for NameQuery {}

impl NameQuery {
    /// The search for `text` read in `mode`, letter case counted as `case` says. Empty text matches every name.
    pub fn new(text: &str, mode: MatchMode, case: Case) -> Result<Self, NameQueryError> {
        let sources: Vec<(String, Option<Suffix>)> = match mode {
            MatchMode::Words => words(text)
                .into_iter()
                .map(|(_, word)| {
                    let word = word.replace(QUOTE, "");
                    (word_pattern(&word), Suffix::of_word(&word, case))
                })
                .collect(),
            MatchMode::Regex => {
                check_syntax(text, case)?;
                vec![(text.to_owned(), None)]
            }
        };
        let patterns = sources
            .into_iter()
            .map(|(source, suffix)| {
                let regex = RegexBuilder::new(&source)
                    .case_insensitive(case == Case::Ignore)
                    .build()?;
                Ok(Pattern { regex, suffix })
            })
            .collect::<Result<Vec<_>, regex::Error>>()
            // The syntax is checked above and the words are escaped: what is left is the engine's size limit.
            .map_err(|_| NameQueryError {
                kind: NameQueryErrorKind::TooLarge,
                span: 0..text.len(),
            })?;
        Ok(Self {
            text: text.to_owned(),
            mode,
            case,
            patterns,
        })
    }

    /// The text as given, for the written filters.
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn mode(&self) -> MatchMode {
        self.mode
    }

    pub fn case(&self) -> Case {
        self.case
    }

    pub fn matches(&self, name: &str) -> bool {
        self.matches_bytes(name.as_bytes())
    }

    /// As [`NameQuery::matches`], on a name as the tree stores it.
    pub(crate) fn matches_bytes(&self, name: &[u8]) -> bool {
        self.patterns.iter().all(|pattern| {
            pattern
                .suffix
                .as_ref()
                .and_then(|suffix| suffix.ends(name))
                .unwrap_or_else(|| pattern.regex.is_match(name))
        })
    }
}

impl Suffix {
    /// The plain test of `word`, if it has one: `*` and text without wildcards; ignoring case, ASCII text only.
    fn of_word(word: &str, case: Case) -> Option<Self> {
        let text = word.strip_prefix('*')?;
        (!text.contains(['*', '?']) && (case == Case::Match || text.is_ascii())).then(|| Self {
            text: text.as_bytes().into(),
            case,
        })
    }

    /// Whether `name` ends with the text, or `None` when only the engine can tell.
    fn ends(&self, name: &[u8]) -> Option<bool> {
        let text = &*self.text;
        // Each character of the text matches one of the name's, of at least one byte: a shorter name cannot match.
        let Some(start) = name.len().checked_sub(text.len()) else {
            return Some(false);
        };
        let end = &name[start..];
        match self.case {
            Case::Match => Some(end == text),
            Case::Ignore => end.is_ascii().then(|| end.eq_ignore_ascii_case(text)),
        }
    }
}

/// The pattern of one word: found anywhere in the name, or, with a wildcard, the whole name.
fn word_pattern(word: &str) -> String {
    if !word.contains(['*', '?']) {
        return regex::escape(word);
    }
    let mut pattern = String::from("^");
    for c in word.chars() {
        match c {
            '*' => pattern.push_str(".*"),
            '?' => pattern.push('.'),
            c => pattern.push_str(&regex::escape(c.encode_utf8(&mut [0; 4]))),
        }
    }
    pattern.push('$');
    pattern
}

/// Parses `text` as the regular expression engine will, to say where it is wrong: the engine's own error has no span.
fn check_syntax(text: &str, case: Case) -> Result<(), NameQueryError> {
    let syntax = |span: &Span| NameQueryError {
        kind: NameQueryErrorKind::Syntax,
        span: span.start.offset..span.end.offset,
    };
    let ast = Parser::new().parse(text).map_err(|e| syntax(e.span()))?;
    // Not UTF-8 only: names are matched as bytes, as `regex::bytes` reads them.
    TranslatorBuilder::new()
        .case_insensitive(case == Case::Ignore)
        .utf8(false)
        .build()
        .translate(text, &ast)
        .map_err(|e| syntax(e.span()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Case, MatchMode, NameQuery, NameQueryError, NameQueryErrorKind};
    use crate::testing::words;

    #[test]
    fn every_word_must_be_in_the_name_case_ignored() {
        let q = words("vacanze  MARE");
        assert!(q.matches("Foto vacanze al mare 2025.jpg"));
        assert!(!q.matches("vacanze in montagna.jpg"), "both words");
        assert!(words("").matches("anything"), "no word: every name");
    }

    #[test]
    fn a_wildcard_word_is_the_whole_name() {
        let q = words("*.psd");
        assert!(q.matches("cover.PSD"));
        assert!(!q.matches("cover.psd.bak"), "the whole name");
        let one = words("IMG_????.jpg");
        assert!(one.matches("img_0042.jpg"));
        assert!(
            one.matches("IMG_ÀÈÌÒ.jpg"),
            "? is one character, not one byte"
        );
        assert!(!one.matches("IMG_042.jpg"));
        assert!(
            words("a+b(1).txt").matches("a+b(1).txt"),
            "no regex syntax in words"
        );
    }

    #[test]
    fn a_quoted_phrase_is_one_word() {
        let q = words("\"al mare\"");
        assert!(q.matches("vacanze al mare.jpg"));
        assert!(!q.matches("mare al tramonto.jpg"));
    }

    #[test]
    fn match_case_and_non_ascii_case() {
        let exact = NameQuery::new("Città", MatchMode::Words, Case::Match).expect("words");
        assert!(exact.matches("Città.txt"));
        assert!(!exact.matches("CITTÀ.txt"));
        assert!(words("città").matches("CITTÀ.txt"), "Unicode case folding");
    }

    #[test]
    fn a_star_and_plain_text_is_the_end_of_the_name() {
        let q = words("*.MP4");
        assert!(q.matches("x.mp4") && q.matches(".mp4"));
        assert!(!q.matches("x.mp4.bak") && !q.matches("mp4"));
        assert!(words("*").matches("anything"));
        let cased = NameQuery::new("*.MP4", MatchMode::Words, Case::Match).expect("words");
        assert!(cased.matches("x.MP4") && !cased.matches("x.mp4"));
    }

    #[test]
    fn a_non_ascii_end_is_left_to_the_engine() {
        // The Kelvin sign folds to `k`, the long s to `s`: a byte test cannot see it, the engine does.
        assert!(words("*.ks").matches("a.\u{212A}\u{17F}"));
        assert!(!words("*.ks").matches("a.\u{212A}x"));
        assert!(words("*À").matches("città"), "non-ASCII text");
        assert!(
            words("*\u{212A}").matches("book"),
            "non-ASCII text on an ASCII end"
        );
        let cased = NameQuery::new("*à", MatchMode::Words, Case::Match).expect("words");
        assert!(cased.matches("città") && !cased.matches("CITTÀ"));
    }

    #[test]
    fn a_regular_expression_is_found_anywhere() {
        let q = NameQuery::new(r"^IMG_\d{4}\.(jpe?g|png)$", MatchMode::Regex, Case::Ignore)
            .expect("valid");
        assert!(q.matches("img_2025.JPEG"));
        assert!(!q.matches("img_25.jpg"));
        let cased = NameQuery::new("Rep", MatchMode::Regex, Case::Match).expect("valid");
        assert!(cased.matches("Report.pdf") && !cased.matches("report.pdf"));
    }

    #[test]
    fn an_invalid_regular_expression_is_a_code_with_a_span() {
        assert_eq!(
            NameQuery::new("a(b", MatchMode::Regex, Case::Ignore),
            Err(NameQueryError {
                kind: NameQueryErrorKind::Syntax,
                span: 1..2
            }),
            "the unclosed parenthesis"
        );
        let err = NameQuery::new(r"ok\p{Nope}", MatchMode::Regex, Case::Ignore)
            .expect_err("unknown class");
        assert_eq!(err.kind, NameQueryErrorKind::Syntax);
        assert!(err.span.start >= 2, "inside the class, not the valid start");
        assert!(
            NameQuery::new("a(b", MatchMode::Words, Case::Ignore).is_ok(),
            "words never fail"
        );
    }

    #[test]
    fn the_same_text_mode_and_case_are_the_same_query() {
        assert_eq!(words("a b"), words("a b"));
        assert_ne!(
            words("a"),
            NameQuery::new("a", MatchMode::Regex, Case::Ignore).expect("valid")
        );
        assert_ne!(
            words("a"),
            NameQuery::new("a", MatchMode::Words, Case::Match).expect("valid")
        );
    }
}
