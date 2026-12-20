use crate::{KeyCombo, Modifier};

#[test]
fn normalized_chords_keep_modifier_order_and_the_platform_meta_name() {
    let combo = KeyCombo {
        key: "s".into(),
        modifiers: vec![
            Modifier::Meta,
            Modifier::Shift,
            Modifier::Alt,
            Modifier::Ctrl,
        ],
    };
    assert_eq!(combo.to_shortcut("cmd"), "ctrl+alt+shift+cmd+s");
    assert_eq!(combo.to_shortcut("win"), "ctrl+alt+shift+win+s");
    assert_eq!(combo.to_shortcut("super"), "ctrl+alt+shift+super+s");
}

#[test]
fn a_bare_key_serializes_without_modifiers() {
    let combo = KeyCombo {
        key: "return".into(),
        modifiers: Vec::new(),
    };
    assert_eq!(combo.to_shortcut("cmd"), "return");
}

#[test]
fn side_specific_modifiers_format_as_their_neutral_names() {
    let combo = KeyCombo {
        key: "a".into(),
        modifiers: vec![Modifier::LeftMeta, Modifier::RightShift],
    };
    assert_eq!(combo.to_shortcut("cmd"), "shift+cmd+a");
}

#[test]
fn parse_normalized_keeps_the_existing_command_rules() {
    let bare = KeyCombo::parse_normalized("H").expect("H is valid");
    assert_eq!(bare.key, "h");
    assert_eq!(bare.modifiers, vec![Modifier::Shift]);
    let chord = KeyCombo::parse_normalized("Ctrl + Shift + S").expect("Ctrl+Shift+S");
    assert_eq!(chord.key, "s");
    assert_eq!(chord.modifiers, vec![Modifier::Ctrl, Modifier::Shift]);
}
