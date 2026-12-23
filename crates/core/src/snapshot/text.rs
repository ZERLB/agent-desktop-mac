//! The text view of a snapshot: one indented line per presented node, ending
//! with the qualified ref of every actionable node, for a caller that reads a
//! window instead of parsing its JSON tree.

use crate::tree::{role_text, state};
use crate::{AccessibilityNode, NodeRelations, RelationEntry};

/// Renders `root` as an outline with two spaces of indent per depth. A line
/// reads `role "name" = "value" [states] desc "..." hint "..." error "..."
/// describedby "..." controls @ref (x,y wxh) (N children) @ref`; an empty
/// field is left out, as are a description that repeats the name and a secure
/// value, which is written `<secure>`. A line that would say nothing is left
/// out too: an anonymous `group` around one child or none, and a text leaf that
/// repeats the name of the element around it.
pub fn render(root: &AccessibilityNode) -> String {
    let mut out = String::new();
    write_node(root, 0, &mut out);
    out
}

fn write_node(node: &AccessibilityNode, depth: usize, out: &mut String) {
    write_line(node, depth, out);
    for child in &node.children {
        let shown = unwrapped(child);
        if !is_empty_group(shown) && !repeats_name(shown, node) {
            write_node(shown, depth + 1, out);
        }
    }
}

/// The first node below `node`, itself included, whose line says something or
/// that groups several children.
fn unwrapped(node: &AccessibilityNode) -> &AccessibilityNode {
    let mut shown = node;
    while let [only] = shown.children.as_slice()
        && says_nothing(shown)
    {
        shown = only;
    }
    shown
}

fn is_empty_group(node: &AccessibilityNode) -> bool {
    node.children.is_empty() && says_nothing(node)
}

/// Whether the line of `node` would be the bare word `group`.
fn says_nothing(node: &AccessibilityNode) -> bool {
    let shown = &node.presentation;
    node.role == "group"
        && node.ref_id.is_none()
        && !node.subtree_truncated
        && hidden_children(node).is_none()
        && [
            &node.identity.name,
            &node.identity.value,
            &node.identity.description,
            &shown.hint,
        ]
        .into_iter()
        .all(|text| non_empty(text.as_deref()).is_none())
        && shown.states.is_empty()
        && shown.bounds.is_none()
        && shown.relations.as_ref().is_none_or(NodeRelations::is_empty)
}

fn repeats_name(node: &AccessibilityNode, parent: &AccessibilityNode) -> bool {
    let shown = &node.presentation;
    let text = non_empty(node.identity.name.as_deref())
        .or_else(|| non_empty(node.identity.value.as_deref()));
    node.role == "statictext"
        && node.ref_id.is_none()
        && node.children.is_empty()
        && shown.states.is_empty()
        && shown.bounds.is_none()
        && text.is_some()
        && text == non_empty(parent.identity.name.as_deref())
        && node
            .identity
            .value
            .as_deref()
            .is_none_or(|value| Some(value) == text)
}

fn hidden_children(node: &AccessibilityNode) -> Option<u32> {
    node.children_count
        .filter(|count| *count as usize != node.children.len())
}

fn write_line(node: &AccessibilityNode, depth: usize, out: &mut String) {
    for _ in 0..depth {
        out.push_str("  ");
    }
    out.push_str(&node.role);

    let name = non_empty(node.identity.name.as_deref());
    let value = non_empty(node.identity.value.as_deref());
    let description = non_empty(node.identity.description.as_deref());
    let secure = node.presentation.states.iter().any(|s| s == state::SECURE);
    let primary = match (name, value) {
        (Some(name), _) => Some(name),
        (None, Some(value)) if !secure && role_text::value_is_the_readable_text(&node.role) => {
            Some(value)
        }
        _ => None,
    };
    if let Some(primary) = primary {
        out.push(' ');
        push_quoted(out, primary);
    }
    if let Some(value) = value.filter(|value| Some(*value) != primary) {
        out.push_str(" = ");
        if secure {
            out.push_str("<secure>");
        } else {
            push_quoted(out, value);
        }
    }
    if !node.presentation.states.is_empty() {
        out.push_str(" [");
        out.push_str(&node.presentation.states.join(", "));
        out.push(']');
    }
    if let Some(description) = description.filter(|text| Some(*text) != primary) {
        out.push_str(" desc ");
        push_quoted(out, description);
    }
    if let Some(hint) = non_empty(node.presentation.hint.as_deref()) {
        out.push_str(" hint ");
        push_quoted(out, hint);
    }
    if let Some(relations) = &node.presentation.relations {
        push_relation(out, "error", &relations.error_message, None);
        push_relation(out, "describedby", &relations.described_by, description);
        push_relation(out, "controls", &relations.controls, None);
    }
    if let Some(bounds) = &node.presentation.bounds {
        out.push_str(&format!(
            " ({:.0},{:.0} {:.0}x{:.0})",
            bounds.x, bounds.y, bounds.width, bounds.height
        ));
    }
    if let Some(count) = hidden_children(node) {
        out.push_str(&format!(" ({count} children)"));
    }
    if node.subtree_truncated {
        out.push_str(" (truncated)");
    }
    if let Some(ref_id) = non_empty(node.ref_id.as_deref()) {
        out.push(' ');
        out.push_str(ref_id);
    }
    out.push('\n');
}

/// Writes the targets of one relation. A target with a ref is written as that
/// ref and any other as quoted text; `already` is text the line shows elsewhere.
fn push_relation(out: &mut String, label: &str, targets: &[RelationEntry], already: Option<&str>) {
    let shown = targets.iter().filter(
        |target| !matches!(target, RelationEntry::Text(text) if Some(text.as_str()) == already),
    );
    for (index, target) in shown.enumerate() {
        out.push(' ');
        if index == 0 {
            out.push_str(label);
            out.push(' ');
        }
        match target {
            RelationEntry::Ref(ref_id) => out.push_str(ref_id),
            RelationEntry::Text(text) => push_quoted(out, text),
        }
    }
}

fn non_empty(text: Option<&str>) -> Option<&str> {
    text.filter(|text| !text.trim().is_empty())
}

fn push_quoted(out: &mut String, text: &str) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(ch),
        }
    }
    out.push('"');
}

#[cfg(test)]
#[path = "text_tests.rs"]
mod tests;
