//! What a screen reader is told, read from the accessibility tree with Slint's test API (`docs/slint.md` ›
//! Off-screen tests): the elements of a name and a role, a description, a value, the tooltip showing, a click on a named
//! button. Behind the `testing` feature, which pulls `i-slint-backend-testing`.

use i_slint_backend_testing::{AccessibleRole, ElementHandle, ElementRoot};
use slint::platform::PointerEventButton;

use crate::Headless;

/// The elements a screen reader finds named `label` with `role`, popups included.
pub fn named(root: &impl ElementRoot, label: &str, role: AccessibleRole) -> Vec<ElementHandle> {
    ElementHandle::find_by_accessible_label(root, label)
        .filter(|element| element.accessible_role() == Some(role))
        .collect()
}

/// The one element named `label` with `role`: the test fails unless exactly one is found.
pub fn only(root: &impl ElementRoot, label: &str, role: AccessibleRole) -> ElementHandle {
    let mut found = named(root, label, role);
    assert_eq!(found.len(), 1, "one {role:?} is named {label}");
    found.remove(0)
}

/// What a screen reader hears after the name of the one element named `label` with `role` (a table's header: its sort
/// state).
pub fn description(root: &impl ElementRoot, label: &str, role: AccessibleRole) -> String {
    only(root, label, role)
        .accessible_description()
        .unwrap_or_default()
        .to_string()
}

/// What a screen reader hears as the value of the one element named `label` with `role` (a progress bar's figure,
/// or nothing while it has none).
pub fn value(root: &impl ElementRoot, label: &str, role: AccessibleRole) -> String {
    only(root, label, role)
        .accessible_value()
        .unwrap_or_default()
        .to_string()
}

/// What the tooltip showing says, if one shows: `DomeWindow` draws its bubble, wherever it stands, in the window or
/// over a popup.
pub fn bubble(root: &impl ElementRoot) -> Option<String> {
    ElementHandle::find_by_element_type_name(root, "TooltipBubble")
        .next()
        .and_then(|bubble| bubble.accessible_label())
        .map(|text| text.to_string())
}

/// A click on the one button a screen reader finds named `label`, where the pointer would land (it takes the focus),
/// and the frames for what it changed.
pub fn press_button(headless: &mut Headless, root: &impl ElementRoot, label: &str) {
    only(root, label, AccessibleRole::Button).mock_single_click(PointerEventButton::Left);
    headless.settle();
}
