use agent_desktop_core::ShortcutFields;

use super::descriptors;
use crate::tree::Field;
use crate::tree::test_support::helpers::attributes;

fn from_attribute(value: &str) -> ShortcutFields {
    descriptors(&attributes(&[("keyshortcuts", value)]), &Field::Absent)
}

fn from_binding(value: &str) -> ShortcutFields {
    descriptors(&attributes(&[]), &Field::Present(value.to_owned()))
}

fn shortcut(fields: ShortcutFields) -> Option<String> {
    fields.shortcut
}

fn raw(fields: ShortcutFields) -> Option<String> {
    fields.shortcut_raw
}

#[test]
fn a_single_aria_chord_normalizes_to_the_press_vocabulary() {
    assert_eq!(
        shortcut(from_attribute("Control+Shift+S")).as_deref(),
        Some("ctrl+shift+s")
    );
    assert_eq!(
        shortcut(from_attribute("Alt+Shift+A")).as_deref(),
        Some("alt+shift+a")
    );
    assert_eq!(raw(from_attribute("Alt+Shift+A")), None);
}

#[test]
fn gtk_and_qt_bindings_normalize_through_the_same_vocabulary() {
    assert_eq!(
        shortcut(from_binding("<Primary>b")).as_deref(),
        Some("ctrl+b")
    );
    assert_eq!(
        shortcut(from_binding("<Control><Alt>J")).as_deref(),
        Some("ctrl+alt+j")
    );
    assert_eq!(shortcut(from_binding("Ctrl+B")).as_deref(), Some("ctrl+b"));
}

#[test]
fn a_meta_binding_uses_the_platform_name_and_input_casing_is_ignored() {
    assert_eq!(
        shortcut(from_binding("<Super>S")).as_deref(),
        Some("super+s")
    );
    assert_eq!(
        shortcut(from_attribute("SUPER+L")).as_deref(),
        None,
        "super+l is blocked"
    );
}

#[test]
fn multi_chords_and_unreadable_bindings_keep_the_raw_value() {
    for text in ["Ctrl+K Ctrl+S", "Ctrl+OemPlus", "<Control><Shift>"] {
        let fields = from_binding(text);
        assert_eq!(fields.shortcut, None, "{text}");
        assert_eq!(fields.shortcut_raw.as_deref(), Some(text), "{text}");
    }
    let multi = from_attribute("Ctrl+K Ctrl+S");
    assert_eq!(multi.shortcut, None);
    assert_eq!(multi.shortcut_raw.as_deref(), Some("Ctrl+K Ctrl+S"));
}

#[test]
fn a_blocked_linux_chord_reports_neither_field() {
    let fields = from_binding("Super+L");
    assert_eq!(fields, ShortcutFields::default());
}

#[test]
fn the_accessible_attribute_wins_over_the_action_binding() {
    let fields = descriptors(
        &attributes(&[("keyshortcuts", "Ctrl+K")]),
        &Field::Present("<Primary>j".to_owned()),
    );
    assert_eq!(fields.shortcut.as_deref(), Some("ctrl+k"));

    let from_action = descriptors(&attributes(&[]), &Field::Present("<Primary>j".to_owned()));
    assert_eq!(from_action.shortcut.as_deref(), Some("ctrl+j"));
}
