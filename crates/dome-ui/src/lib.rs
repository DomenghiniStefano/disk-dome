//! Dome UI, the Dome apps' design system (`docs/design-system.md`). Its Slint half is `ui/`, a Slint library an app
//! imports as `@dome-ui` (`slint-project.json`, wired in the app's `build.rs`); this is its Rust half: what the
//! components ask Rust for, as pure functions, and the macro that wires them to an app's generated globals.

pub mod breadcrumb;
pub mod elide;
pub mod menu;
pub mod radio;
pub mod roving;
pub mod segmented;
pub mod select;
pub mod table;
pub mod table_columns;
pub mod tool_bar;

/// Writes `pub fn install_menu_nav(window)` in the calling module: it wires a window's `MenuNav` global (`§ 5.16`) to
/// [`menu`]. The app names its own generated types, since each app compiles the Slint half itself:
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
                    disabled: entry.disabled,
                    checked: entry.checked,
                })
                .collect()
        }
    };
}

/// Writes `pub fn install_segmented_nav(window)` in the calling module: it wires a window's `SegmentedNav` global (§ 5.6)
/// to [`segmented`], as [`menu_nav!`] does for menus:
///
/// ```ignore
/// use crate::generated::{SegmentedNav, SegmentedItem};
/// dome_ui::segmented_nav!(SegmentedNav, SegmentedItem);
/// ```
#[macro_export]
macro_rules! segmented_nav {
    ($nav:ident, $item:ident) => {
        $crate::roving_nav!(install_segmented_nav, $nav, $item);
    };
}

/// Writes `pub fn install_tab_nav(window)` in the calling module: it wires a window's `TabNav` global (§ 5.7) to
/// [`roving`], and builds the overflow menu's entries (one radio item per tab, the current one checked, its index as
/// the entry's `id`) with the app's own `MenuEntry`:
///
/// ```ignore
/// use crate::generated::{MenuEntry, MenuEntryKind, TabItem, TabNav};
/// dome_ui::tab_nav!(TabNav, TabItem, MenuEntry, MenuEntryKind);
/// ```
#[macro_export]
macro_rules! tab_nav {
    ($nav:ident, $item:ident, $entry:ident, $kind:ident) => {
        $crate::roving_nav!(install_tab_nav_walk, $nav, $item);

        /// Wires the window's `TabNav` global: the walk over the tabs and the overflow menu.
        pub fn install_tab_nav<'a, T>(window: &'a T)
        where
            T: slint::ComponentHandle,
            $nav<'a>: slint::Global<'a, T>,
        {
            install_tab_nav_walk(window);
            window.global::<$nav>().on_entries(|items, current| {
                let entries: Vec<$entry> = slint::Model::iter(&items)
                    .enumerate()
                    .map(|(index, item)| $entry {
                        id: index.to_string().into(),
                        kind: $kind::Radio,
                        label: item.text,
                        disabled: item.disabled,
                        // A tab's tooltip says why it is disabled; an enabled one's adds nothing to the menu.
                        reason: if item.disabled {
                            item.tooltip
                        } else {
                            slint::SharedString::default()
                        },
                        checked: i32::try_from(index).is_ok_and(|index| index == current),
                        ..Default::default()
                    })
                    .collect();
                slint::ModelRc::new(slint::VecModel::from(entries))
            });
        }
    };
}

/// Writes `pub fn $install(window)`: it wires the `step` and `edge` callbacks of a row with one Tab stop (a
/// `SegmentedNav`, a `TabNav`) to [`roving`]. Shared by [`segmented_nav!`] and [`tab_nav!`]; not for apps.
#[doc(hidden)]
#[macro_export]
macro_rules! roving_nav {
    ($install:ident, $nav:ident, $item:ident) => {
        /// Wires the window's walk over its items to `dome_ui::roving`.
        pub fn $install<'a, T>(window: &'a T)
        where
            T: slint::ComponentHandle,
            $nav<'a>: slint::Global<'a, T>,
        {
            /// Which items are disabled, as `dome_ui::roving` reads them.
            fn disabled(items: &slint::ModelRc<$item>) -> Vec<bool> {
                slint::Model::iter(items)
                    .map(|item| item.disabled)
                    .collect()
            }

            let nav = window.global::<$nav>();
            nav.on_step(|items, from, forward, wrap| {
                $crate::roving::step(&disabled(&items), from, forward, wrap)
            });
            nav.on_edge(|items, last| $crate::roving::edge(&disabled(&items), last));
        }
    };
}

/// Writes `pub fn install_radio_nav(window)` in the calling module: it wires a window's `RadioNav` global (§ 5.8) to
/// [`roving`], the walk the segmented control and the tabs share:
///
/// ```ignore
/// use crate::generated::{RadioNav, RadioItem};
/// dome_ui::radio_nav!(RadioNav, RadioItem);
/// ```
#[macro_export]
macro_rules! radio_nav {
    ($nav:ident, $item:ident) => {
        $crate::roving_nav!(install_radio_nav, $nav, $item);
    };
}

/// Writes `pub fn install_option_card_nav(window)` in the calling module: it wires a window's `OptionCardNav` global
/// (§ 5.9) to [`roving`], the walk the radio group shares, so option cards move as radio buttons do:
///
/// ```ignore
/// use crate::generated::{OptionCardNav, OptionCardItem};
/// dome_ui::option_card_nav!(OptionCardNav, OptionCardItem);
/// ```
#[macro_export]
macro_rules! option_card_nav {
    ($nav:ident, $item:ident) => {
        $crate::roving_nav!(install_option_card_nav, $nav, $item);
    };
}

/// Writes `pub fn install_select_nav(window)` in the calling module: it wires a window's `SelectNav` global (§ 5.5) to
/// [`select`]. It reads the entries through the helper [`menu_nav!`] writes, so it goes in the same module, after it:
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
        }
    };
}

/// Writes `pub fn install_breadcrumb_fit(window)` in the calling module: it wires a window's `BreadcrumbFit` global
/// (§ 5.13) to [`breadcrumb`], as [`menu_nav!`] does for menus. The folded segments become the entries of the «…»
/// menu, so the app names its `MenuEntry` too:
///
/// ```ignore
/// use crate::generated::{BreadcrumbFit, BreadcrumbItem, MenuEntry};
/// dome_ui::breadcrumb_fit!(BreadcrumbFit, BreadcrumbItem, MenuEntry);
/// ```
#[macro_export]
macro_rules! breadcrumb_fit {
    ($fit:ident, $item:ident, $entry:ident) => {
        /// Wires the window's `BreadcrumbFit` global to `dome_ui::breadcrumb`.
        pub fn install_breadcrumb_fit<'a, T>(window: &'a T)
        where
            T: slint::ComponentHandle,
            $fit<'a>: slint::Global<'a, T>,
        {
            let fit = window.global::<$fit>();
            fit.on_with_width(|widths, index, width| {
                let widths = $crate::breadcrumb::with_width(&dome_ui_widths(&widths), index, width);
                slint::ModelRc::new(slint::VecModel::from(widths))
            });
            fit.on_total(|widths, count| {
                $crate::breadcrumb::total(&dome_ui_widths(&widths), dome_ui_count(count))
            });
            fit.on_first_shown(|widths, count, available, ellipsis, keep_first| {
                $crate::breadcrumb::first_shown(
                    &dome_ui_widths(&widths),
                    dome_ui_count(count),
                    available,
                    ellipsis,
                    keep_first,
                )
            });
            fit.on_hidden(|items, first_shown, keep_first| {
                let count = slint::Model::row_count(&items);
                let range = $crate::breadcrumb::hidden(first_shown, count, keep_first);
                let entries: Vec<$entry> = slint::Model::iter(&items)
                    .enumerate()
                    .filter(|(index, _)| range.contains(index))
                    .map(|(index, item): (usize, $item)| $entry {
                        id: index.to_string().into(),
                        label: item.text,
                        icon: item.icon,
                        ..Default::default()
                    })
                    .collect();
                slint::ModelRc::new(slint::VecModel::from(entries))
            });
            // Last: the segments built before this call hand their widths over again.
            fit.set_wired(true);
        }

        /// The widths Slint measured, as plain numbers.
        fn dome_ui_widths(widths: &slint::ModelRc<f32>) -> Vec<f32> {
            slint::Model::iter(widths).collect()
        }

        /// A count from Slint, never negative.
        fn dome_ui_count(count: i32) -> usize {
            usize::try_from(count).unwrap_or(0)
        }
    };
}

/// Writes `pub fn install_tool_bar_fit(window)` in the calling module: it wires a window's `ToolBarFit` global (§ 5.25)
/// to [`tool_bar`], with the breadcrumb's [`breadcrumb::with_width`] and [`breadcrumb::total`] for the items' widths.
/// The folded items become entries of the «⋯» menu, so the app names its `MenuEntry` and `MenuEntryKind` too:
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
                        $kind::Button | $kind::Toggle => false,
                    })
                    .collect()
            }

            /// A folded item as an entry of the «⋯» menu: a button an item, a toggle a check box item.
            fn entry(item: $item) -> $entry {
                $entry {
                    kind: match item.kind {
                        $kind::Button => $entry_kind::Item,
                        $kind::Toggle => $entry_kind::Checkbox,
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
            fit.on_with_width(|widths, index, width| {
                let widths = $crate::breadcrumb::with_width(&widths_of(&widths), index, width);
                slint::ModelRc::new(slint::VecModel::from(widths))
            });
            fit.on_total(|widths, count| {
                $crate::breadcrumb::total(&widths_of(&widths), usize::try_from(count).unwrap_or(0))
            });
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
                if slint::Model::row_count(&more_entries) > 0 {
                    // The menu draws no separator at its start, so an app menu alone starts clean.
                    entries.push($entry {
                        kind: $entry_kind::Separator,
                        ..Default::default()
                    });
                    entries.extend(slint::Model::iter(&more_entries));
                }
                slint::ModelRc::new(slint::VecModel::from(entries))
            });
            fit.on_folded_index(|items, shown_count, id| {
                let ids: Vec<slint::SharedString> =
                    slint::Model::iter(&items).map(|item| item.id).collect();
                let ids: Vec<&str> = ids.iter().map(slint::SharedString::as_str).collect();
                $crate::tool_bar::folded_index(&ids, shown_count, &id)
            });
            // Last: the items measured as the window was created hand their widths over again, now answered.
            fit.set_wired(true);
        }
    };
}
