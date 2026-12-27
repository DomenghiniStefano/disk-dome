//! The Select's answers (`crates/dome-ui/ui/components/select/select.slint`, and its searchable form, the Combobox)
//! that Slint cannot compute: its list with the chosen item marked, the type-ahead and the arrows on the closed
//! control, where the item-aligned list opens, and the list filtered by what is typed in its search field. Pure
//! functions over the menu's entries read in place (`menu::Entries`); `select_nav!` wires them to an app's `SelectNav`
//! global.

use crate::menu::{
    Entries, MenuEntry, MenuEntryKind, fold, heights, is_item, step_among, typeahead_among,
};

/// The entries as the Select's list draws them: every item becomes a check box item, checked only at `chosen`, so
/// the chosen one carries the `check` and screen readers hear which one it is. Separators and titles stay as they
/// are; with `chosen` -1 (nothing chosen, the placeholder shows) no item is checked.
pub fn marked<E: Entries + ?Sized>(entries: &E, chosen: i32) -> Vec<MenuEntry> {
    (0..entries.count())
        .filter_map(|index| entries.at(index).map(|entry| (index, entry)))
        .map(|(index, entry)| {
            if is_item(&entry) {
                MenuEntry {
                    kind: MenuEntryKind::Checkbox,
                    checked: i32::try_from(index).is_ok_and(|index| index == chosen),
                    ..entry
                }
            } else {
                entry
            }
        })
        .collect()
}

/// The item the closed Select moves to as the user types, as the menu's type-ahead (`menu::typeahead`) but over the
/// enabled items only: a disabled item can be highlighted in the open list, never chosen. -1 if none matches.
pub fn typeahead<E: Entries + ?Sized>(entries: &E, from: i32, typed: &str) -> i32 {
    typeahead_among(entries, from, typed, |entry| !entry.disabled)
}

/// The item the closed Select's ↓ (`by` 1) or ↑ (`by` -1) chooses: the next or previous enabled item from `from`,
/// stopping at the ends, as Windows' closed combo box. With nothing chosen (`from` -1), ↓ is the first enabled item
/// and ↑ the last, which is also what Home and End choose. -1 if no item is enabled.
pub fn step<E: Entries + ?Sized>(entries: &E, from: i32, by: i32) -> i32 {
    step_among(entries, from, by, false, |entry| !entry.disabled)
}

/// What places the item-aligned list, in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ListFit {
    /// The select's top edge, in window coordinates, and its height.
    pub trigger_y: f32,
    pub trigger_height: f32,
    /// A row's height (items and section titles), and a drawn separator's.
    pub row: f32,
    pub separator: f32,
    /// From the list frame's outer edge to its rows: its border and padding.
    pub inset: f32,
    /// The window's height, 0 while it is not known (nothing is moved then), and how far the list stays inside it.
    pub window: f32,
    pub margin: f32,
}

/// The top edge of the item-aligned list's frame, in window coordinates: the row at `chosen` (the first row with
/// nothing chosen) laid over the select, their middles lined up, as Windows' combo box and Radix's `item-aligned`
/// Select. Near the window's top or bottom edge the list moves to stay `margin` inside it; taller than the window, it
/// keeps the top margin, and the list scrolls to the chosen row.
pub fn aligned_top<E: Entries + ?Sized>(entries: &E, chosen: i32, fit: ListFit) -> f32 {
    let at = usize::try_from(chosen)
        .ok()
        .filter(|&at| at < entries.count())
        .unwrap_or(0);
    // The rows above the chosen one, and the whole list, in one walk.
    let (above, all) = heights(entries, fit.row, fit.separator).enumerate().fold(
        (0.0, 0.0),
        |(above, all), (index, height)| {
            let above = if index < at { above + height } else { above };
            (above, all + height)
        },
    );
    // An empty list is one row tall, as `MenuList` is.
    let list = f32::max(all, fit.row) + 2.0 * fit.inset;
    let top = fit.trigger_y + (fit.trigger_height - fit.row) / 2.0 - fit.inset - above;
    if fit.window <= 0.0 {
        return top;
    }
    top.min(fit.window - fit.margin - list).max(fit.margin)
}

/// The places of the entries the searchable Select's list shows for `query`, in order: the items whose label or
/// `keywords` hold it, ignoring case, accents (`menu::fold`) and the spaces around it (cmdk searches its `keywords`
/// too); a section title only when an item under it (before the next title) is shown; no separator, as cmdk hides them
/// while searching. An empty query shows every entry.
pub fn matches<E: Entries + ?Sized>(entries: &E, query: &str) -> Vec<usize> {
    let query = fold(query.trim());
    if query.is_empty() {
        return (0..entries.count()).collect();
    }
    let holds = |text: &str| fold(text).contains(&query);
    let mut shown = Vec::new();
    let mut title = None;
    for (index, entry) in
        (0..entries.count()).filter_map(|index| entries.at(index).map(|entry| (index, entry)))
    {
        match entry.kind {
            MenuEntryKind::Section => title = Some(index),
            MenuEntryKind::Separator => {}
            MenuEntryKind::Item | MenuEntryKind::Checkbox | MenuEntryKind::Radio => {
                if holds(entry.label.as_str()) || holds(entry.keywords.as_str()) {
                    shown.extend(title.take());
                    shown.push(index);
                }
            }
        }
    }
    shown
}

/// The place in `entries` of the row at `at` of the list [`matches`] shows for `query`; -1 if there is none.
pub fn source_index<E: Entries + ?Sized>(entries: &E, query: &str, at: i32) -> i32 {
    usize::try_from(at)
        .ok()
        .and_then(|at| matches(entries, query).get(at).copied())
        .and_then(|index| i32::try_from(index).ok())
        .unwrap_or(-1)
}

/// Writes `pub fn install_select_nav(window)` in the calling module: it wires a window's `SelectNav` global
/// (`crates/dome-ui/ui/components/select/select.slint`) to [`crate::select`]. It reads the entries through the helper
/// [`crate::menu_nav!`] writes, so it goes in the same module, after it:
///
/// ```ignore
/// use crate::generated::{MenuEntry, MenuEntryKind, MenuNav, SelectNav};
/// dome_ui::menu_nav!(MenuNav, MenuEntry, MenuEntryKind);
/// dome_ui::select_nav!(SelectNav, MenuEntry, MenuEntryKind);
/// ```
#[macro_export]
macro_rules! select_nav {
    ($nav:ident, $entry:ident, $kind:ident) => {
        /// Wires the window's `SelectNav` global to `dome_ui::select`.
        pub fn install_select_nav<'a, T>(window: &'a T)
        where
            T: slint::ComponentHandle,
            $nav<'a>: slint::Global<'a, T>,
        {
            let nav = window.global::<$nav>();
            nav.on_marked(|entries, chosen| {
                let after = $crate::select::marked(&dome_ui_entries(&entries), chosen);
                let rows: Vec<$entry> = slint::Model::iter(&entries)
                    .zip(after)
                    .map(|(entry, plain)| $entry {
                        kind: match plain.kind {
                            $crate::menu::MenuEntryKind::Item => $kind::Item,
                            $crate::menu::MenuEntryKind::Checkbox => $kind::Checkbox,
                            $crate::menu::MenuEntryKind::Radio => $kind::Radio,
                            $crate::menu::MenuEntryKind::Separator => $kind::Separator,
                            $crate::menu::MenuEntryKind::Section => $kind::Section,
                        },
                        checked: plain.checked,
                        ..entry
                    })
                    .collect();
                slint::ModelRc::new(slint::VecModel::from(rows))
            });
            nav.on_typeahead(|entries, from, typed| {
                $crate::select::typeahead(&dome_ui_entries(&entries), from, &typed)
            });
            nav.on_step(|entries, from, by| {
                $crate::select::step(&dome_ui_entries(&entries), from, by)
            });
            nav.on_aligned_top(
                |entries,
                 chosen,
                 trigger_y,
                 trigger_height,
                 row,
                 separator,
                 inset,
                 window,
                 margin| {
                    $crate::select::aligned_top(
                        &dome_ui_entries(&entries),
                        chosen,
                        $crate::select::ListFit {
                            trigger_y,
                            trigger_height,
                            row,
                            separator,
                            inset,
                            window,
                            margin,
                        },
                    )
                },
            );
            nav.on_matches(|entries, query| {
                let rows: Vec<$entry> = $crate::select::matches(&dome_ui_entries(&entries), &query)
                    .into_iter()
                    .filter_map(|index| slint::Model::row_data(&entries, index))
                    .collect();
                slint::ModelRc::new(slint::VecModel::from(rows))
            });
            nav.on_source_index(|entries, query, at| {
                $crate::select::source_index(&dome_ui_entries(&entries), &query, at)
            });
        }
    };
}

#[cfg(test)]
mod tests {
    use super::{
        ListFit, MenuEntry, MenuEntryKind, aligned_top, marked, matches, source_index, step,
        typeahead,
    };

    fn entry(kind: MenuEntryKind, label: &str, disabled: bool) -> MenuEntry {
        MenuEntry {
            kind,
            label: label.into(),
            disabled,
            ..MenuEntry::default()
        }
    }

    /// 0 Size, 1 Name, 2 —, 3 «Dates» (title), 4 Modified, 5 Allocated (disabled), 6 Accessed
    fn select() -> Vec<MenuEntry> {
        vec![
            entry(MenuEntryKind::Item, "Size", false),
            entry(MenuEntryKind::Item, "Name", false),
            entry(MenuEntryKind::Separator, "", false),
            entry(MenuEntryKind::Section, "Dates", false),
            entry(MenuEntryKind::Item, "Modified", false),
            entry(MenuEntryKind::Item, "Allocated", true),
            entry(MenuEntryKind::Item, "Accessed", false),
        ]
    }

    #[test]
    fn only_the_chosen_item_is_checked() {
        let shown = marked(&select(), 4);
        let checked: Vec<bool> = shown.iter().map(|e| e.checked).collect();
        assert_eq!(checked, [false, false, false, false, true, false, false]);
        let kinds: Vec<MenuEntryKind> = shown.iter().map(|e| e.kind).collect();
        assert_eq!(
            kinds,
            [
                MenuEntryKind::Checkbox,
                MenuEntryKind::Checkbox,
                MenuEntryKind::Separator,
                MenuEntryKind::Section,
                MenuEntryKind::Checkbox,
                MenuEntryKind::Checkbox,
                MenuEntryKind::Checkbox,
            ],
            "items carry the check slot; separators and titles stay"
        );
        assert_eq!(shown[5].label, "Allocated");
        assert!(shown[5].disabled, "the rest of an entry is kept");
    }

    #[test]
    fn nothing_chosen_checks_nothing() {
        assert!(marked(&select(), -1).iter().all(|e| !e.checked));
        assert!(marked(&select(), 99).iter().all(|e| !e.checked));
    }

    #[test]
    fn typeahead_skips_disabled_items_and_titles() {
        let s = select();
        assert_eq!(typeahead(&s, 0, "a"), 6, "Allocated is disabled: Accessed");
        assert_eq!(typeahead(&s, -1, "d"), -1, "a title is never chosen");
        assert_eq!(typeahead(&s, 4, "s"), 0, "goes round");
        assert_eq!(typeahead(&s, 1, "n"), 1, "the only match stays");
        assert_eq!(typeahead(&s, 0, "mo"), 4);
        assert_eq!(typeahead(&s, 0, "x"), -1);
    }

    #[test]
    fn the_closed_arrows_skip_disabled_items_and_titles_and_stop_at_the_ends() {
        let s = select();
        assert_eq!(step(&s, 1, 1), 4, "past the separator and the title");
        assert_eq!(step(&s, 4, 1), 6, "Allocated is disabled: Accessed");
        assert_eq!(step(&s, 6, -1), 4, "back over Allocated");
        assert_eq!(step(&s, 6, 1), 6, "no wrap at the end");
        assert_eq!(step(&s, 0, -1), 0, "no wrap at the start");
        assert_eq!(step(&s, -1, 1), 0, "nothing chosen: ↓ and Home, the first");
        assert_eq!(step(&s, -1, -1), 6, "nothing chosen: ↑ and End, the last");
        assert_eq!(
            step(&s, 5, 1),
            6,
            "from a disabled item chosen by the screen"
        );
        let none = [entry(MenuEntryKind::Item, "Allocated", true)];
        assert_eq!(step(&none, -1, 1), -1, "no enabled item");
    }

    /// A 28 px select in a 600 px window: 24 px rows, 9 px separators, the frame's 5 px inset, an 8 px margin.
    fn fit(trigger_y: f32) -> ListFit {
        ListFit {
            trigger_y,
            trigger_height: 28.0,
            row: 24.0,
            separator: 9.0,
            inset: 5.0,
            window: 600.0,
            margin: 8.0,
        }
    }

    /// The list `select()` makes: six rows of 24 and one separator of 9, inside 5 px on each side.
    const LIST: f32 = 6.0 * 24.0 + 9.0 + 2.0 * 5.0;

    #[test]
    fn the_chosen_row_lies_over_the_select() {
        // Modified (4) has Size, Name, the separator and the title above it: 3 × 24 + 9 = 81. Its middle on the
        // select's: 300 + 14 - 12 = its top, 302; the frame 5 + 81 higher.
        assert_eq!(aligned_top(&select(), 4, fit(300.0)), 302.0 - 5.0 - 81.0);
        assert_eq!(
            aligned_top(&select(), 0, fit(300.0)),
            302.0 - 5.0,
            "the first item"
        );
    }

    #[test]
    fn with_nothing_chosen_the_first_row_lies_over_the_select() {
        assert_eq!(aligned_top(&select(), -1, fit(300.0)), 297.0);
        assert_eq!(aligned_top(&select(), 99, fit(300.0)), 297.0);
    }

    #[test]
    fn a_separator_not_drawn_takes_no_room() {
        let entries = vec![
            entry(MenuEntryKind::Separator, "", false),
            entry(MenuEntryKind::Item, "Size", false),
            entry(MenuEntryKind::Separator, "", false),
            entry(MenuEntryKind::Separator, "", false),
            entry(MenuEntryKind::Item, "Name", false),
        ];
        // Above Name: Size and one separator; the leading and the repeated one are not drawn.
        assert_eq!(aligned_top(&entries, 4, fit(300.0)), 297.0 - 24.0 - 9.0);
    }

    #[test]
    fn near_the_top_edge_the_list_keeps_the_margin() {
        assert_eq!(aligned_top(&select(), 6, fit(0.0)), 8.0);
    }

    #[test]
    fn near_the_bottom_edge_the_list_keeps_the_margin() {
        assert_eq!(aligned_top(&select(), 0, fit(572.0)), 600.0 - 8.0 - LIST);
    }

    #[test]
    fn a_list_taller_than_the_window_keeps_the_top_margin() {
        let long: Vec<MenuEntry> = (0..30)
            .map(|_| entry(MenuEntryKind::Item, "Item", false))
            .collect();
        assert_eq!(aligned_top(&long, 25, fit(300.0)), 8.0);
        assert_eq!(aligned_top(&long, 0, fit(300.0)), 8.0);
    }

    #[test]
    fn an_unknown_window_moves_nothing() {
        let fit = ListFit {
            window: 0.0,
            ..fit(0.0)
        };
        assert_eq!(aligned_top(&select(), 4, fit), 2.0 - 5.0 - 81.0);
    }

    #[test]
    fn an_empty_query_shows_every_entry() {
        assert_eq!(matches(&select(), ""), [0, 1, 2, 3, 4, 5, 6]);
        assert_eq!(matches(&select(), "  "), [0, 1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn a_query_keeps_the_items_holding_it_anywhere_ignoring_case() {
        assert_eq!(
            matches(&select(), "E"),
            [0, 1, 3, 4, 5, 6],
            "Size, Name, the title, Modified, Allocated (disabled, still shown), Accessed"
        );
        assert_eq!(matches(&select(), " am "), [1], "trimmed: Name");
        assert!(matches(&select(), "x").is_empty(), "nothing matches");
    }

    #[test]
    fn a_title_stays_only_above_a_shown_item_and_separators_go() {
        assert_eq!(
            matches(&select(), "ified"),
            [3, 4],
            "the title above Modified"
        );
        assert_eq!(
            matches(&select(), "allo"),
            [3, 5],
            "a disabled item is shown"
        );
        assert_eq!(
            matches(&select(), "iz"),
            [0],
            "no separator, no title without items"
        );
    }

    #[test]
    fn an_item_is_found_by_its_keywords_too() {
        let mut entries = select();
        entries[4].keywords = "Changed Written".into();
        assert_eq!(
            matches(&entries, "writ"),
            [3, 4],
            "Modified, by a keyword, case ignored"
        );
        assert_eq!(matches(&entries, "ified"), [3, 4], "the label still counts");
        assert!(
            matches(&select(), "writ").is_empty(),
            "no keyword, no match"
        );
    }

    #[test]
    fn source_index_maps_a_shown_row_back() {
        assert_eq!(
            source_index(&select(), "e", 3),
            4,
            "the fourth row shown is Modified"
        );
        assert_eq!(source_index(&select(), "", 5), 5);
        assert_eq!(
            source_index(&select(), "e", 5),
            6,
            "the last row shown is Accessed"
        );
        assert_eq!(source_index(&select(), "e", 6), -1, "past the end");
        assert_eq!(source_index(&select(), "e", -1), -1);
    }

    /// § 6.19: «perche» finds «Perché», «e» finds «Èxtra», and an accent typed finds the plain word.
    #[test]
    fn the_search_ignores_accents() {
        let entries = vec![
            entry(MenuEntryKind::Item, "Perché", false),
            entry(MenuEntryKind::Item, "Èxtra", false),
            entry(MenuEntryKind::Item, "Size", false),
        ];
        assert_eq!(matches(&entries, "perche"), [0]);
        assert_eq!(matches(&entries, "EX"), [1]);
        assert_eq!(matches(&entries, "sìze"), [2]);
    }
}
