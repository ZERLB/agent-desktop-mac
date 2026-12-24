use agent_desktop_core::{AdapterError, Deadline};

use super::select_search::SelectSearch;
use crate::tree::AXElement;

const NEARBY_ANCESTORS: usize = 3;
const MAX_LIST_SEARCH_NODES: usize = 400;
const MAX_LIST_SEARCH_DEPTH: usize = 6;
const LIST_ROLES: &[&str] = &["AXList", "AXMenu", "AXOutline", "AXTable"];

/// Finds the option named `value` in the list a web combobox opened. A page
/// draws that list itself, so it is no menu of the application: it is the
/// list the control names (`aria-controls`), or a list near the control.
pub(super) fn open_list_item(
    control: &AXElement,
    value: &str,
    deadline: Deadline,
) -> Result<Option<AXElement>, AdapterError> {
    let instant = crate::tree::locator_deadline::remaining(deadline).map(|_| deadline)?;
    let named = linked_lists(control, instant);
    if let Some(item) = named
        .iter()
        .find_map(|list| named_item(list, value, deadline))
    {
        return Ok(Some(item));
    }
    if named.iter().any(|list| holds_options(list, instant)) {
        return Ok(None);
    }
    let mut ancestor = parent(control, instant);
    for _ in 0..NEARBY_ANCESTORS {
        let Some(current) = ancestor else {
            break;
        };
        let found = lists_under(&current, instant)
            .iter()
            .find_map(|list| named_item(list, value, deadline));
        if found.is_some() {
            return Ok(found);
        }
        ancestor = parent(&current, instant);
    }
    Ok(None)
}

/// The lists a web control opened: those it names or, while it says that its
/// list is open, the nearest ones. Beside a closed control they may be anything.
pub(super) fn own_lists(control: &AXElement, deadline: Deadline) -> Vec<AXElement> {
    let named = linked_lists(control, deadline);
    if !named.is_empty() || !super::select_web_option::is_expanded(control, deadline) {
        return named;
    }
    let mut ancestor = parent(control, deadline);
    for _ in 0..NEARBY_ANCESTORS {
        let Some(current) = ancestor else {
            break;
        };
        let lists = lists_under(&current, deadline);
        if !lists.is_empty() {
            return lists;
        }
        ancestor = parent(&current, deadline);
    }
    Vec::new()
}

/// Finds the option named `value` in a list the control itself names.
pub(super) fn linked_list_item(
    control: &AXElement,
    value: &str,
    deadline: Deadline,
) -> Option<AXElement> {
    linked_lists(control, deadline)
        .iter()
        .find_map(|list| named_item(list, value, deadline))
}

fn linked_lists(control: &AXElement, deadline: Deadline) -> Vec<AXElement> {
    crate::tree::surface_read::elements(control, "AXLinkedUIElements", deadline).unwrap_or_default()
}

/// Whether `element` is a list with something in it. When the control names
/// one, no other list of the page is searched: a table beside the control can
/// take seconds to read.
fn holds_options(element: &AXElement, deadline: Deadline) -> bool {
    crate::tree::surface_read::string(element, "AXRole", deadline)
        .ok()
        .flatten()
        .as_deref()
        .is_some_and(is_list_role)
        && crate::tree::surface_read::elements(element, "AXChildren", deadline)
            .is_ok_and(|children| !children.is_empty())
}

fn named_item(list: &AXElement, value: &str, deadline: Deadline) -> Option<AXElement> {
    super::select_menu::find_named_descendant(list, value, deadline, SelectSearch::MenuItem)
        .ok()
        .flatten()
}

fn lists_under(root: &AXElement, instant: Deadline) -> Vec<AXElement> {
    let mut lists = Vec::new();
    let mut level = vec![root.clone()];
    let mut seen = 0_usize;
    for _ in 0..MAX_LIST_SEARCH_DEPTH {
        let mut next = Vec::new();
        for element in &level {
            seen += 1;
            if seen > MAX_LIST_SEARCH_NODES {
                return lists;
            }
            let role = crate::tree::surface_read::string(element, "AXRole", instant)
                .ok()
                .flatten();
            if role.as_deref().is_some_and(is_list_role) {
                lists.push(element.clone());
            } else {
                next.extend(
                    crate::tree::surface_read::elements(element, "AXChildren", instant)
                        .unwrap_or_default(),
                );
            }
        }
        if next.is_empty() {
            break;
        }
        level = next;
    }
    lists
}

fn is_list_role(role: &str) -> bool {
    LIST_ROLES.contains(&role)
}

fn parent(element: &AXElement, instant: Deadline) -> Option<AXElement> {
    crate::tree::surface_read::element(element, "AXParent", instant)
        .ok()
        .flatten()
}

#[cfg(test)]
#[path = "select_web_list_tests.rs"]
mod tests;
