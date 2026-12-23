use super::*;
use crate::{AccessibilityNode, NodeIdentity, NodePresentation};

fn node(role: &str, name: Option<&str>) -> AccessibilityNode {
    AccessibilityNode {
        ref_id: None,
        role: role.into(),
        identity: NodeIdentity {
            name: name.map(str::to_owned),
            ..Default::default()
        },
        presentation: NodePresentation::default(),
        children_count: None,
        subtree_truncated: false,
        children: Vec::new(),
    }
}

#[test]
fn a_node_line_carries_its_identity_and_ref() {
    let mut button = node("button", Some("Save"));
    button.ref_id = Some("@s1:e2".into());
    button.identity.description = Some("Save the note".into());
    button.presentation.hint = Some("saves the file".into());
    button.presentation.states = vec!["disabled".into()];
    button.presentation.available_actions = vec!["Press".into()];
    let mut root = node("window", Some("Notes"));
    root.children = vec![button];

    assert_eq!(
        render(&root),
        "window \"Notes\"\n  button \"Save\" [disabled] desc \"Save the note\" hint \"saves the file\" @s1:e2\n"
    );
}

#[test]
fn a_value_equal_to_the_name_is_written_once() {
    let mut field = node("textfield", Some("Title"));
    field.identity.value = Some("Title".into());

    assert_eq!(render(&field), "textfield \"Title\"\n");
}

#[test]
fn a_typed_field_with_no_name_reads_its_value_as_the_phrase() {
    let mut field = node("textfield", None);
    field.identity.value = Some("Meeting notes".into());
    let mut text = node("statictext", None);
    text.identity.value = Some("Last edited today".into());
    let mut group = node("group", None);
    group.identity.value = Some("row-3".into());

    assert_eq!(render(&field), "textfield \"Meeting notes\"\n");
    assert_eq!(render(&text), "statictext = \"Last edited today\"\n");
    assert_eq!(render(&group), "group = \"row-3\"\n");
}

#[test]
fn quotes_control_characters_and_backslashes_in_a_phrase() {
    let mut label = node("button", Some("Say \"hi\"\nnow\t\\"));

    label.identity.value = Some("line1\r\nline2".into());

    assert_eq!(
        render(&label),
        "button \"Say \\\"hi\\\"\\nnow\\t\\\\\" = \"line1\\r\\nline2\"\n"
    );
}

#[test]
fn a_secure_value_is_never_written_out() {
    let mut field = node("textfield", Some("Password"));
    field.identity.value = Some("hunter2".into());
    field.presentation.states = vec!["secure".into()];
    let mut unnamed = node("textfield", None);
    unnamed.identity.value = Some("hunter2".into());
    unnamed.presentation.states = vec!["secure".into()];
    for (node, expected) in [
        (field, "textfield \"Password\" = <secure> [secure]\n"),
        (unnamed, "textfield = <secure> [secure]\n"),
    ] {
        let rendered = render(&node);
        assert_eq!(rendered, expected);
        assert!(!rendered.contains("hunter2"));
    }
}

#[test]
fn a_cut_container_shows_its_child_count_and_truncation() {
    let mut skeleton = node("group", Some("Sidebar"));
    skeleton.children_count = Some(26);
    let mut cut = node("list", Some("Rows"));
    cut.children_count = Some(3);
    cut.children = vec![node("row", Some("One"))];
    cut.subtree_truncated = true;
    let mut complete = node("group", Some("Toolbar"));
    complete.children = vec![node("button", Some("Send"))];

    assert_eq!(render(&skeleton), "group \"Sidebar\" (26 children)\n");
    assert_eq!(
        render(&cut),
        "list \"Rows\" (3 children) (truncated)\n  row \"One\"\n"
    );
    assert_eq!(render(&complete), "group \"Toolbar\"\n  button \"Send\"\n");
}

#[test]
fn a_blank_name_is_left_out() {
    let mut blank = node("group", Some("  "));
    blank.identity.value = Some(String::new());

    assert_eq!(render(&blank), "group\n");
}

#[test]
fn a_description_that_repeats_the_name_is_left_out() {
    let mut button = node("button", Some("Back"));
    button.identity.description = Some("Back".into());

    assert_eq!(render(&button), "button \"Back\"\n");
}

#[test]
fn a_line_names_the_error_and_the_controls_of_a_field() {
    let mut field = node("combobox", Some("Country"));
    field.identity.description = Some("Where you live".into());
    field.presentation.states = vec!["invalid".into()];
    field.presentation.relations = Some(NodeRelations {
        error_message: vec![RelationEntry::Text("Choose \"one\"".into())],
        described_by: vec![
            RelationEntry::Text("Where you live".into()),
            RelationEntry::Text("Used for shipping".into()),
        ],
        controls: vec![
            RelationEntry::Ref("@s1:e4".into()),
            RelationEntry::Ref("@s1:e5".into()),
        ],
    });
    field.ref_id = Some("@s1:e3".into());

    assert_eq!(
        render(&field),
        "combobox \"Country\" [invalid] desc \"Where you live\" error \"Choose \\\"one\\\"\" describedby \"Used for shipping\" controls @s1:e4 @s1:e5 @s1:e3\n"
    );
}

#[test]
fn requested_bounds_are_written_before_the_ref() {
    let mut button = node("button", Some("Send"));
    button.presentation.bounds = Some(crate::Rect {
        x: 10.0,
        y: -20.4,
        width: 80.0,
        height: 24.6,
    });
    button.ref_id = Some("@s1:e1".into());

    assert_eq!(render(&button), "button \"Send\" (10,-20 80x25) @s1:e1\n");
}

#[test]
fn an_anonymous_group_is_written_only_when_it_groups_something() {
    let wrap = |children: Vec<AccessibilityNode>| {
        let mut group = node("group", None);
        group.children = children;
        group
    };
    let mut root = node("window", Some("Notes"));
    root.children = vec![
        wrap(vec![wrap(vec![node("button", Some("Send"))])]),
        wrap(vec![]),
        wrap(vec![wrap(vec![])]),
        wrap(vec![
            node("button", Some("One")),
            node("button", Some("Two")),
        ]),
    ];

    assert_eq!(
        render(&root),
        "window \"Notes\"\n  button \"Send\"\n  group\n    button \"One\"\n    button \"Two\"\n"
    );
}

#[test]
fn a_group_that_says_something_is_kept() {
    let mut focused = node("group", None);
    focused.presentation.states = vec!["focused".into()];
    let mut pressable = node("group", None);
    pressable.ref_id = Some("@s1:e1".into());
    let mut cut = node("group", None);
    cut.children_count = Some(9);
    let mut root = node("window", None);
    root.children = vec![focused, pressable, cut];

    assert_eq!(
        render(&root),
        "window\n  group [focused]\n  group @s1:e1\n  group (9 children)\n"
    );
}

#[test]
fn a_text_that_repeats_the_name_around_it_is_written_once() {
    let mut text = node("statictext", None);
    text.identity.value = Some("Pay".into());
    let mut other = node("statictext", None);
    other.identity.value = Some("Total 5".into());
    let mut button = node("button", Some("Pay"));
    button.children = vec![text, other];

    assert_eq!(
        render(&button),
        "button \"Pay\"\n  statictext = \"Total 5\"\n"
    );
}
