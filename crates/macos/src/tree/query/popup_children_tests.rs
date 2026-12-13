use super::*;
use std::collections::HashMap;

fn element(pid: i32) -> AXElement {
    crate::tree::properties::element::element_for_pid(pid)
}

fn system_wide() -> AXElement {
    AXElement(unsafe { accessibility_sys::AXUIElementCreateSystemWide() })
}

fn roles(pairs: &[(AXElement, &'static str)]) -> HashMap<usize, &'static str> {
    pairs
        .iter()
        .map(|(element, role)| (element.0 as usize, *role))
        .collect()
}

fn lookup<'a>(
    table: &'a HashMap<usize, &'static str>,
) -> impl FnMut(&AXElement) -> Option<String> + 'a {
    move |element| {
        table
            .get(&(element.0 as usize))
            .map(|role| (*role).to_string())
    }
}

fn read_with(elements: Vec<AXElement>) -> ChildRead {
    let mut read = ChildRead::empty(true);
    read.total_count = elements.len();
    read.elements = elements;
    read
}

fn deadline() -> Deadline {
    Deadline::after(1_000).unwrap()
}

#[test]
fn only_an_expanded_popup_owner_attaches_its_linked_list() {
    let base = read_with(vec![element(101)]);

    assert!(should_attach(Some("AXComboBox"), Some(true), &base, false));
    assert!(should_attach(
        Some("AXPopUpButton"),
        Some(true),
        &base,
        false
    ));
    assert!(!should_attach(
        Some("AXComboBox"),
        Some(false),
        &base,
        false
    ));
    assert!(!should_attach(Some("AXComboBox"), None, &base, false));
    assert!(!should_attach(Some("AXGroup"), Some(true), &base, false));
}

#[test]
fn a_control_that_already_holds_a_popup_container_keeps_its_children() {
    let base = read_with(vec![element(101)]);

    assert!(
        !should_attach(Some("AXComboBox"), Some(true), &base, true),
        "an aria-owns list is reparented into AXChildren, so attaching the link as well would \
         list the same options twice"
    );
}

#[test]
fn a_child_read_that_is_not_whole_is_left_alone() {
    let mut truncated = read_with(vec![element(101)]);
    truncated.total_count = 3;
    assert!(!should_attach(
        Some("AXComboBox"),
        Some(true),
        &truncated,
        false
    ));

    let mut incomplete = read_with(vec![element(101)]);
    incomplete.complete = false;
    assert!(!should_attach(
        Some("AXComboBox"),
        Some(true),
        &incomplete,
        false
    ));
}

#[test]
fn the_linked_option_list_is_appended_after_the_controls_own_children() {
    let text = element(101);
    let list = system_wide();
    let table = roles(&[(text.clone(), "AXStaticText"), (list.clone(), "AXList")]);

    let read = append_containers(
        read_with(vec![text]),
        read_with(vec![list.clone()]),
        lookup(&table),
    );

    assert_eq!(read.elements.len(), 2);
    assert_eq!(read.total_count, 2);
    assert!(crate::tree::same_element(&read.elements[1], &list));
}

#[test]
fn a_linked_element_that_is_not_an_option_container_is_not_a_child() {
    let text = element(101);
    let other = system_wide();
    let table = roles(&[(text.clone(), "AXStaticText"), (other.clone(), "AXGroup")]);

    let read = append_containers(
        read_with(vec![text]),
        read_with(vec![other]),
        lookup(&table),
    );

    assert_eq!(read.elements.len(), 1);
    assert_eq!(read.total_count, 1);
}

#[test]
fn an_incomplete_link_never_presents_itself_as_a_whole_read() {
    let text = element(101);
    let list = system_wide();
    let table = roles(&[(text.clone(), "AXStaticText"), (list.clone(), "AXList")]);
    let mut linked = read_with(vec![list]);
    linked.complete = false;

    let read = append_containers(read_with(vec![text]), linked, lookup(&table));

    assert_eq!(read.elements.len(), 2);
    assert!(
        !read.complete,
        "the container is there but the link could not be read whole, so the child list is not \
         complete either"
    );
}

#[test]
fn a_control_that_does_not_own_a_popup_gains_no_linked_child() {
    let read = linked_child_at(
        &AXElement(std::ptr::null_mut()),
        Some("AXGroup"),
        0,
        read_with(Vec::new()),
        deadline(),
    );

    assert!(read.elements.is_empty());
    assert_eq!(read.total_count, 0);
    assert!(!owns_linked_popup(Some("AXGroup")));
    assert!(owns_linked_popup(Some("AXComboBox")));
}
