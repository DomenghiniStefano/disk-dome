//! Dome UI, the Dome apps' design system (`README.md` is its map, `docs/slint.md` its rules). Its Slint half is `ui/`,
//! a Slint library an app imports as `@dome-ui` (`slint-project.json`, wired in the app's `build.rs`); this is its Rust
//! half: what the components ask Rust for, as pure functions, and the macros that wire them to an app's generated
//! globals. Each module holds its component's functions and, before its tests, the macro that wires them (`menu.rs`
//! defines `dome_ui::menu_nav!`, exported at the crate root), so a new component is a new module and one `pub mod` line
//! here, in alphabetical order.

pub mod breadcrumb;
pub mod chart;
pub mod child_widths;
pub mod chip_group;
pub mod elide;
pub mod fold;
pub mod menu;
pub mod model;
pub mod popup;
pub mod radio;
pub mod roving;
pub mod segmented;
pub mod select;
pub mod table;
pub mod table_columns;
pub mod table_typeahead;
pub mod tool_bar;
pub mod typeahead;

/// A count or a place as Slint's `int`: saturated rather than a panic if it ever did not fit.
pub fn to_int(count: impl TryInto<i32>) -> i32 {
    count.try_into().unwrap_or(i32::MAX)
}

/// A count or a place from Slint's `int`, as a `usize`: never negative, 0 for one that is.
pub fn to_count(count: i32) -> usize {
    usize::try_from(count).unwrap_or(0)
}

/// The item at a place Slint gives as an `int`: none for a negative place or one past the end.
pub fn at<T>(list: &[T], index: i32) -> Option<&T> {
    list.get(usize::try_from(index).ok()?)
}

/// Writes `pub fn install(window)` in the calling module, with every component's `install_*` function: it wires all of
/// a window's Dome UI globals to this crate. The app passes the path of its generated Slint module
/// (`dome_ui::install!(crate::generated)`); globals are per window, so every window calls `install` once.
///
/// This is the one list of components: a new component adds one line to each of its four groups (the imports, the
/// macro calls, the bounds and the calls), one item per line in alphabetical order by component, so two components added
/// on two branches do not meet on a line. One call is out of that order: `install_child_widths` comes last, since its
/// `wired` makes the rows measured as the window was built hand their widths over again, once every fit answers.
// The path is matched as tokens: a `path` fragment cannot be followed by `::{...}` in a `use`.
#[macro_export]
macro_rules! install {
    ($($gen:tt)+) => {
        use $($gen)+::{
            BreadcrumbFit,
            BreadcrumbItem,
            ChartAxis,
            ChartBar,
            ChartDelta,
            ChartPath,
            ChartPoint,
            ChartScale,
            ChartSegment,
            ChartSpan,
            ChildWidths,
            ChipGroupItem,
            ChipGroupNav,
            ElideNav,
            MenuEntry,
            MenuEntryKind,
            MenuNav,
            OptionCardItem,
            OptionCardNav,
            PopupPress,
            RadioItem,
            RadioNav,
            SegmentedItem,
            SegmentedNav,
            SelectNav,
            TabItem,
            TabNav,
            TableColumnKind,
            TableNav,
            ToolBarFit,
            ToolBarItem,
            ToolBarItemKind,
        };

        $crate::breadcrumb_fit!(BreadcrumbFit, BreadcrumbItem, MenuEntry);
        $crate::chart_path!(
            ChartPath,
            ChartBar,
            ChartSegment,
            ChartSpan,
            ChartAxis,
            ChartScale,
            ChartPoint,
            ChartDelta
        );
        $crate::child_widths!(ChildWidths);
        $crate::chip_group_nav!(ChipGroupNav, ChipGroupItem);
        $crate::elide_nav!(ElideNav);
        $crate::menu_nav!(MenuNav, MenuEntry, MenuEntryKind);
        $crate::option_card_nav!(OptionCardNav, OptionCardItem);
        $crate::popup_press!(PopupPress);
        $crate::radio_nav!(RadioNav, RadioItem);
        $crate::segmented_nav!(SegmentedNav, SegmentedItem);
        $crate::select_nav!(SelectNav, MenuEntry);
        $crate::tab_nav!(TabNav, TabItem, MenuEntry, MenuEntryKind);
        $crate::table_nav!(TableNav, TableColumnKind);
        $crate::tool_bar_fit!(
            ToolBarFit,
            ToolBarItem,
            ToolBarItemKind,
            MenuEntry,
            MenuEntryKind
        );

        /// Wires every Dome UI global of a window: call it once per window.
        pub fn install<'a, T>(window: &'a T)
        where
            T: slint::ComponentHandle + 'static,
            BreadcrumbFit<'a>: slint::Global<'a, T>,
            ChartPath<'a>: slint::Global<'a, T>,
            ChildWidths<'a>: slint::Global<'a, T>,
            ChipGroupNav<'a>: slint::Global<'a, T>,
            ElideNav<'a>: slint::Global<'a, T>,
            MenuNav<'a>: slint::Global<'a, T>,
            OptionCardNav<'a>: slint::Global<'a, T>,
            PopupPress<'a>: slint::Global<'a, T>,
            RadioNav<'a>: slint::Global<'a, T>,
            SegmentedNav<'a>: slint::Global<'a, T>,
            SelectNav<'a>: slint::Global<'a, T>,
            TabNav<'a>: slint::Global<'a, T>,
            TableNav<'a>: slint::Global<'a, T>,
            ToolBarFit<'a>: slint::Global<'a, T>,
        {
            install_breadcrumb_fit(window);
            install_chart_path(window);
            install_chip_group_nav(window);
            install_elide_nav(window);
            install_menu_nav(window);
            install_option_card_nav(window);
            install_popup_press(window);
            install_radio_nav(window);
            install_segmented_nav(window);
            install_select_nav(window);
            install_tab_nav(window);
            install_table_nav(window);
            install_tool_bar_fit(window);
            install_child_widths(window);
        }
    };
}

#[cfg(test)]
mod tests {
    use super::{at, to_int};

    #[test]
    fn a_place_inside_the_list_gives_its_item() {
        assert_eq!(at(&[10, 20, 30], 0), Some(&10));
        assert_eq!(at(&[10, 20, 30], 2), Some(&30));
    }

    #[test]
    fn a_negative_place_or_one_past_the_end_gives_none() {
        assert_eq!(at(&[10, 20, 30], -1), None);
        assert_eq!(at(&[10, 20, 30], 3), None);
    }

    #[test]
    fn a_count_too_large_for_an_int_is_saturated() {
        assert_eq!(to_int(7_u64), 7);
        assert_eq!(to_int(u64::MAX), i32::MAX);
        assert_eq!(to_int(usize::MAX), i32::MAX);
    }
}
