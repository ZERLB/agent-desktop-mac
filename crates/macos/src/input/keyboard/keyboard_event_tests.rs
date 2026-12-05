use super::*;
use crate::input::keyboard::key_plan::{plan_steps, side_key};
use agent_desktop_core::{KeyCombo, Modifier};

#[test]
fn side_modifier_events_are_flags_changed_with_device_bits() {
    let source = event_source().unwrap();
    let combo = KeyCombo {
        key: "rcmd".into(),
        modifiers: vec![Modifier::LeftMeta],
    };
    let events = key_events(&source, &plan_steps(&combo).unwrap()).unwrap();
    let shape = |event: &CGEvent| {
        (
            event.get_integer_value_field(core_graphics::event::EventField::KEYBOARD_EVENT_KEYCODE),
            event.get_type() as u32,
            event.get_flags().bits(),
        )
    };
    let shapes: Vec<_> = events
        .iter()
        .map(|(down, up)| (shape(down), shape(up)))
        .collect();
    let (left, left_flags) = side_key(&Modifier::LeftMeta).unwrap();
    assert_eq!(left, 55);
    assert_eq!(left_flags.bits(), 0x10_0008);
    assert_eq!(
        shapes,
        [
            ((55, 12, 0x10_0008), (55, 12, 0)),
            ((54, 12, 0x10_0018), (54, 12, 0x10_0008)),
        ]
    );
}

#[test]
fn text_chunks_preserve_unicode_without_splitting_surrogates() {
    let text = format!("{}😀tail", "a".repeat(TEXT_CHUNK_UTF16 - 1));
    let chunks = text_chunks(&text).unwrap();
    let roundtrip = String::from_utf16(&chunks.concat()).unwrap();

    assert_eq!(roundtrip, text);
    assert!(chunks.iter().all(|chunk| chunk.len() <= TEXT_CHUNK_UTF16));
}

#[test]
fn text_units_send_each_code_unit_alone_and_roundtrip() {
    let text = "ñé¿😀 a";
    let units = text_units(text).unwrap();
    let roundtrip = String::from_utf16(&units.concat()).unwrap();

    assert_eq!(roundtrip, text);
    assert_eq!(units.len(), text.encode_utf16().count());
    assert!(units.iter().all(|unit| unit.len() == 1));
}

#[test]
fn line_breaks_become_shift_return_only_in_multiline_fields() {
    let units = text_units("uno\r\ndos\rtres").unwrap();
    let breaks = units
        .iter()
        .filter(|unit| line_break_key(unit, true).is_some())
        .count();

    assert_eq!(breaks, 2, "CRLF and CR each make one line break");
    assert_eq!(
        line_break_key(&[LINE_FEED], true),
        Some((RETURN_KEY_CODE, CGEventFlags::CGEventFlagShift))
    );
    assert_eq!(line_break_key(&[LINE_FEED], false), None);
    assert_eq!(line_break_key(&[u16::from(b'a')], true), None);
}

#[test]
fn unit_delivery_fits_the_default_type_timeout() {
    let text = "x".repeat(200);
    let default_type_timeout = Deadline::after(5_000 + 30 * 200).unwrap();

    assert!(preflight_text_by_unit(&text, default_type_timeout).is_ok());
}

#[test]
fn text_budget_rejects_unbounded_payloads() {
    let text = "x".repeat(MAX_TEXT_UTF16 + 1);
    let error = text_chunks(&text).expect_err("oversized text must fail before CGEvent");

    assert_eq!(error.code, ErrorCode::InvalidArgs);
}

#[test]
fn impossible_delivery_deadline_fails_before_input() {
    let deadline = Deadline::after(1).unwrap();
    let error = preflight_text("payload", deadline).expect_err("deadline must reject plan");

    assert_eq!(error.code, ErrorCode::Timeout);
    assert_eq!(
        error.disposition,
        agent_desktop_core::DeliverySemantics::not_delivered()
    );
}
