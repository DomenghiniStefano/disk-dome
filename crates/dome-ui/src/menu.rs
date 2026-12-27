//! The menu's walk over its entries (`crates/dome-ui/ui/components/menu/menu-list.slint`): what Slint cannot compute
//! itself, since its functions have no loops and its strings no prefix test. Pure functions over the entries, read in
//! place ([`Entries`]): an app's model is never copied whole; `menu_nav!` wires them to an app's `MenuNav` global.

use slint::SharedString;

use crate::to_int;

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

/// The fields of a Slint `MenuEntry` the walk reads; the texts are the model's own, shared, not copied.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MenuEntry {
    pub kind: MenuEntryKind,
    pub id: SharedString,
    pub label: SharedString,
    /// Space-separated words a search finds the item by besides its label (`select::matches`).
    pub keywords: SharedString,
    pub disabled: bool,
    pub checked: bool,
}

/// A menu's entries as the walk reads them: one at a time, where they are.
pub trait Entries {
    /// How many entries there are.
    fn count(&self) -> usize;
    /// The entry at `index`; `None` past the end.
    fn at(&self, index: usize) -> Option<MenuEntry>;
}

impl Entries for [MenuEntry] {
    fn count(&self) -> usize {
        self.len()
    }

    fn at(&self, index: usize) -> Option<MenuEntry> {
        self.get(index).cloned()
    }
}

impl Entries for Vec<MenuEntry> {
    fn count(&self) -> usize {
        self.as_slice().count()
    }

    fn at(&self, index: usize) -> Option<MenuEntry> {
        self.as_slice().at(index)
    }
}

impl<const N: usize> Entries for [MenuEntry; N] {
    fn count(&self) -> usize {
        self.as_slice().count()
    }

    fn at(&self, index: usize) -> Option<MenuEntry> {
        self.as_slice().at(index)
    }
}

/// An app's model read in place (`menu_nav!`): `count` rows, each made plain by `read` when the walk reaches it.
pub struct ModelEntries<F> {
    pub count: usize,
    pub read: F,
}

impl<F: Fn(usize) -> Option<MenuEntry>> Entries for ModelEntries<F> {
    fn count(&self) -> usize {
        self.count
    }

    fn at(&self, index: usize) -> Option<MenuEntry> {
        (self.read)(index)
    }
}

/// Whether the keyboard stops on an entry: every item, enabled or not (Windows highlights a disabled item, so its
/// reason can be read); never a separator or a section title.
pub(crate) fn is_item(entry: &MenuEntry) -> bool {
    match entry.kind {
        MenuEntryKind::Item | MenuEntryKind::Checkbox | MenuEntryKind::Radio => true,
        MenuEntryKind::Separator | MenuEntryKind::Section => false,
    }
}

fn is_separator(entry: &MenuEntry) -> bool {
    entry.kind == MenuEntryKind::Separator
}

/// The indices of the items, in order.
fn items<E: Entries + ?Sized>(entries: &E) -> Vec<i32> {
    items_among(entries, |_| true)
}

/// The indices of the items `stops` also accepts, in order (the closed Select skips disabled items).
fn items_among<E: Entries + ?Sized>(entries: &E, stops: impl Fn(&MenuEntry) -> bool) -> Vec<i32> {
    (0..entries.count())
        .filter(|&index| {
            entries
                .at(index)
                .is_some_and(|entry| is_item(&entry) && stops(&entry))
        })
        .filter_map(|index| i32::try_from(index).ok())
        .collect()
}

/// The first or the last item; -1 with none.
pub fn edge<E: Entries + ?Sized>(entries: &E, last: bool) -> i32 {
    let items = items(entries);
    let found = if last { items.last() } else { items.first() };
    found.copied().unwrap_or(-1)
}

/// The item `by` entries away from `from` (±1 for an arrow, ± a page), on the nearest item in that direction. At the
/// end, `wrap` goes round to the other end; otherwise it stops on the last item reached. With nothing highlighted
/// (`from` < 0), going down starts on the first item and going up on the last.
pub fn step<E: Entries + ?Sized>(entries: &E, from: i32, by: i32, wrap: bool) -> i32 {
    step_among(entries, from, by, wrap, |_| true)
}

/// [`step`] over the items `stops` also accepts (the closed Select's arrows skip disabled items,
/// `crates/dome-ui/ui/components/select/select.slint`).
pub(crate) fn step_among<E: Entries + ?Sized>(
    entries: &E,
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
pub fn typeahead<E: Entries + ?Sized>(entries: &E, from: i32, typed: &str) -> i32 {
    typeahead_among(entries, from, typed, |_| true)
}

/// [`typeahead`] over the items `stops` also accepts (the closed Select skips disabled items,
/// `crates/dome-ui/ui/components/select/select.slint`).
pub(crate) fn typeahead_among<E: Entries + ?Sized>(
    entries: &E,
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
                .and_then(|i| entries.at(i))
                .map(|entry| entry.label.to_string())
        },
    )
}

/// The type-ahead's rule ([`typeahead`]) over any list: a menu's items, a table's rows (`TableNav.typeahead`,
/// `crates/dome-ui/src/table.rs`, a group of them in `table_typeahead.rs`). The `count` candidates in increasing
/// order, the `k`-th being index `at(k)`, named `label(index)`. Over millions of rows the search costs only the names
/// it reads: the place to start from is found by halving, and a name is compared as it is folded, with no copy.
pub fn typeahead_over(
    count: usize,
    at: impl Fn(usize) -> i32,
    from: i32,
    typed: &str,
    label: impl Fn(i32) -> Option<String>,
) -> i32 {
    let Some((search, starts_after)) = search_of(typed) else {
        return -1;
    };
    let start = first_where(count, |k| {
        if starts_after {
            at(k) > from
        } else {
            at(k) >= from
        }
    });
    let start = if start == count { 0 } else { start };
    (0..count)
        .cycle()
        .skip(start)
        .take(count)
        .map(&at)
        .find(|&index| label(index).is_some_and(|name| folded_starts_with(&name, &search)))
        .unwrap_or(-1)
}

/// What the letters typed look for, folded ([`fold`]), and whether the search starts after the current item rather
/// than on it; `None` for nothing typed. One letter repeated looks for that letter, the next item on each press.
pub(crate) fn search_of(typed: &str) -> Option<(String, bool)> {
    let typed = fold(typed);
    let mut letters = typed.chars();
    let first = letters.next()?;
    let repeated = letters.clone().next().is_some() && letters.all(|c| c == first);
    let search: String = if repeated {
        first.to_string()
    } else {
        typed.clone()
    };
    // A new search, or one letter repeated, starts after the current item; a longer search starts on it.
    let starts_after = repeated || typed.chars().count() == 1;
    Some((search, starts_after))
}

/// A text as a search compares it: lowercase, its accents dropped, so «e» finds «Èxtra» and «perche» finds «perché»
/// (§ 6.19: case and accents do not matter).
/// shortcut: Latin-1's accented letters and the combining accents only (Italian, French, German, Spanish,
/// Portuguese); a full fold (`unicode-normalization`'s NFD) when a language outside them needs it.
pub(crate) fn fold(text: &str) -> String {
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
fn folded_starts_with(text: &str, search: &str) -> bool {
    let mut letters = folded(text);
    search.chars().all(|c| letters.next() == Some(c))
}

/// The first of `0..count` for which `after` holds, `count` for none; `after` holds from some point on (the candidates
/// come in increasing order), so the answer is found by halving.
fn first_where(count: usize, after: impl Fn(usize) -> bool) -> usize {
    let (mut low, mut high) = (0, count);
    while low < high {
        let middle = low + (high - low) / 2;
        if after(middle) {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    low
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
pub fn shown<E: Entries + ?Sized>(entries: &E, index: i32) -> bool {
    let Ok(index) = usize::try_from(index) else {
        return false;
    };
    let Some(entry) = entries.at(index) else {
        return false;
    };
    if !is_separator(&entry) {
        return true;
    }
    let content = |at: usize| entries.at(at).is_some_and(|e| !is_separator(&e));
    let after_something = index > 0 && content(index - 1);
    let before_something = (index + 1..entries.count()).any(content);
    after_something && before_something
}

/// Each entry's height as the list draws it, in order: an item or a title `row`, a drawn separator `separator`, one not
/// drawn ([`shown`]) 0. One walk: a separator is drawn after something that is not one and before the last such entry.
pub(crate) fn heights<E: Entries + ?Sized>(
    entries: &E,
    row: f32,
    separator: f32,
) -> impl Iterator<Item = f32> + '_ {
    let last_content = (0..entries.count())
        .rev()
        .find(|&at| entries.at(at).is_some_and(|e| !is_separator(&e)));
    let mut after_content = false;
    (0..entries.count()).map(move |index| {
        let line = entries.at(index).is_some_and(|e| is_separator(&e));
        let height = if !line {
            row
        } else if after_content && last_content.is_some_and(|last| index < last) {
            separator
        } else {
            0.0
        };
        after_content = !line;
        height
    })
}

/// The top of the entry at `index` in the list, as [`heights`] stacks them; `index` = the count gives the whole list's
/// height.
pub fn top_of<E: Entries + ?Sized>(entries: &E, index: i32, row: f32, separator: f32) -> f32 {
    let before = usize::try_from(index).unwrap_or(0);
    heights(entries, row, separator).take(before).sum()
}

/// The drawn entry at `y` from the list's top, as [`heights`] stacks them: the first one above `y` is 0 or less, the
/// last one below the list's end. -1 with nothing drawn.
pub fn index_at<E: Entries + ?Sized>(entries: &E, y: f32, row: f32, separator: f32) -> i32 {
    let mut bottom = 0.0;
    let mut last = -1;
    for (index, height) in heights(entries, row, separator).enumerate() {
        if height <= 0.0 {
            continue;
        }
        last = to_int(index);
        bottom += height;
        if y < bottom {
            break;
        }
    }
    last
}

/// The entries after the one with `id` was chosen: an enabled check box flips; an enabled radio item is checked and
/// the other radio items of its group are cleared. A group is the run of radio items the chosen one sits in, between
/// anything that is not a radio item (a separator, a title, a plain item). Any other entry, or an unknown `id`, leaves
/// the entries as they were.
pub fn toggled<E: Entries + ?Sized>(entries: &E, id: &str) -> Vec<MenuEntry> {
    let all: Vec<MenuEntry> = (0..entries.count())
        .filter_map(|index| entries.at(index))
        .collect();
    let chosen = all
        .iter()
        .position(|entry| entry.id == id && !entry.disabled);
    let Some(chosen) = chosen else {
        return all;
    };
    match all[chosen].kind {
        MenuEntryKind::Checkbox => all
            .iter()
            .enumerate()
            .map(|(index, entry)| MenuEntry {
                checked: entry.checked != (index == chosen),
                ..entry.clone()
            })
            .collect(),
        MenuEntryKind::Radio => {
            let group = radio_group(&all, chosen);
            all.iter()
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
        MenuEntryKind::Item | MenuEntryKind::Separator | MenuEntryKind::Section => all,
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
            nav.on_top_of(|entries, index, row, separator| {
                $crate::menu::top_of(&dome_ui_entries(&entries), index, row, separator)
            });
            nav.on_index_at(|entries, y, row, separator| {
                $crate::menu::index_at(&dome_ui_entries(&entries), y, row, separator)
            });
            nav.on_span(|first, count| {
                let indices: Vec<i32> = (first..first.saturating_add(count)).collect();
                slint::ModelRc::new(slint::VecModel::from(indices))
            });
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

        /// The app's entries as `dome_ui::menu` reads them: in place, each row made plain only when the walk reaches
        /// it, its texts shared.
        fn dome_ui_entries(
            entries: &slint::ModelRc<$entry>,
        ) -> $crate::menu::ModelEntries<impl Fn(usize) -> Option<$crate::menu::MenuEntry> + '_> {
            $crate::menu::ModelEntries {
                count: slint::Model::row_count(entries),
                read: move |index| {
                    slint::Model::row_data(entries, index).map(|entry| $crate::menu::MenuEntry {
                        kind: match entry.kind {
                            $kind::Item => $crate::menu::MenuEntryKind::Item,
                            $kind::Checkbox => $crate::menu::MenuEntryKind::Checkbox,
                            $kind::Radio => $crate::menu::MenuEntryKind::Radio,
                            $kind::Separator => $crate::menu::MenuEntryKind::Separator,
                            $kind::Section => $crate::menu::MenuEntryKind::Section,
                        },
                        id: entry.id,
                        label: entry.label,
                        keywords: entry.keywords,
                        disabled: entry.disabled,
                        checked: entry.checked,
                    })
                },
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::{MenuEntry, MenuEntryKind};
    use super::{
        edge, first_where, fold, folded, folded_starts_with, index_at, printable, shown, step,
        toggled, top_of, typeahead,
    };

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
        let none: Vec<MenuEntry> = Vec::new();
        assert_eq!(step(&none, -1, 1, true), -1);
        assert_eq!(step(&[separator(), section("A")], -1, 1, true), -1);
        assert_eq!(edge(&none, false), -1);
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

    /// 24 px rows, 9 px separators, as `MenuList` draws them at normal density.
    const ROW: f32 = 24.0;
    const LINE: f32 = 9.0;

    /// The rows stack as the list draws them: a separator not drawn takes no room.
    #[test]
    fn tops_stack_the_drawn_rows() {
        // 0 —, 1 A, 2 —, 3 —, 4 B, 5 —: only the separator at 2 is drawn.
        let m = vec![
            separator(),
            item("A"),
            separator(),
            separator(),
            item("B"),
            separator(),
        ];
        let tops: Vec<f32> = (0..=6).map(|i| top_of(&m, i, ROW, LINE)).collect();
        assert_eq!(
            tops,
            [
                0.0,
                0.0,
                ROW,
                ROW + LINE,
                ROW + LINE,
                2.0 * ROW + LINE,
                2.0 * ROW + LINE
            ]
        );
        assert_eq!(top_of(&m, -1, ROW, LINE), 0.0, "before the first");
    }

    /// The entry under a point of the list: never a separator that is not drawn; the first above the list, the last
    /// below it.
    #[test]
    fn index_at_finds_the_drawn_entry_under_a_point() {
        let m = vec![
            separator(),
            item("A"),
            separator(),
            separator(),
            item("B"),
            separator(),
        ];
        assert_eq!(
            index_at(&m, -5.0, ROW, LINE),
            1,
            "above the list: the first drawn"
        );
        assert_eq!(index_at(&m, 0.0, ROW, LINE), 1);
        assert_eq!(index_at(&m, ROW - 0.5, ROW, LINE), 1);
        assert_eq!(index_at(&m, ROW, ROW, LINE), 2, "the drawn separator");
        assert_eq!(
            index_at(&m, ROW + LINE, ROW, LINE),
            4,
            "the hidden one skipped"
        );
        assert_eq!(
            index_at(&m, 1000.0, ROW, LINE),
            4,
            "below the list: the last drawn"
        );
        let none: Vec<MenuEntry> = Vec::new();
        assert_eq!(index_at(&none, 0.0, ROW, LINE), -1);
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

    /// The start of the search, found by halving: the first candidate past the point.
    #[test]
    fn the_first_candidate_past_a_point_is_found_by_halving() {
        let candidates = [2, 5, 5, 9];
        let past = |from: i32| first_where(candidates.len(), |k| candidates[k] > from);
        assert_eq!(past(-1), 0);
        assert_eq!(past(5), 3);
        assert_eq!(past(9), 4, "none: the count");
        assert_eq!(first_where(0, |_| true), 0);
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
