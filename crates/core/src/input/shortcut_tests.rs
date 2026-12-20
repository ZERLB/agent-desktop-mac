use super::{ShortcutFields, shortcut_from_text};
use crate::KeyCombo;

fn sendable(key: &str) -> bool {
    matches!(
        key,
        "s" | "b" | "q" | "f4" | "l" | "return" | "escape" | "forwarddelete" | "delete"
    )
}

fn blocked(combo: &KeyCombo) -> bool {
    combo.key == "q" && combo.modifiers.contains(&crate::Modifier::Meta)
}

fn normalize(text: &str, raw: &str) -> ShortcutFields {
    shortcut_from_text(text, raw, "cmd", sendable, blocked)
}

#[test]
fn one_chord_normalizes_to_the_press_vocabulary() {
    assert_eq!(
        normalize("Ctrl+Shift+S", "Ctrl+Shift+S"),
        ShortcutFields {
            shortcut: Some("ctrl+shift+s".into()),
            shortcut_raw: None,
        }
    );
    assert_eq!(
        normalize("Super+B", "Super+B"),
        ShortcutFields {
            shortcut: Some("cmd+b".into()),
            shortcut_raw: None,
        }
    );
    assert_eq!(
        normalize("F4", "F4"),
        ShortcutFields {
            shortcut: Some("f4".into()),
            shortcut_raw: None,
        }
    );
}

#[test]
fn multi_chords_mnemonics_and_unreadable_text_keep_the_raw_value() {
    for raw in ["Ctrl+K Ctrl+S", "Ctrl+K, Ctrl+S", "Ctrl+S, Ctrl+P"] {
        assert_eq!(
            normalize(raw, raw),
            ShortcutFields {
                shortcut: None,
                shortcut_raw: Some(raw.into()),
            },
            "{raw}"
        );
    }
    assert_eq!(
        normalize("Ctrl+OemPlus", "Ctrl+OemPlus"),
        ShortcutFields {
            shortcut: None,
            shortcut_raw: Some("Ctrl+OemPlus".into()),
        }
    );
    assert_eq!(
        normalize("Hyper+S", "Hyper+S"),
        ShortcutFields {
            shortcut: None,
            shortcut_raw: Some("Hyper+S".into()),
        }
    );
}

#[test]
fn a_blocked_chord_reports_neither_field() {
    assert_eq!(normalize("Cmd+Q", "Cmd+Q"), ShortcutFields::default());
}

#[test]
fn platform_key_spellings_become_the_press_names() {
    assert_eq!(
        normalize("Ctrl+Delete", "Ctrl+Delete").shortcut.as_deref(),
        Some("ctrl+forwarddelete")
    );
    assert_eq!(
        normalize("Ctrl+Backspace", "Ctrl+Backspace")
            .shortcut
            .as_deref(),
        Some("ctrl+delete")
    );
    assert_eq!(normalize("Esc", "Esc").shortcut.as_deref(), Some("escape"));
    assert_eq!(
        normalize("Enter", "Enter").shortcut.as_deref(),
        Some("return")
    );
}

#[test]
fn blank_text_reports_nothing() {
    assert_eq!(normalize("  ", "  "), ShortcutFields::default());
    assert_eq!(normalize("", ""), ShortcutFields::default());
}

#[test]
fn raw_keeps_its_platform_spelling_when_text_is_unparseable() {
    assert_eq!(
        normalize("Ctrl+OemPlus", "  Ctrl+OemPlus  "),
        ShortcutFields {
            shortcut: None,
            shortcut_raw: Some("Ctrl+OemPlus".into()),
        }
    );
}
