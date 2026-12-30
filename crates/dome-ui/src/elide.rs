//! Middle elision for a text that does not fit a cell (`docs/screens.md` § 4.1, § 4.9: a path keeps its start
//! and its end). Slint elides only at the end, so the text arrives already shortened from Rust; the screen says how
//! many characters the cell has, the font's measure is not known here (the table's `path` cell works it out from the
//! widths it measures, `crates/dome-ui/ui/components/table/table-cell.slint`, through `ElideNav.middle`, wired by
//! [`elide_nav!`]).

/// The mark that stands for the cut part.
const ELLIPSIS: char = '…';

/// `text` shortened to at most `max_chars` characters: its start and its end kept, `…` in the middle. A text that fits
/// is returned whole. The start keeps the extra character when the kept characters are odd in number.
pub fn middle(text: &str, max_chars: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max_chars {
        return text.to_owned();
    }
    match max_chars {
        0 => String::new(),
        1 => ELLIPSIS.to_string(),
        _ => {
            let kept = max_chars - 1;
            let head = kept - kept / 2;
            let tail = kept / 2;
            let mut shortened: String = chars[..head].iter().collect();
            shortened.push(ELLIPSIS);
            shortened.extend(&chars[chars.len() - tail..]);
            shortened
        }
    }
}

/// Writes `pub fn install_elide_nav(window)`, wiring the window's `ElideNav` global
/// (`crates/dome-ui/ui/components/label/label.slint`) to [`middle`].
///
/// ```ignore
/// use crate::generated::ElideNav;
/// dome_ui::elide_nav!(ElideNav);
/// ```
#[macro_export]
macro_rules! elide_nav {
    ($nav:ident) => {
        /// Wires the window's `ElideNav` global to `dome_ui::elide`.
        pub fn install_elide_nav<'a, T>(window: &'a T)
        where
            T: slint::ComponentHandle,
            $nav<'a>: slint::Global<'a, T>,
        {
            window.global::<$nav>().on_middle(|text, max_chars| {
                slint::SharedString::from($crate::elide::middle(&text, $crate::to_count(max_chars)))
            });
        }
    };
}

#[cfg(test)]
mod tests {
    use super::middle;

    #[test]
    fn a_text_that_fits_is_kept_whole() {
        assert_eq!(middle(r"C:\Users", 8), r"C:\Users");
        assert_eq!(middle(r"C:\Users", 20), r"C:\Users");
    }

    #[test]
    fn the_start_and_the_end_stay_and_the_middle_becomes_an_ellipsis() {
        let shortened = middle("C:\\Users\\stefa\\AppData\\Local\\Temp\\cache.bin", 20);
        assert_eq!(shortened.chars().count(), 20);
        assert_eq!(shortened, "C:\\Users\\s…cache.bin");
    }

    #[test]
    fn an_odd_number_of_kept_characters_keeps_the_extra_one_at_the_start() {
        assert_eq!(middle("abcdefghij", 6), "abc…ij");
        assert_eq!(middle("abcdefghij", 5), "ab…ij");
    }

    #[test]
    fn it_counts_characters_not_bytes() {
        assert_eq!(middle("àèìòùúé", 3), "à…é");
    }

    #[test]
    fn the_smallest_cells_hold_an_ellipsis_or_nothing() {
        assert_eq!(middle("abcdef", 1), "…");
        assert_eq!(middle("abcdef", 0), "");
    }
}
