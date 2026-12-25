//! What several component tests of this crate read the same way (`CLAUDE.md` › Implementation rules: test helpers
//! have one home).

use i_slint_backend_testing::ElementHandle;
use slint::ComponentHandle;

/// What the tooltip showing says, if one shows: wherever it is drawn, in the window or over a popup.
pub fn bubble(harness: &impl ComponentHandle) -> Option<String> {
    ElementHandle::find_by_element_type_name(harness, "TooltipBubble")
        .next()
        .and_then(|bubble| bubble.accessible_label())
        .map(|text| text.to_string())
}
