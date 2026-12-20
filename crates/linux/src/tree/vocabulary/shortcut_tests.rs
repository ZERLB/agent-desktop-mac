use agent_desktop_core::{NodeDescriptor, ShortcutState};

use super::shortcut;
use crate::tree::Field;
use crate::tree::test_support::helpers::attributes;

fn fields(state: ShortcutState) -> (Option<String>, Option<String>) {
    let mut descriptor = NodeDescriptor::default();
    state.apply_to(&mut descriptor);
    (descriptor.shortcut, descriptor.shortcut_raw)
}

fn from_attribute(value: &str) -> ShortcutState {
    shortcut(&attributes(&[("keyshortcuts", value)]), &Field::Absent)
}

fn from_binding(value: &str) -> ShortcutState {
    shortcut(&attributes(&[]), &Field::Present(value.to_owned()))
}

#[test]
fn a_single_aria_chord_normalizes_to_the_press_vocabulary() {
    assert_eq!(
        fields(from_attribute("Control+Shift+S")),
        (Some("ctrl+shift+s".into()), None)
    );
    assert_eq!(
        fields(from_attribute("Alt+Shift+A")),
        (Some("alt+shift+a".into()), None)
    );
}

#[test]
fn gtk_and_qt_bindings_normalize_through_the_same_vocabulary() {
    for (raw, expected) in [
        ("<Primary>b", "ctrl+b"),
        ("<Control><Alt>J", "ctrl+alt+j"),
        ("<Control><Shift>s", "ctrl+shift+s"),
        ("<Super>S", "super+s"),
        ("Ctrl+B", "ctrl+b"),
        (";;<Primary>s", "ctrl+s"),
        (";;<Primary><Shift>s", "ctrl+shift+s"),
    ] {
        assert_eq!(
            fields(from_binding(raw)),
            (Some(expected.into()), None),
            "{raw}"
        );
    }
}

#[test]
fn gtk_menu_accelerator_fields_map_delete_and_backspace_to_press_names() {
    assert_eq!(
        fields(from_binding(";;<Primary>Delete")),
        (Some("ctrl+forwarddelete".into()), None)
    );
    assert_eq!(
        fields(from_binding(";;<Primary>BackSpace")),
        (Some("ctrl+delete".into()), None)
    );
}

#[test]
fn multi_chords_and_unreadable_bindings_keep_the_raw_value() {
    assert_eq!(
        fields(from_attribute("Ctrl+K Ctrl+S")),
        (None, Some("Ctrl+K Ctrl+S".into()))
    );
    assert_eq!(
        fields(from_binding("Ctrl+OemPlus")),
        (None, Some("Ctrl+OemPlus".into()))
    );
    assert_eq!(
        fields(from_binding(";;<Control><Shift>")),
        (None, Some("<Control><Shift>".into()))
    );
    assert_eq!(
        fields(from_binding("Ctrl+K Ctrl+S")),
        (None, Some("Ctrl+K Ctrl+S".into()))
    );
}

#[test]
fn a_blocked_linux_chord_reports_neither_field() {
    assert_eq!(from_attribute("SUPER+L"), ShortcutState::Blocked);
    assert_eq!(from_binding(";;<Super>l"), ShortcutState::Blocked);
    assert_eq!(from_binding(";;<Alt>F4"), ShortcutState::Blocked);
    assert_eq!(
        from_binding(";;<Control><Alt>Delete"),
        ShortcutState::Blocked
    );
    assert_eq!(fields(from_binding(";;<Super>l")), (None, None));
}

#[test]
fn the_accessible_attribute_wins_over_the_action_binding() {
    let both = shortcut(
        &attributes(&[("keyshortcuts", "Ctrl+K")]),
        &Field::Present("<Primary>j".to_owned()),
    );
    assert_eq!(both, ShortcutState::Chord("ctrl+k".into()));

    let from_action = from_binding("<Primary>j");
    assert_eq!(from_action, ShortcutState::Chord("ctrl+j".into()));
}

#[test]
fn gtk_mnemonic_only_and_empty_bindings_are_explicit_states() {
    assert_eq!(from_binding(""), ShortcutState::Absent);
    assert_eq!(from_binding(";;"), ShortcutState::Raw(";;".into()));
    assert_eq!(from_attribute("   "), ShortcutState::Absent);
}
