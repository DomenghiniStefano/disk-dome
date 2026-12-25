//! The menu's walk over its entries (`crates/dome-ui/ui/components/menu/menu-list.slint`): what Slint cannot compute
//! itself, since its functions have no loops and its strings no prefix test. Pure functions over plain entries;
//! `menu_nav!` wires them to an app's `MenuNav` global.

/// What a menu entry is, as the Slint `MenuEntryKind`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MenuEntryKind {
    #[default]
    Item,
    Checkbox,
    Radio,
    Separator,
    Section,
}

/// The fields of a Slint `MenuEntry` the walk reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MenuEntry {
    pub kind: MenuEntryKind,
    pub id: String,
    pub label: String,
    /// Space-separated words a search finds the item by besides its label (`select::matches`).
    pub keywords: String,
    pub disabled: bool,
    pub checked: bool,
}

/// Whether the keyboard stops on an entry: every item, enabled or not (Windows highlights a disabled item, so its
/// reason can be read); never a separator or a section title.
pub(crate) fn is_item(entry: &MenuEntry) -> bool {
    match entry.kind {
        MenuEntryKind::Item | MenuEntryKind::Checkbox | MenuEntryKind::Radio => true,
        MenuEntryKind::Separator | MenuEntryKind::Section => false,
    }
}

/// The indices of the items, in order.
fn items(entries: &[MenuEntry]) -> Vec<i32> {
    items_among(entries, |_| true)
}

/// The indices of the items `stops` also accepts, in order (the closed Select skips disabled items).
fn items_among(entries: &[MenuEntry], stops: impl Fn(&MenuEntry) -> bool) -> Vec<i32> {
    entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| is_item(entry) && stops(entry))
        .filter_map(|(index, _)| i32::try_from(index).ok())
        .collect()
}

/// The first or the last item; -1 with none.
pub fn edge(entries: &[MenuEntry], last: bool) -> i32 {
    let items = items(entries);
    let found = if last { items.last() } else { items.first() };
    found.copied().unwrap_or(-1)
}

/// The item `by` entries away from `from` (±1 for an arrow, ± a page), on the nearest item in that direction. At the
/// end, `wrap` goes round to the other end; otherwise it stops on the last item reached. With nothing highlighted
/// (`from` < 0), going down starts on the first item and going up on the last.
pub fn step(entries: &[MenuEntry], from: i32, by: i32, wrap: bool) -> i32 {
    step_among(entries, from, by, wrap, |_| true)
}

/// [`step`] over the items `stops` also accepts (the closed Select's arrows skip disabled items,
/// `crates/dome-ui/ui/components/select/select.slint`).
pub(crate) fn step_among(
    entries: &[MenuEntry],
    from: i32,
    by: i32,
    wrap: bool,
    stops: impl Fn(&MenuEntry) -> bool,
) -> i32 {
    let items = items_among(entries, stops);
    let (Some(&first), Some(&last)) = (items.first(), items.last()) else {
        return -1;
    };
    if from < 0 || by == 0 {
        return if by < 0 { last } else { first };
    }
    let target = from.saturating_add(by);
    if by > 0 {
        let next = items.iter().copied().find(|&index| index >= target);
        next.unwrap_or(if wrap && from >= last { first } else { last })
    } else {
        let previous = items.iter().rev().copied().find(|&index| index <= target);
        previous.unwrap_or(if wrap && from <= first { last } else { first })
    }
}

/// The next item whose label starts with what was typed, ignoring case and accents (`fold`), going round from
/// `from`. More letters narrow the search and keep the current item while it still matches; one letter typed again
/// («s», «s») moves to the next item starting with it. -1 if none matches.
pub fn typeahead(entries: &[MenuEntry], from: i32, typed: &str) -> i32 {
    typeahead_among(entries, from, typed, |_| true)
}

/// [`typeahead`] over the items `stops` also accepts (the closed Select skips disabled items,
/// `crates/dome-ui/ui/components/select/select.slint`).
pub(crate) fn typeahead_among(
    entries: &[MenuEntry],
    from: i32,
    typed: &str,
    stops: impl Fn(&MenuEntry) -> bool,
) -> i32 {
    let items = items_among(entries, stops);
    typeahead_over(
        items.len(),
        |k| items.get(k).copied().unwrap_or(-1),
        from,
        typed,
        |index| {
            usize::try_from(index)
                .ok()
                .and_then(|i| entries.get(i))
                .map(|entry| entry.label.to_string())
        },
    )
}

/// The type-ahead's rule ([`typeahead`]) over any list: a menu's items, a table's rows (`TableNav.typeahead`,
/// `crates/dome-ui/src/table.rs`). The `count` candidates in order, the `k`-th being index `at(k)`, named
/// `label(index)`.
pub fn typeahead_over(
    count: usize,
    at: impl Fn(usize) -> i32,
    from: i32,
    typed: &str,
    label: impl Fn(i32) -> Option<String>,
) -> i32 {
    let typed = fold(typed);
    let mut letters = typed.chars();
    let Some(first) = letters.next() else {
        return -1;
    };
    let repeated = letters.clone().next().is_some() && letters.all(|c| c == first);
    let search: String = if repeated {
        first.to_string()
    } else {
        typed.clone()
    };
    // A new search, or one letter repeated, starts after the current item; a longer search starts on it.
    let starts_after = repeated || typed.chars().count() == 1;
    let start = (0..count)
        .position(|k| {
            if starts_after {
                at(k) > from
            } else {
                at(k) >= from
            }
        })
        .unwrap_or(0);
    (0..count)
        .cycle()
        .skip(start)
        .take(count)
        .map(&at)
        .find(|&index| label(index).is_some_and(|name| fold(&name).starts_with(&search)))
        .unwrap_or(-1)
}

/// A text as a search compares it: lowercase, its accents dropped, so «e» finds «Èxtra» and «perche» finds «perché»
/// (§ 6.19: case and accents do not matter).
/// shortcut: Latin-1's accented letters and the combining accents only (Italian, French, German, Spanish,
/// Portuguese); a full fold (`unicode-normalization`'s NFD) when a language outside them needs it.
pub(crate) fn fold(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|c| !COMBINING_ACCENTS.contains(c))
        .map(base_letter)
        .collect()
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

/// Whether a key's text goes to the type-ahead: one character, not a control character, and not one of Slint's
/// special keys (arrows, function keys…), which it sends as private-use characters.
pub fn printable(text: &str) -> bool {
    let mut chars = text.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else {
        return false;
    };
    !c.is_control() && !('\u{E000}'..='\u{F8FF}').contains(&c)
}

/// Whether an entry is drawn. A separator is not drawn at the start, after another separator, or with only
/// separators after it; everything else always is.
pub fn shown(entries: &[MenuEntry], index: i32) -> bool {
    let Ok(index) = usize::try_from(index) else {
        return false;
    };
    let Some(entry) = entries.get(index) else {
        return false;
    };
    let separator = |e: &MenuEntry| matches!(e.kind, MenuEntryKind::Separator);
    if !separator(entry) {
        return true;
    }
    let after_something = index > 0 && entries.get(index - 1).is_some_and(|e| !separator(e));
    let before_something = entries.iter().skip(index + 1).any(|e| !separator(e));
    after_something && before_something
}

/// The entries after the one with `id` was chosen: an enabled check box flips; an enabled radio item is checked and
/// the other radio items of its group are cleared. A group is the run of radio items the chosen one sits in, between
/// anything that is not a radio item (a separator, a title, a plain item). Any other entry, or an unknown `id`, leaves
/// the entries as they were.
pub fn toggled(entries: &[MenuEntry], id: &str) -> Vec<MenuEntry> {
    let chosen = entries
        .iter()
        .position(|entry| entry.id == id && !entry.disabled);
    let Some(chosen) = chosen else {
        return entries.to_vec();
    };
    match entries[chosen].kind {
        MenuEntryKind::Checkbox => entries
            .iter()
            .enumerate()
            .map(|(index, entry)| MenuEntry {
                checked: entry.checked != (index == chosen),
                ..entry.clone()
            })
            .collect(),
        MenuEntryKind::Radio => {
            let group = radio_group(entries, chosen);
            entries
                .iter()
                .enumerate()
                .map(|(index, entry)| MenuEntry {
                    checked: if group.contains(&index) {
                        index == chosen
                    } else {
                        entry.checked
                    },
                    ..entry.clone()
                })
                .collect()
        }
        MenuEntryKind::Item | MenuEntryKind::Separator | MenuEntryKind::Section => entries.to_vec(),
    }
}

/// The indices of the run of radio items around `index`.
fn radio_group(entries: &[MenuEntry], index: usize) -> std::ops::Range<usize> {
    let radio = |entry: &MenuEntry| matches!(entry.kind, MenuEntryKind::Radio);
    let start = entries[..index]
        .iter()
        .rposition(|entry| !radio(entry))
        .map_or(0, |before| before + 1);
    let end = entries[index..]
        .iter()
        .position(|entry| !radio(entry))
        .map_or(entries.len(), |after| index + after);
    start..end
}

/// Writes `pub fn install_menu_nav(window)` in the calling module: it wires a window's `MenuNav` global
/// (`crates/dome-ui/ui/components/menu/menu-list.slint`) to [`crate::menu`]. The app names its own generated types,
/// since each app compiles the Slint half itself:
///
/// ```ignore
/// use crate::generated::{MenuEntry, MenuEntryKind, MenuNav};
/// dome_ui::menu_nav!(MenuNav, MenuEntry, MenuEntryKind);
/// ```
///
/// Globals are per window, so every window that shows a menu calls it once.
#[macro_export]
macro_rules! menu_nav {
    ($nav:ident, $entry:ident, $kind:ident) => {
        /// Wires the window's `MenuNav` global to `dome_ui::menu`.
        pub fn install_menu_nav<'a, T>(window: &'a T)
        where
            T: slint::ComponentHandle,
            $nav<'a>: slint::Global<'a, T>,
        {
            let nav = window.global::<$nav>();
            nav.on_step(|entries, from, by, wrap| {
                $crate::menu::step(&dome_ui_entries(&entries), from, by, wrap)
            });
            nav.on_edge(|entries, last| $crate::menu::edge(&dome_ui_entries(&entries), last));
            nav.on_typeahead(|entries, from, typed| {
                $crate::menu::typeahead(&dome_ui_entries(&entries), from, &typed)
            });
            nav.on_printable(|text| $crate::menu::printable(&text));
            nav.on_shown(|entries, index| $crate::menu::shown(&dome_ui_entries(&entries), index));
            nav.on_toggled(|entries, id| {
                let after = $crate::menu::toggled(&dome_ui_entries(&entries), &id);
                let rows: Vec<$entry> = slint::Model::iter(&entries)
                    .zip(after)
                    .map(|(entry, plain)| $entry {
                        checked: plain.checked,
                        ..entry
                    })
                    .collect();
                slint::ModelRc::new(slint::VecModel::from(rows))
            });
            // Tracked: a text removed from the owner's model builds the section again.
            nav.on_section(|title, texts, icon| {
                let items =
                    $crate::model::tracked(&texts)
                        .into_iter()
                        .enumerate()
                        .map(|(index, text)| $entry {
                            id: index.to_string().into(),
                            kind: $kind::Item,
                            label: text,
                            icon: icon.clone(),
                            ..Default::default()
                        });
                let entries: Vec<$entry> = std::iter::once($entry {
                    kind: $kind::Section,
                    label: title,
                    ..Default::default()
                })
                .chain(items)
                .collect();
                slint::ModelRc::new(slint::VecModel::from(entries))
            });
        }

        /// The app's entries as the plain ones `dome_ui::menu` reads.
        fn dome_ui_entries(entries: &slint::ModelRc<$entry>) -> Vec<$crate::menu::MenuEntry> {
            slint::Model::iter(entries)
                .map(|entry| $crate::menu::MenuEntry {
                    kind: match entry.kind {
                        $kind::Item => $crate::menu::MenuEntryKind::Item,
                        $kind::Checkbox => $crate::menu::MenuEntryKind::Checkbox,
                        $kind::Radio => $crate::menu::MenuEntryKind::Radio,
                        $kind::Separator => $crate::menu::MenuEntryKind::Separator,
                        $kind::Section => $crate::menu::MenuEntryKind::Section,
                    },
                    id: entry.id.to_string(),
                    label: entry.label.to_string(),
                    keywords: entry.keywords.to_string(),
                    disabled: entry.disabled,
                    checked: entry.checked,
                })
                .collect()
        }
    };
}

#[cfg(test)]
mod tests {
    use super::{MenuEntry, MenuEntryKind};
    use super::{edge, fold, printable, shown, step, toggled, typeahead};

    fn entry(kind: MenuEntryKind, label: &str) -> MenuEntry {
        MenuEntry {
            kind,
            label: label.into(),
            ..MenuEntry::default()
        }
    }

    fn item(label: &str) -> MenuEntry {
        entry(MenuEntryKind::Item, label)
    }

    fn separator() -> MenuEntry {
        entry(MenuEntryKind::Separator, "")
    }

    fn section(label: &str) -> MenuEntry {
        entry(MenuEntryKind::Section, label)
    }

    /// 0 «Sort by» (title), 1 Size, 2 Name, 3 —, 4 Open, 5 —, 6 —, 7 Delete
    fn menu() -> Vec<MenuEntry> {
        vec![
            section("Sort by"),
            item("Size"),
            item("Name"),
            separator(),
            item("Open"),
            separator(),
            separator(),
            item("Delete"),
        ]
    }

    #[test]
    fn arrows_skip_separators_and_titles() {
        let m = menu();
        assert_eq!(step(&m, 2, 1, true), 4);
        assert_eq!(step(&m, 4, 1, true), 7);
        assert_eq!(step(&m, 4, -1, true), 2);
        assert_eq!(
            step(&m, 1, -1, false),
            1,
            "no wrap: stays on the first item"
        );
    }

    #[test]
    fn arrows_go_round_only_with_wrap() {
        let m = menu();
        assert_eq!(step(&m, 7, 1, true), 1);
        assert_eq!(step(&m, 1, -1, true), 7);
        assert_eq!(step(&m, 7, 1, false), 7);
    }

    #[test]
    fn from_nothing_down_starts_first_and_up_starts_last() {
        let m = menu();
        assert_eq!(step(&m, -1, 1, true), 1);
        assert_eq!(step(&m, -1, -1, true), 7);
    }

    #[test]
    fn a_page_stops_at_the_end_without_going_round() {
        let m = menu();
        assert_eq!(step(&m, 1, 3, false), 4);
        assert_eq!(step(&m, 4, 10, false), 7);
        assert_eq!(step(&m, 4, -10, false), 1);
    }

    #[test]
    fn no_item_gives_none() {
        assert_eq!(step(&[], -1, 1, true), -1);
        assert_eq!(step(&[separator(), section("A")], -1, 1, true), -1);
        assert_eq!(edge(&[], false), -1);
    }

    #[test]
    fn edges_are_the_first_and_last_items() {
        let m = menu();
        assert_eq!(edge(&m, false), 1);
        assert_eq!(edge(&m, true), 7);
    }

    #[test]
    fn typeahead_finds_the_next_label_ignoring_case() {
        let m = vec![item("Copy"), item("Cut"), item("Paste"), item("copy path")];
        assert_eq!(typeahead(&m, -1, "c"), 0);
        assert_eq!(typeahead(&m, 0, "c"), 1, "one letter moves on");
        assert_eq!(typeahead(&m, 0, "cc"), 1, "the same letter again moves on");
        assert_eq!(typeahead(&m, 1, "ccc"), 3);
        assert_eq!(typeahead(&m, 3, "c"), 0, "goes round");
        assert_eq!(typeahead(&m, 0, "co"), 0, "a longer search keeps a match");
        assert_eq!(typeahead(&m, 0, "copy p"), 3);
        assert_eq!(typeahead(&m, 0, "x"), -1);
        assert_eq!(typeahead(&m, 0, ""), -1);
    }

    #[test]
    fn typeahead_skips_titles() {
        let m = vec![section("Sort"), item("Size")];
        assert_eq!(typeahead(&m, -1, "s"), 1);
    }

    #[test]
    fn control_and_special_keys_are_not_typed() {
        assert!(printable("a"));
        assert!(printable("è"));
        assert!(printable(" "));
        assert!(!printable("\u{1b}"), "Esc");
        assert!(!printable("\u{F700}"), "an arrow");
        assert!(!printable("ab"));
        assert!(!printable(""));
    }

    #[test]
    fn leading_trailing_and_repeated_separators_are_hidden() {
        let m = vec![
            separator(),
            item("A"),
            separator(),
            separator(),
            item("B"),
            separator(),
        ];
        let drawn: Vec<bool> = (0..6).map(|i| shown(&m, i)).collect();
        assert_eq!(drawn, [false, true, true, false, true, false]);
    }

    fn choice(kind: MenuEntryKind, id: &str, checked: bool) -> MenuEntry {
        MenuEntry {
            kind,
            id: id.into(),
            label: id.into(),
            checked,
            ..MenuEntry::default()
        }
    }

    fn checked(entries: &[MenuEntry]) -> Vec<bool> {
        entries.iter().map(|entry| entry.checked).collect()
    }

    #[test]
    fn a_check_box_flips_and_nothing_else_changes() {
        let m = vec![
            choice(MenuEntryKind::Checkbox, "a", false),
            choice(MenuEntryKind::Checkbox, "b", true),
        ];
        assert_eq!(checked(&toggled(&m, "a")), [true, true]);
        assert_eq!(checked(&toggled(&m, "b")), [false, false]);
    }

    #[test]
    fn a_radio_item_clears_only_its_own_group() {
        // Two groups split by a separator: «size» / «name», then «asc» / «desc».
        let m = vec![
            choice(MenuEntryKind::Radio, "size", true),
            choice(MenuEntryKind::Radio, "name", false),
            separator(),
            choice(MenuEntryKind::Radio, "asc", true),
            choice(MenuEntryKind::Radio, "desc", false),
        ];
        assert_eq!(
            checked(&toggled(&m, "name")),
            [false, true, false, true, false]
        );
        assert_eq!(
            checked(&toggled(&m, "size")),
            [true, false, false, true, false],
            "choosing the checked radio keeps it checked"
        );
    }

    #[test]
    fn disabled_plain_and_unknown_entries_change_nothing() {
        let mut locked = choice(MenuEntryKind::Checkbox, "locked", true);
        locked.disabled = true;
        let m = vec![locked, choice(MenuEntryKind::Item, "open", false)];
        assert_eq!(checked(&toggled(&m, "locked")), [true, false]);
        assert_eq!(checked(&toggled(&m, "open")), [true, false]);
        assert_eq!(checked(&toggled(&m, "nope")), [true, false]);
    }

    /// § 6.19: case and accents do not matter, typed either way round.
    #[test]
    fn typeahead_ignores_accents() {
        let m = vec![item("Èxtra"), item("Perché"), item("extra")];
        assert_eq!(typeahead(&m, -1, "e"), 0, "«e» finds «Èxtra»");
        assert_eq!(typeahead(&m, -1, "perche"), 1);
        assert_eq!(
            typeahead(&m, -1, "è"),
            0,
            "an accent typed finds the plain letter's item too"
        );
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
