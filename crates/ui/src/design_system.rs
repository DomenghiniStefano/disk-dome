//! Wires Dome UI's Rust half (`crates/dome-ui`) to this app's generated Slint code: `install` on every window.
//!
//! Four lists, each one item per line in alphabetical order by component (the imports, the macros, the bounds and the
//! calls): a new component adds one line to each, so two components added on two branches do not meet on a line.

use crate::generated::BreadcrumbFit;
use crate::generated::BreadcrumbItem;
use crate::generated::MenuEntry;
use crate::generated::MenuEntryKind;
use crate::generated::MenuNav;
use crate::generated::OptionCardItem;
use crate::generated::OptionCardNav;
use crate::generated::RadioItem;
use crate::generated::RadioNav;
use crate::generated::SegmentedItem;
use crate::generated::SegmentedNav;
use crate::generated::SelectNav;
use crate::generated::TabItem;
use crate::generated::TabNav;
use crate::generated::TableColumnKind;
use crate::generated::TableNav;
use crate::generated::ToolBarFit;
use crate::generated::ToolBarItem;
use crate::generated::ToolBarItemKind;

dome_ui::breadcrumb_fit!(BreadcrumbFit, BreadcrumbItem, MenuEntry);
dome_ui::menu_nav!(MenuNav, MenuEntry, MenuEntryKind);
dome_ui::option_card_nav!(OptionCardNav, OptionCardItem);
dome_ui::radio_nav!(RadioNav, RadioItem);
dome_ui::segmented_nav!(SegmentedNav, SegmentedItem);
dome_ui::select_nav!(SelectNav, MenuEntry, MenuEntryKind);
dome_ui::table_nav!(TableNav, TableColumnKind);
dome_ui::tab_nav!(TabNav, TabItem, MenuEntry, MenuEntryKind);
dome_ui::tool_bar_fit!(
    ToolBarFit,
    ToolBarItem,
    ToolBarItemKind,
    MenuEntry,
    MenuEntryKind
);

/// Wires every Dome UI global of a window: call it once per window.
pub fn install<'a, T>(window: &'a T)
where
    T: slint::ComponentHandle,
    BreadcrumbFit<'a>: slint::Global<'a, T>,
    MenuNav<'a>: slint::Global<'a, T>,
    OptionCardNav<'a>: slint::Global<'a, T>,
    RadioNav<'a>: slint::Global<'a, T>,
    SegmentedNav<'a>: slint::Global<'a, T>,
    SelectNav<'a>: slint::Global<'a, T>,
    TableNav<'a>: slint::Global<'a, T>,
    TabNav<'a>: slint::Global<'a, T>,
    ToolBarFit<'a>: slint::Global<'a, T>,
{
    install_breadcrumb_fit(window);
    install_menu_nav(window);
    install_option_card_nav(window);
    install_radio_nav(window);
    install_segmented_nav(window);
    install_select_nav(window);
    install_table_nav(window);
    install_tab_nav(window);
    install_tool_bar_fit(window);
}
