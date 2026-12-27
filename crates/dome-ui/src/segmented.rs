//! The segmented control's walk over its segments
//! (`crates/dome-ui/ui/components/segmented-control/segmented-control.slint`): the arrow keys, Home and End skip the
//! disabled segments. The walk is the one every row with a single Tab stop shares, [`crate::roving`]; `segmented_nav!`
//! wires it to an app's `SegmentedNav` global.

pub use crate::roving::{edge, step};

/// Writes `pub fn install_segmented_nav(window)` in the calling module: it wires a window's `SegmentedNav` global
/// (`crates/dome-ui/ui/components/segmented-control/segmented-control.slint`) to [`crate::segmented`], as
/// [`crate::menu_nav!`] does for menus:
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
