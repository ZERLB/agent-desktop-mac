use agent_desktop_core::{ShortcutFields, shortcut_from_text};

use crate::tree::Field;
use crate::tree::properties::field::{AttributeRead, non_blank};

/// The shortcut a node publishes. The accessible `keyshortcuts` attribute
/// wins when present; otherwise the toolkit's `Action.GetKeyBinding` answer is
/// normalized. GTK's `<Primary>` spelling means Control on this platform.
pub(crate) fn descriptors(
    attributes: &AttributeRead,
    key_binding: &Field<String>,
) -> ShortcutFields {
    if let Some(text) = non_blank(attributes, "keyshortcuts") {
        return normalize(text);
    }
    match key_binding.non_blank() {
        Some(text) => normalize(text),
        None => ShortcutFields::default(),
    }
}

fn normalize(raw: &str) -> ShortcutFields {
    let text = raw.trim();
    let candidate = gtk_accelerator(text).unwrap_or_else(|| text.to_owned());
    shortcut_from_text(
        &candidate,
        text,
        "super",
        |key| crate::input::keyboard::key_names::keysym_for_key(key).is_ok(),
        crate::input::blocked_combo::is_blocked,
    )
}

fn gtk_accelerator(text: &str) -> Option<String> {
    if !text.starts_with('<') {
        return None;
    }
    let mut rest = text;
    let mut modifiers = Vec::new();
    while let Some(after) = rest.strip_prefix('<') {
        let (name, tail) = after.split_once('>')?;
        modifiers.push(gtk_modifier(name)?);
        rest = tail;
    }
    if modifiers.is_empty() || rest.is_empty() {
        return None;
    }
    Some(format!("{}+{rest}", modifiers.join("+")))
}

fn gtk_modifier(name: &str) -> Option<&'static str> {
    match name.to_ascii_lowercase().as_str() {
        "primary" | "control" | "ctrl" => Some("ctrl"),
        "shift" => Some("shift"),
        "alt" | "mod1" => Some("alt"),
        "meta" | "super" | "mod4" => Some("super"),
        _ => None,
    }
}

#[cfg(test)]
#[path = "shortcut_tests.rs"]
mod tests;
