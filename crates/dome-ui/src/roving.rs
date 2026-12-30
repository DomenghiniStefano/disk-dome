//! The walk over a row of items with one Tab stop (roving focus), shared by the segmented control
//! (`crates/dome-ui/ui/components/segmented-control/segmented-control.slint`), the radios and the option cards
//! (`crate::radio`), the chips of a chip group (`crate::chip_group`), the tabs
//! (`crates/dome-ui/ui/components/tabs/tabs.slint`) and the toolbar (`crate::tool_bar`): the arrow keys, Home and End
//! skip the disabled items, which Slint cannot do itself since its functions have no loops. Pure functions over the
//! items' `disabled` flags; `segmented_nav!`, `radio_nav!`, `option_card_nav!`, `chip_group_nav!` and `tab_nav!` wire
//! them to an app's `SegmentedNav`, `RadioNav`, `OptionCardNav`, `ChipGroupNav` and `TabNav` globals, and
//! `tool_bar_fit!` to its `ToolBarFit`.

/// The indices of the items the keyboard can choose, in order.
fn enabled(disabled: &[bool]) -> Vec<i32> {
    disabled
        .iter()
        .enumerate()
        .filter(|&(_, &off)| !off)
        .filter_map(|(index, _)| i32::try_from(index).ok())
        .collect()
}

/// The first or the last enabled item; -1 with none.
pub fn edge(disabled: &[bool], last: bool) -> i32 {
    let enabled = enabled(disabled);
    let found = if last {
        enabled.last()
    } else {
        enabled.first()
    };
    found.copied().unwrap_or(-1)
}

/// The nearest enabled item after `from` (`forward`) or before it. At the end, `wrap` goes round to the other end;
/// otherwise the choice stays where it is, or, on an item disabled after it was chosen, on the nearest enabled one.
/// With nothing chosen (`from` out of range), the first enabled item going forward and the last going back.
/// -1 with no enabled item.
pub fn step(disabled: &[bool], from: i32, forward: bool, wrap: bool) -> i32 {
    let enabled = enabled(disabled);
    let (Some(&first), Some(&last)) = (enabled.first(), enabled.last()) else {
        return -1;
    };
    let in_range = usize::try_from(from).is_ok_and(|index| index < disabled.len());
    if !in_range {
        return if forward { first } else { last };
    }
    let next = if forward {
        enabled.iter().copied().find(|&index| index > from)
    } else {
        enabled.iter().rev().copied().find(|&index| index < from)
    };
    let other_end = if forward { first } else { last };
    let this_end = if forward { last } else { first };
    match next {
        Some(index) => index,
        None if wrap => other_end,
        None if enabled.contains(&from) => from,
        None => this_end,
    }
}

/// Writes `pub fn install_tab_nav(window)` in the calling module: it wires a window's `TabNav` global
/// (`crates/dome-ui/ui/components/tabs/tabs.slint`) to [`crate::roving`] and to `tab_menu_entries`, which it writes
/// too: the overflow menu's entries (one radio item per tab, the current one checked, its index as the entry's `id`)
/// with the app's own `MenuEntry`, for any other bar of tabs with a «⋯» menu (DiskDome's drive tabs):
///
/// ```ignore
/// use crate::generated::{MenuEntry, MenuEntryKind, TabItem, TabNav};
/// dome_ui::tab_nav!(TabNav, TabItem, MenuEntry, MenuEntryKind);
/// ```
#[macro_export]
macro_rules! tab_nav {
    ($nav:ident, $item:ident, $entry:ident, $kind:ident) => {
        $crate::roving_nav!(install_tab_nav_walk, $nav, $item);

        /// A bar of tabs' «⋯» menu: one radio item per tab, `current` checked, the id its place in the bar.
        pub fn tab_menu_entries(items: impl Iterator<Item = $item>, current: i32) -> Vec<$entry> {
            items
                .enumerate()
                .map(|(index, item)| $entry {
                    id: index.to_string().into(),
                    kind: $kind::Radio,
                    label: item.text,
                    disabled: item.disabled,
                    reason: $crate::menu::reason(item.disabled, item.tooltip),
                    checked: i32::try_from(index).is_ok_and(|index| index == current),
                    ..Default::default()
                })
                .collect()
        }

        /// Wires the window's `TabNav` global: the walk over the tabs and the overflow menu.
        pub fn install_tab_nav<'a, T>(window: &'a T)
        where
            T: slint::ComponentHandle,
            $nav<'a>: slint::Global<'a, T>,
        {
            install_tab_nav_walk(window);
            window.global::<$nav>().on_entries(|items, current| {
                slint::ModelRc::new(slint::VecModel::from(tab_menu_entries(
                    slint::Model::iter(&items),
                    current,
                )))
            });
        }
    };
}

/// Writes `pub fn $install(window)`: it wires the `step` and `edge` callbacks of a row with one Tab stop (a
/// `SegmentedNav`, a `TabNav`) to [`crate::roving`]. Shared by [`crate::segmented_nav!`], [`crate::radio_nav!`],
/// [`crate::option_card_nav!`], [`crate::chip_group_nav!`] and [`tab_nav!`]; not for apps.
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

#[cfg(test)]
mod tests {
    use super::{edge, step};

    /// Four items, the second disabled.
    const SECOND_OFF: [bool; 4] = [false, true, false, false];

    #[test]
    fn arrows_skip_a_disabled_item() {
        assert_eq!(step(&SECOND_OFF, 0, true, false), 2);
        assert_eq!(step(&SECOND_OFF, 2, false, false), 0);
    }

    #[test]
    fn the_ends_stop_or_wrap() {
        assert_eq!(step(&SECOND_OFF, 3, true, false), 3);
        assert_eq!(step(&SECOND_OFF, 3, true, true), 0);
        assert_eq!(step(&SECOND_OFF, 0, false, false), 0);
        assert_eq!(step(&SECOND_OFF, 0, false, true), 3);
    }

    #[test]
    fn with_no_valid_choice_the_arrows_start_at_an_end() {
        assert_eq!(step(&SECOND_OFF, -1, true, false), 0);
        assert_eq!(step(&SECOND_OFF, 9, false, false), 3);
        // The chosen item was disabled after it was chosen: the arrow goes on from it.
        assert_eq!(step(&SECOND_OFF, 1, true, false), 2);
        assert_eq!(step(&SECOND_OFF, 1, false, false), 0);
        // ... and with nothing beyond it, back to the nearest enabled one.
        assert_eq!(step(&[false, true], 1, true, false), 0);
    }

    #[test]
    fn nothing_enabled_gives_no_item() {
        assert_eq!(step(&[true, true], 0, true, true), -1);
        assert_eq!(edge(&[true, true], false), -1);
        assert_eq!(edge(&[], true), -1);
    }

    #[test]
    fn home_and_end_are_the_enabled_ends() {
        assert_eq!(edge(&[true, false, false, true], false), 1);
        assert_eq!(edge(&[true, false, false, true], true), 2);
    }
}
