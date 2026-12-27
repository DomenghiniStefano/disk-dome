//! What a screen reader is told, read from the accessibility tree with Slint's test API (`docs/slint.md` ›
//! Off-screen tests): the elements of a name and a role, a description, a value, the tooltip showing, a click on a named
//! button, the element a screen reader is on. Behind the `testing` feature, which pulls `i-slint-backend-testing`.

use i_slint_backend_testing::{AccessibleRole, ElementHandle, ElementRoot};
use i_slint_core::accessibility::{
    AccessibleStringProperty, accessible_descendents, accessible_focus_delegate_position,
    nearest_accessible_item,
};
use i_slint_core::window::WindowInner;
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
/// over a popup. A bubble fading out after its tooltip hid says nothing (`TooltipHost`), so it is not the one showing.
pub fn bubble(root: &impl ElementRoot) -> Option<String> {
    ElementHandle::find_by_element_type_name(root, "TooltipBubble")
        .filter_map(|bubble| bubble.accessible_label())
        .map(|text| text.to_string())
        .find(|text| !text.is_empty())
}

/// A click on the one button a screen reader finds named `label`, where the pointer would land (it takes the focus),
/// and the frames for what it changed.
pub fn press_button(headless: &mut Headless, root: &impl ElementRoot, label: &str) {
    only(root, label, AccessibleRole::Button).mock_single_click(PointerEventButton::Left);
    headless.settle();
}

/// The name of the element a screen reader is on, found as Slint's AccessKit adapter finds it (`focus_node` in
/// `i-slint-backend-winit-1.19.1/accesskit.rs`): the accessible element nearest to the keyboard focus or, in a group
/// with one Tab stop, the item the group delegates its focus to (`accessible-delegate-focus`). None with nothing
/// focused or a nameless element.
pub fn delegated_focus(window: &slint::Window) -> Option<String> {
    let focused = WindowInner::from_pub(window)
        .focus_item
        .borrow()
        .upgrade()?;
    let group = nearest_accessible_item(focused);
    let delegated = accessible_focus_delegate_position(&group)
        .and_then(|position| accessible_descendents(&group).nth(position));
    delegated
        .unwrap_or(group)
        .accessible_string_property(AccessibleStringProperty::Label)
        .map(|label| label.to_string())
}
