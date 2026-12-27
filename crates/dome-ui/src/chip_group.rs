//! The chip group's walk over its chips (`crates/dome-ui/ui/components/chip/chip-group.slint`): the arrow keys, Home
//! and End skip the disabled chips, which Slint cannot do itself since its functions have no loops. It is the walk
//! every group with one Tab stop shares ([`crate::roving`]), so chips move as radios, segments and tabs do;
//! `chip_group_nav!` wires it to an app's `ChipGroupNav`.

/// Writes `pub fn install_chip_group_nav(window)` in the calling module: it wires a window's `ChipGroupNav` global
/// (`crates/dome-ui/ui/components/chip/chip-group.slint`) to [`crate::roving`]:
///
/// ```ignore
/// use crate::generated::{ChipGroupItem, ChipGroupNav};
/// dome_ui::chip_group_nav!(ChipGroupNav, ChipGroupItem);
/// ```
#[macro_export]
macro_rules! chip_group_nav {
    ($nav:ident, $item:ident) => {
        $crate::roving_nav!(install_chip_group_nav, $nav, $item);
    };
}
