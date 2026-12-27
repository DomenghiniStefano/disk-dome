//! The toolbar's fit (`crates/dome-ui/ui/components/tool-bar/tool-bar.slint`): how many of a `ToolBar`'s or
//! `PanelHeader`'s items show before the rest fold into its «⋯» menu, which Slint cannot work out itself since its
//! functions have no loops. Pure functions over the items' natural widths, measured by the Slint half and kept by
//! [`crate::child_widths`]; `tool_bar_fit!` wires them to an app's `ToolBarFit` global. Its keyboard walk (one Tab
//! stop) is [`crate::roving`]'s, over the places [`skipped`] lists for each group of items, [`joined`] into one.

use std::ops::Range;

use crate::to_int;

/// Lengths from Slint's layout are floats: a row this close to its width still fits.
const FIT_TOLERANCE: f32 = 0.01;

/// How many items show, from the first. All of them when they fit `available` (with the «⋯» button after them when
/// `keep_more`, for an app menu that always shows). Otherwise the most that fit with `gap` and the «⋯» button (`more`)
/// after them, or the button alone when none does. A separator never ends the row: it folds with the item after it.
///
/// Each width is an item with the gap before it (none before the first); `separators` says which items are
/// separators. Widths not yet measured count as 0.
pub fn shown_count(
    widths: &[f32],
    separators: &[bool],
    available: f32,
    gap: f32,
    more: f32,
    keep_more: bool,
) -> i32 {
    let count = separators.len();
    let width = |index: usize| widths.get(index).copied().unwrap_or(0.0);
    let prefix = |shown: usize| (0..shown).map(width).sum::<f32>();
    let fits = |row: f32| row <= available + FIT_TOLERANCE;
    let with_more = |shown: usize| {
        if shown == 0 {
            more
        } else {
            prefix(shown) + gap + more
        }
    };
    if (!keep_more && fits(prefix(count))) || (keep_more && fits(with_more(count))) {
        return to_int(count);
    }
    let mut shown = (0..count)
        .rev()
        .find(|&shown| fits(with_more(shown)))
        .unwrap_or(0);
    while shown > 0 && separators[shown - 1] {
        shown -= 1;
    }
    to_int(shown)
}

/// The folded items: from `shown_count` to the end. Empty when everything shows.
pub fn folded(shown_count: i32, count: usize) -> Range<usize> {
    let start = usize::try_from(shown_count).unwrap_or(0).min(count);
    start..count
}

/// The index of the folded item whose id is `id`, or -1 when none is (the id is one of the menu's other entries).
pub fn folded_index(ids: &[&str], shown_count: i32, id: &str) -> i32 {
    folded(shown_count, ids.len())
        .find(|&index| ids[index] == id)
        .map_or(-1, to_int)
}

/// The places of the keyboard's walk, one per item and then the «⋯» button, each `true` where the walk skips it: a
/// separator, a disabled item, a folded one (it is in the menu), and the «⋯» when it does not show (`more` false).
/// [`crate::roving::step`] and [`crate::roving::edge`] read them as their `disabled` flags.
pub fn skipped(separators: &[bool], disabled: &[bool], shown_count: i32, more: bool) -> Vec<bool> {
    let folded = folded(shown_count, separators.len());
    separators
        .iter()
        .zip(disabled)
        .enumerate()
        .map(|(index, (&separator, &off))| separator || off || folded.contains(&index))
        .chain(std::iter::once(!more))
        .collect()
}

/// The walk over a bar's two groups of items: the start group's places, then the end group's with the «⋯» after them,
/// each as [`skipped`] lists them. The start group's own «⋯» place is dropped: the button comes after the end group.
pub fn joined(mut start: Vec<bool>, end: Vec<bool>) -> Vec<bool> {
    start.pop();
    start.extend(end);
    start
}

/// Writes `pub fn install_tool_bar_fit(window)` in the calling module: it wires a window's `ToolBarFit` global to
/// [`crate::tool_bar`]. The folded items become entries of the «⋯» menu, so the app names its `MenuEntry` and
/// `MenuEntryKind` too:
///
/// ```ignore
/// use crate::generated::{MenuEntry, MenuEntryKind, ToolBarFit, ToolBarItem, ToolBarItemKind};
/// dome_ui::tool_bar_fit!(ToolBarFit, ToolBarItem, ToolBarItemKind, MenuEntry, MenuEntryKind);
/// ```
#[macro_export]
macro_rules! tool_bar_fit {
    ($fit:ident, $item:ident, $kind:ident, $entry:ident, $entry_kind:ident) => {
        /// Wires the window's `ToolBarFit` global to `dome_ui::tool_bar`.
        pub fn install_tool_bar_fit<'a, T>(window: &'a T)
        where
            T: slint::ComponentHandle,
            $fit<'a>: slint::Global<'a, T>,
        {
            /// The widths Slint measured, as plain numbers.
            fn widths_of(widths: &slint::ModelRc<f32>) -> Vec<f32> {
                slint::Model::iter(widths).collect()
            }

            /// Which items are separators, as `dome_ui::tool_bar` reads them.
            fn separators(items: &slint::ModelRc<$item>) -> Vec<bool> {
                slint::Model::iter(items)
                    .map(|item| match item.kind {
                        $kind::Separator => true,
                        $kind::Button | $kind::Toggle | $kind::Link => false,
                    })
                    .collect()
            }

            /// A folded item as an entry of the «⋯» menu: a button or a link an item, a toggle a check box item, or a
            /// radio item in a single-choice group.
            fn entry(item: $item) -> $entry {
                $entry {
                    kind: match item.kind {
                        $kind::Button | $kind::Link => $entry_kind::Item,
                        $kind::Toggle if item.group.is_empty() => $entry_kind::Checkbox,
                        $kind::Toggle => $entry_kind::Radio,
                        $kind::Separator => $entry_kind::Separator,
                    },
                    id: item.id,
                    label: item.text,
                    icon: item.icon,
                    shortcut: item.tooltip_shortcut,
                    disabled: item.disabled,
                    // A disabled item's tooltip says why; an enabled one's adds nothing to the menu.
                    reason: if item.disabled {
                        item.tooltip
                    } else {
                        slint::SharedString::default()
                    },
                    checked: item.checked,
                    ..Default::default()
                }
            }

            let fit = window.global::<$fit>();
            fit.on_shown_count(|items, widths, available, gap, more, keep_more| {
                $crate::tool_bar::shown_count(
                    &widths_of(&widths),
                    &separators(&items),
                    available,
                    gap,
                    more,
                    keep_more,
                )
            });
            fit.on_entries(|items, shown_count, more_entries| {
                let range = $crate::tool_bar::folded(shown_count, slint::Model::row_count(&items));
                let mut entries: Vec<$entry> = slint::Model::iter(&items)
                    .enumerate()
                    .filter(|(index, _)| range.contains(index))
                    .map(|(_, item)| entry(item))
                    .collect();
                // The menu draws no separator at its start, so an app menu alone starts clean; entries that already
                // start with one (another group's, chained) get no second.
                let needs_separator = slint::Model::row_data(&more_entries, 0)
                    .is_some_and(|first| !matches!(first.kind, $entry_kind::Separator));
                if needs_separator {
                    entries.push($entry {
                        kind: $entry_kind::Separator,
                        ..Default::default()
                    });
                }
                entries.extend(slint::Model::iter(&more_entries));
                slint::ModelRc::new(slint::VecModel::from(entries))
            });
            fit.on_folded_index(|items, shown_count, id| {
                let ids: Vec<slint::SharedString> =
                    slint::Model::iter(&items).map(|item| item.id).collect();
                let ids: Vec<&str> = ids.iter().map(slint::SharedString::as_str).collect();
                $crate::tool_bar::folded_index(&ids, shown_count, &id)
            });

            /// The walk's places, as `dome_ui::roving` reads them.
            fn skipped(items: &slint::ModelRc<$item>, shown_count: i32, more: bool) -> Vec<bool> {
                let disabled: Vec<bool> = slint::Model::iter(items)
                    .map(|item| item.disabled)
                    .collect();
                $crate::tool_bar::skipped(&separators(items), &disabled, shown_count, more)
            }
            /// Both groups' places in one walk, the «⋯» last.
            fn walk(
                items: &slint::ModelRc<$item>,
                shown_count: i32,
                end_items: &slint::ModelRc<$item>,
                end_shown_count: i32,
                more: bool,
            ) -> Vec<bool> {
                $crate::tool_bar::joined(
                    skipped(items, shown_count, false),
                    skipped(end_items, end_shown_count, more),
                )
            }
            fit.on_step(
                |items, shown_count, end_items, end_shown_count, more, from, forward, wrap| {
                    let places = walk(&items, shown_count, &end_items, end_shown_count, more);
                    $crate::roving::step(&places, from, forward, wrap)
                },
            );
            fit.on_edge(
                |items, shown_count, end_items, end_shown_count, more, last| {
                    let places = walk(&items, shown_count, &end_items, end_shown_count, more);
                    $crate::roving::edge(&places, last)
                },
            );
        }
    };
}

#[cfg(test)]
mod tests {
    use super::{folded, folded_index, joined, shown_count, skipped};

    /// Four buttons 60 wide (40 for the first, which has no gap before it), then a separator (9) and a button.
    const WIDTHS: [f32; 6] = [40.0, 60.0, 60.0, 60.0, 9.0, 40.0];
    const SEPARATORS: [bool; 6] = [false, false, false, false, true, false];
    const GAP: f32 = 4.0;
    /// The «⋯» button.
    const MORE: f32 = 28.0;

    #[test]
    fn a_row_that_fits_folds_nothing() {
        // 40 + 60 * 3 + 9 + 40 = 269.
        assert_eq!(
            shown_count(&WIDTHS, &SEPARATORS, 269.0, GAP, MORE, false),
            6
        );
        assert!(folded(6, 6).is_empty());
    }

    #[test]
    fn the_last_items_fold_and_leave_room_for_the_menu() {
        // 255: not all, nor five with the menu (229 + 4 + 28 = 261); four with it: 40 + 60 * 3 + 4 + 28 = 252.
        assert_eq!(
            shown_count(&WIDTHS, &SEPARATORS, 255.0, GAP, MORE, false),
            4
        );
        assert_eq!(folded(4, 6), 4..6);
        // 40 + 60 + 4 + 28 = 132 fits two.
        assert_eq!(
            shown_count(&WIDTHS, &SEPARATORS, 140.0, GAP, MORE, false),
            2
        );
    }

    #[test]
    fn a_separator_never_ends_the_row() {
        // Five fit with the menu (40 + 180 + 9 + 4 + 28 = 261), but the fifth is the separator: the row stops at four.
        assert_eq!(
            shown_count(&WIDTHS, &SEPARATORS, 262.0, GAP, MORE, false),
            4
        );
    }

    #[test]
    fn the_menu_alone_when_nothing_fits() {
        assert_eq!(shown_count(&WIDTHS, &SEPARATORS, 50.0, GAP, MORE, false), 0);
        assert_eq!(shown_count(&WIDTHS, &SEPARATORS, 0.0, GAP, MORE, false), 0);
        assert_eq!(folded(0, 6), 0..6);
    }

    #[test]
    fn an_app_menu_keeps_room_for_its_button() {
        // Everything with the button: 269 + 4 + 28 = 301.
        assert_eq!(shown_count(&WIDTHS, &SEPARATORS, 301.0, GAP, MORE, true), 6);
        // 269 alone would fit without the button, but the button always shows.
        assert_eq!(shown_count(&WIDTHS, &SEPARATORS, 269.0, GAP, MORE, true), 4);
        // No items: the button alone.
        assert_eq!(shown_count(&[], &[], 10.0, GAP, MORE, true), 0);
    }

    #[test]
    fn widths_not_yet_measured_count_as_nothing() {
        assert_eq!(
            shown_count(&WIDTHS[..2], &SEPARATORS, 100.0, GAP, MORE, false),
            6
        );
    }

    #[test]
    fn a_folded_item_is_found_by_its_id() {
        let ids = ["back", "scan", "sep", "panel"];
        assert_eq!(folded_index(&ids, 2, "panel"), 3);
        assert_eq!(
            folded_index(&ids, 2, "back"),
            -1,
            "a shown item is not folded"
        );
        assert_eq!(folded_index(&ids, 2, "about"), -1, "an app menu entry");
        assert_eq!(folded_index(&ids, -1, "back"), 0);
    }

    #[test]
    fn the_walk_skips_separators_disabled_and_folded_items() {
        // A button, a disabled one, a separator, two buttons of which the last is folded, then the «⋯».
        let separators = [false, false, true, false, false];
        let disabled = [false, true, false, false, false];
        assert_eq!(
            skipped(&separators, &disabled, 4, true),
            [false, true, true, false, true, false]
        );
        assert_eq!(
            skipped(&separators, &disabled, 5, false),
            [false, true, true, false, false, true],
            "everything shows, no «⋯»"
        );
    }

    #[test]
    fn the_walk_runs_through_the_start_group_then_the_end_group_then_the_more_button() {
        // Start: a button and a folded one; end: a disabled button and a shown one; the «⋯» shows.
        let start = skipped(&[false, false], &[false, false], 1, false);
        let end = skipped(&[false, false], &[true, false], 2, true);
        assert_eq!(
            joined(start, end),
            [false, true, true, false, false],
            "the start group's own «⋯» place is dropped, the button comes last"
        );
    }
}
