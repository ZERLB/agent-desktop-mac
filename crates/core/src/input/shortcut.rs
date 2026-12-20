use crate::input::key_combo::KeyCombo;

/// A node's published shortcut: the normalized chord, or the platform's own
/// text when no single chord can be named. A blocked chord reports neither.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShortcutFields {
    pub shortcut: Option<String>,
    pub shortcut_raw: Option<String>,
}

/// Normalizes one platform-published chord.
///
/// `text` is the chord in `mod+key` form and `raw` is the platform's own
/// string, reported when `text` is not one chord the platform can send. A
/// chord the platform blocks reports neither field, because `press` refuses it
/// without `--force`.
pub fn shortcut_from_text(
    text: &str,
    raw: &str,
    meta_name: &'static str,
    key_sendable: impl Fn(&str) -> bool,
    is_blocked: impl Fn(&KeyCombo) -> bool,
) -> ShortcutFields {
    let text = text.trim();
    let raw = raw.trim();
    if text.is_empty() || raw.is_empty() {
        return ShortcutFields::default();
    }
    if text
        .chars()
        .any(|character| character.is_whitespace() || character == ',')
    {
        return ShortcutFields {
            shortcut: None,
            shortcut_raw: Some(raw.to_owned()),
        };
    }
    let Ok(mut combo) = KeyCombo::parse(&text.to_lowercase()) else {
        return ShortcutFields {
            shortcut: None,
            shortcut_raw: Some(raw.to_owned()),
        };
    };
    combo.key = key_name(&combo.key);
    if !key_sendable(&combo.key) {
        return ShortcutFields {
            shortcut: None,
            shortcut_raw: Some(raw.to_owned()),
        };
    }
    if is_blocked(&combo) {
        return ShortcutFields::default();
    }
    ShortcutFields {
        shortcut: Some(combo.to_shortcut(meta_name)),
        shortcut_raw: None,
    }
}

/// Maps the key spellings platforms publish to the names `press` accepts.
fn key_name(key: &str) -> String {
    match key {
        "esc" => "escape",
        "enter" => "return",
        "del" | "delete" => "forwarddelete",
        "backspace" => "delete",
        "spacebar" => "space",
        other => other,
    }
    .to_owned()
}

#[cfg(test)]
#[path = "shortcut_tests.rs"]
mod tests;
