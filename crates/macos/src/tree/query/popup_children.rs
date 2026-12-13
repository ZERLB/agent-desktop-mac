//! A web combobox can keep its options in a list that is not one of its
//! children: Chromium reports the options only behind `AXLinkedUIElements`, so
//! a snapshot of the control shows its placeholder text and nothing to select.
//! Reading that link and attaching the container keeps the option list
//! reachable from the control that owns it.
//!
//! Two things are deliberately not done here. A control whose own children
//! already hold a popup container needs nothing: Chromium reparents an
//! `aria-owns` list into `AXChildren`, so attaching the link again would list
//! the same options twice. And a collapsed control keeps whatever its children
//! say, because a closed popup's container is not on screen and every toolbar
//! pop-up button would otherwise carry a menu into each snapshot.

use super::child_read::{ChildRead, read_attribute_children};
use super::child_read_budget::ChildReadBudget;
use super::child_source::ChildIndices;
use super::child_source_availability::ChildSourceAvailability;
use crate::tree::AXElement;
use crate::tree::surface_read;
use agent_desktop_core::Deadline;

pub(crate) const LINK_ATTRIBUTE: &str = "AXLinkedUIElements";

const POPUP_OWNER_ROLES: [&str; 3] = ["AXComboBox", "AXPopUpButton", "AXMenuButton"];
const POPUP_CONTAINER_ROLES: [&str; 5] = ["AXList", "AXOutline", "AXTable", "AXGrid", "AXMenu"];

pub(crate) fn owns_linked_popup(role: Option<&str>) -> bool {
    role.is_some_and(|role| POPUP_OWNER_ROLES.contains(&role))
}

pub(crate) fn is_popup_container(role: Option<&str>) -> bool {
    role.is_some_and(|role| POPUP_CONTAINER_ROLES.contains(&role))
}

/// Whether a linked container belongs under the control's own children.
pub(crate) fn should_attach(
    role: Option<&str>,
    expanded: Option<bool>,
    base: &ChildRead,
    base_has_container: bool,
) -> bool {
    owns_linked_popup(role)
        && expanded == Some(true)
        && base.complete
        && !base.truncated()
        && !base_has_container
}

/// The control's children followed by every container it links to, in link
/// order. A ref resolves through `linked_child_at`, so both read the same
/// sequence.
pub(crate) fn append_containers(
    base: ChildRead,
    linked: ChildRead,
    mut role_of: impl FnMut(&AXElement) -> Option<String>,
) -> ChildRead {
    let linked_complete = linked.complete && !linked.truncated();
    let linked_prefix = linked.prefix_certain;
    let ChildRead {
        elements, status, ..
    } = linked;
    let containers: Vec<AXElement> = elements
        .into_iter()
        .filter(|element| is_popup_container(role_of(element).as_deref()))
        .collect();
    if containers.is_empty() {
        return base;
    }
    let added = containers.len();
    let mut read = base;
    read.elements.extend(containers);
    read.total_count += added;
    read.complete &= linked_complete;
    read.prefix_certain &= linked_prefix;
    read.status.merge(status);
    read
}

/// The control's children with the containers it links to appended, read for
/// one element of the snapshot.
pub(crate) fn attach(
    element: &AXElement,
    role: Option<&str>,
    base: ChildRead,
    budget: ChildReadBudget,
    deadline: Deadline,
) -> ChildRead {
    if !owns_linked_popup(role) {
        return base;
    }
    let expanded = expanded_state(element, deadline);
    let base_has_container = base
        .elements
        .iter()
        .any(|child| is_popup_container(role_of(child, deadline).as_deref()));
    if !should_attach(role, expanded, &base, base_has_container) {
        return base;
    }
    let linked = read_attribute_children(element, LINK_ATTRIBUTE, budget, deadline);
    append_containers(base, linked, |child| role_of(child, deadline))
}

/// The child a ref points at when its index lies past the control's own
/// children, which is where `attach` put the linked containers.
pub(crate) fn linked_child_at(
    element: &AXElement,
    role: Option<&str>,
    index: usize,
    base: ChildRead,
    deadline: Deadline,
) -> ChildRead {
    if !base.elements.is_empty()
        || !base.complete
        || !owns_linked_popup(role)
        || index < base.total_count
    {
        return base;
    }
    if expanded_state(element, deadline) != Some(true) {
        return base;
    }
    let budget = agent_desktop_core::ObservationBudget::default().max_children_per_node;
    let linked = read_attribute_children(element, LINK_ATTRIBUTE, budget, deadline);
    let linked_complete = linked.complete && !linked.truncated();
    let ChildRead {
        elements, status, ..
    } = linked;
    let containers: Vec<AXElement> = elements
        .into_iter()
        .filter(|child| is_popup_container(role_of(child, deadline).as_deref()))
        .collect();
    let total = base.total_count + containers.len();
    let offset = index - base.total_count;
    let Some(picked) = containers.into_iter().nth(offset) else {
        return base;
    };
    ChildRead {
        elements: vec![picked],
        total_count: total,
        complete: linked_complete,
        source_indices: ChildIndices::Contiguous(0),
        source_availability: ChildSourceAvailability::Available,
        prefix_certain: linked_complete,
        status,
    }
}

fn expanded_state(element: &AXElement, deadline: Deadline) -> Option<bool> {
    surface_read::boolean(element, "AXExpanded", deadline)
        .ok()
        .flatten()
}

fn role_of(element: &AXElement, deadline: Deadline) -> Option<String> {
    surface_read::string(element, "AXRole", deadline)
        .ok()
        .flatten()
}

#[cfg(all(test, target_os = "macos"))]
#[path = "popup_children_tests.rs"]
mod tests;
