use super::ShortcutState;
use crate::{KeyCombo, Modifier, NodeDescriptor};

fn sendable(key: &str) -> bool {
    matches!(
        key,
        "s" | "b"
            | "q"
            | "f4"
            | "l"
            | "return"
            | "escape"
            | "forwarddelete"
            | "delete"
            | "tab"
            | "space"
            | "home"
            | "end"
            | "pageup"
            | "pagedown"
            | "left"
            | "right"
            | "up"
            | "down"
            | "insert"
            | "f1"
            | "f2"
            | "f3"
            | "f6"
            | "f10"
            | "a"
            | "z"
            | "0"
            | "5"
            | "comma"
            | "period"
            | "slash"
            | "semicolon"
            | "quote"
            | "leftbracket"
            | "rightbracket"
            | "backslash"
            | "minus"
            | "equal"
            | "grave"
    )
}

fn blocked(combo: &KeyCombo) -> bool {
    combo.key == "q" && combo.modifiers.contains(&Modifier::Meta)
}

fn normalize(text: &str, raw: &str) -> ShortcutState {
    ShortcutState::from_platform_text(text, raw, "cmd", sendable, blocked)
}

fn published(state: ShortcutState) -> (Option<String>, Option<String>) {
    let mut descriptor = NodeDescriptor::default();
    state.apply_to(&mut descriptor);
    (descriptor.shortcut, descriptor.shortcut_raw)
}

#[test]
fn one_chord_normalizes_to_the_press_vocabulary() {
    assert_eq!(
        normalize("Ctrl+Shift+S", "Ctrl+Shift+S"),
        ShortcutState::Chord("ctrl+shift+s".into())
    );
    assert_eq!(
        normalize("Super+B", "Super+B"),
        ShortcutState::Chord("cmd+b".into())
    );
    assert_eq!(normalize("F4", "F4"), ShortcutState::Chord("f4".into()));
}

#[test]
fn multi_chords_mnemonics_and_unreadable_text_keep_the_raw_value() {
    for raw in ["Ctrl+K Ctrl+S", "Ctrl+K, Ctrl+S", "Ctrl+S, Ctrl+P"] {
        assert_eq!(normalize(raw, raw), ShortcutState::Raw(raw.into()), "{raw}");
    }
    for raw in ["Ctrl+OemPlus", "Hyper+S", "Ctrl+", "Ctrl+K+S"] {
        assert_eq!(normalize(raw, raw), ShortcutState::Raw(raw.into()), "{raw}");
    }
    assert_eq!(
        normalize("Ctrl+OemPlus", "Ctrl+OemPlus"),
        ShortcutState::Raw("Ctrl+OemPlus".into())
    );
}

#[test]
fn a_blocked_chord_reports_neither_field() {
    let state = normalize("Cmd+Q", "Cmd+Q");
    assert_eq!(state, ShortcutState::Blocked);
    assert_eq!(published(state), (None, None));
}

#[test]
fn platform_key_spellings_become_the_press_names() {
    for (text, expected) in [
        ("Ctrl+Delete", "ctrl+forwarddelete"),
        ("Ctrl+Del", "ctrl+forwarddelete"),
        ("Ctrl+Backspace", "ctrl+delete"),
        ("Esc", "escape"),
        ("Enter", "return"),
        ("Spacebar", "space"),
        ("bracketleft", "leftbracket"),
        ("bracketright", "rightbracket"),
        ("Page_Up", "pageup"),
        ("Page_Down", "pagedown"),
        ("apostrophe", "quote"),
    ] {
        assert_eq!(
            normalize(text, text),
            ShortcutState::Chord(expected.into()),
            "{text}"
        );
    }
}

#[test]
fn blank_text_reports_nothing() {
    assert_eq!(normalize("  ", "  "), ShortcutState::Absent);
    assert_eq!(normalize("", ""), ShortcutState::Absent);
    assert_eq!(normalize("Ctrl+S", ""), ShortcutState::Absent);
}

#[test]
fn each_transition_moves_one_state_forward() {
    let observed = ShortcutState::observe_platform("Ctrl+Shift+S", "Ctrl + Shift + S");
    assert_eq!(
        observed,
        ShortcutState::ObservedPlatform {
            text: "Ctrl+Shift+S".into(),
            raw: "Ctrl + Shift + S".into(),
        }
    );
    let parsed = observed.parse();
    assert_eq!(
        parsed,
        ShortcutState::Parsed {
            combo: KeyCombo {
                key: "s".into(),
                modifiers: vec![Modifier::Ctrl, Modifier::Shift],
            },
            raw: Some("Ctrl + Shift + S".into()),
        }
    );
    let checked = parsed.require_key(|key| key == "s");
    let chord = checked.check_blocked("cmd", |_| false);
    assert_eq!(chord, ShortcutState::Chord("ctrl+shift+s".into()));
}

#[test]
fn a_failed_stage_stops_the_machine_in_its_terminal_state() {
    let unreadable = ShortcutState::observe_platform("Ctrl+Hyper+S", "Ctrl+Hyper+S")
        .parse()
        .require_key(sendable)
        .check_blocked("cmd", blocked);
    assert_eq!(unreadable, ShortcutState::Raw("Ctrl+Hyper+S".into()));

    let bad_key = ShortcutState::observe_platform("Ctrl+OemPlus", "Ctrl+OemPlus")
        .parse()
        .require_key(sendable)
        .check_blocked("cmd", blocked);
    assert_eq!(bad_key, ShortcutState::Raw("Ctrl+OemPlus".into()));

    let blocked = ShortcutState::observe_platform("Cmd+Q", "Cmd+Q")
        .parse()
        .require_key(sendable)
        .check_blocked("cmd", blocked);
    assert_eq!(blocked, ShortcutState::Blocked);
}

#[test]
fn a_press_chord_runs_the_same_tail_without_platform_key_aliases() {
    let state = ShortcutState::from_press_chord("cmd+delete", "cmd", sendable, blocked);
    assert_eq!(state, ShortcutState::Chord("cmd+delete".into()));
    let state = ShortcutState::from_press_chord("alt+shift+cmd+s", "cmd", sendable, blocked);
    assert_eq!(state, ShortcutState::Chord("alt+shift+cmd+s".into()));
    let blocked_state = ShortcutState::from_press_chord("cmd+q", "cmd", sendable, blocked);
    assert_eq!(blocked_state, ShortcutState::Blocked);
}

#[test]
fn apply_to_writes_only_the_terminal_fields() {
    assert_eq!(
        published(ShortcutState::Chord("ctrl+s".into())),
        (Some("ctrl+s".into()), None)
    );
    assert_eq!(
        published(ShortcutState::Raw("Ctrl+K Ctrl+S".into())),
        (None, Some("Ctrl+K Ctrl+S".into()))
    );
    assert_eq!(published(ShortcutState::Blocked), (None, None));
    assert_eq!(published(ShortcutState::Absent), (None, None));
}

#[test]
fn every_modifier_subset_and_order_normalizes_to_the_same_chord() {
    let modifiers = [
        ("ctrl", Modifier::Ctrl),
        ("alt", Modifier::Alt),
        ("shift", Modifier::Shift),
        ("cmd", Modifier::Meta),
    ];
    for subset in 0u8..16 {
        let selected: Vec<(String, Modifier)> = (0..4)
            .filter(|bit| subset & (1 << bit) != 0)
            .map(|bit| (modifiers[bit].0.to_owned(), modifiers[bit].1.clone()))
            .collect();
        let mut expected = ["ctrl", "alt", "shift"]
            .into_iter()
            .filter(|name| selected.iter().any(|(selected, _)| selected == name))
            .map(|name| format!("{name}+"))
            .collect::<String>();
        if selected
            .iter()
            .any(|(_, modifier)| *modifier == Modifier::Meta)
        {
            expected.push_str("cmd+");
        }
        expected.push('s');
        for order in permutations(&selected, &mut Vec::new()) {
            let text = if order.is_empty() {
                "S".to_owned()
            } else {
                format!(
                    "{}+S",
                    order
                        .iter()
                        .map(|(name, _)| name.as_str())
                        .collect::<Vec<_>>()
                        .join("+")
                )
            };
            assert_eq!(
                normalize(&text, &text),
                ShortcutState::Chord(expected.clone()),
                "{text}"
            );
        }
    }
}

fn permutations(
    remaining: &[(String, Modifier)],
    prefix: &mut Vec<(String, Modifier)>,
) -> Vec<Vec<(String, Modifier)>> {
    if remaining.is_empty() {
        return vec![prefix.clone()];
    }
    let mut results = Vec::new();
    for index in 0..remaining.len() {
        let mut rest = remaining.to_vec();
        let item = rest.remove(index);
        prefix.push(item);
        results.extend(permutations(&rest, prefix));
        prefix.pop();
    }
    results
}
