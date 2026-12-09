use super::held_keys::{HeldKeys, KeySink};
use super::key_plan::KeyStep;
use agent_desktop_core::{AdapterError, Deadline, ErrorCode};
use core_graphics::event::{CGEvent, CGEventFlags, CGEventTapLocation};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use std::time::Duration;

const KEY_SETTLE: Duration = Duration::from_millis(4);
const TEXT_CHUNK_BUDGET: Duration = Duration::from_millis(400);
const TEXT_UNIT_BUDGET: Duration = Duration::from_millis(25);
const MAX_TEXT_UTF16: usize = 1_000_000;
const TEXT_CHUNK_UTF16: usize = 32;
const LINE_FEED: u16 = 0x0A;
const RETURN_KEY_CODE: u16 = 36;

pub(crate) fn post_key(
    steps: &[KeyStep],
    target_pid: Option<i32>,
    deadline: Deadline,
) -> Result<(), AdapterError> {
    let mut delivery = crate::actions::DeliveryTracker::default();
    ensure_budget(deadline, 1, delivery)?;
    let events = event_source()
        .and_then(|source| key_events(&source, steps))
        .map_err(|error| delivery.annotate(error))?;
    post_pairs(events, target_pid, deadline, &mut delivery, 1)
}

fn key_events(
    source: &CGEventSource,
    steps: &[KeyStep],
) -> Result<Vec<(CGEvent, CGEvent)>, AdapterError> {
    steps
        .iter()
        .map(|step| {
            Ok((
                create_key_event(source, step.key_code, true, step.down_flags)?,
                create_key_event(source, step.key_code, false, step.up_flags)?,
            ))
        })
        .collect()
}

pub(crate) fn post_text(
    text: &str,
    target_pid: i32,
    deadline: Deadline,
    verify_target: impl FnMut(Deadline) -> Result<(), AdapterError>,
) -> Result<(), AdapterError> {
    preflight_text(text, deadline)?;
    post_chunks(
        text_chunks(text)?,
        target_pid,
        deadline,
        false,
        verify_target,
    )
}

/// Posts `text` one UTF-16 code unit per key event. Chromium applies a Unicode key event
/// to a page in a background application only when it carries a single code unit; it
/// drops longer strings, including both halves of a surrogate pair sent together, and a
/// line feed. In a `multiline` field each line break goes as Shift+Return, which adds a
/// line in a chat box instead of sending the message.
pub(crate) fn post_text_by_unit(
    text: &str,
    target_pid: i32,
    deadline: Deadline,
    multiline: bool,
    verify_target: impl FnMut(Deadline) -> Result<(), AdapterError>,
) -> Result<(), AdapterError> {
    preflight_text_by_unit(text, deadline)?;
    post_chunks(
        text_units(text)?,
        target_pid,
        deadline,
        multiline,
        verify_target,
    )
}

/// The key code and flags of a text event that is sent as a key instead of as Unicode:
/// with `shift_return_line_breaks`, a line feed becomes Shift+Return.
fn line_break_key(chunk: &[u16], shift_return_line_breaks: bool) -> Option<(u16, CGEventFlags)> {
    (shift_return_line_breaks && chunk == [LINE_FEED])
        .then_some((RETURN_KEY_CODE, CGEventFlags::CGEventFlagShift))
}

fn post_chunks(
    chunks: Vec<Vec<u16>>,
    target_pid: i32,
    deadline: Deadline,
    shift_return_line_breaks: bool,
    mut verify_target: impl FnMut(Deadline) -> Result<(), AdapterError>,
) -> Result<(), AdapterError> {
    let total = chunks.len();
    let mut delivery = crate::actions::DeliveryTracker::default();
    for chunk in chunks {
        ensure_budget(deadline, total, delivery)?;
        verify_target(deadline).map_err(|error| {
            delivery.annotate(error.with_details(agent_desktop_core::text_chunk_progress(
                delivery.delivered_units(),
                total,
            )))
        })?;
        let source = event_source().map_err(|error| delivery.annotate(error))?;
        let events = match line_break_key(&chunk, shift_return_line_breaks) {
            Some((key_code, flags)) => create_key_event(&source, key_code, true, flags)
                .and_then(|down| Ok((down, create_key_event(&source, key_code, false, flags)?))),
            None => unicode_key_pair(&source, &chunk),
        }
        .map_err(|error| delivery.annotate(error))?;
        post_pairs(
            vec![events],
            Some(target_pid),
            deadline,
            &mut delivery,
            total,
        )?;
    }
    Ok(())
}

pub(crate) fn preflight_text(text: &str, deadline: Deadline) -> Result<(), AdapterError> {
    preflight_plan(planned_chunk_count(text)?, TEXT_CHUNK_BUDGET, deadline)
}

pub(crate) fn preflight_text_by_unit(text: &str, deadline: Deadline) -> Result<(), AdapterError> {
    preflight_plan(planned_unit_count(text)?, TEXT_UNIT_BUDGET, deadline)
}

fn preflight_plan(
    chunks: usize,
    budget_per_chunk: Duration,
    deadline: Deadline,
) -> Result<(), AdapterError> {
    let multiplier = u32::try_from(chunks)
        .map_err(|_| AdapterError::new(ErrorCode::InvalidArgs, "Text payload is too large"))?;
    let required = budget_per_chunk
        .checked_mul(multiplier)
        .ok_or_else(|| AdapterError::new(ErrorCode::InvalidArgs, "Text payload is too large"))?;
    let remaining = deadline.remaining();
    if remaining < required {
        return Err(crate::actions::DeliveryTracker::default().annotate(
            AdapterError::timeout("Text cannot be delivered safely within the remaining deadline")
                .with_details(serde_json::json!({
                    "delivered_chunks": 0,
                    "total_chunks": chunks,
                    "required_ms": required.as_millis(),
                    "remaining_ms": remaining.as_millis(),
                })),
        ));
    }
    Ok(())
}

pub(super) fn post_unicode_chunk(
    chunk: &[u16],
    target_pid: i32,
    deadline: Deadline,
    delivery: &mut crate::actions::DeliveryTracker,
) -> Result<(), AdapterError> {
    if deadline.is_expired() {
        return Err(delivery.annotate(deadline.timeout_error()));
    }
    let source = event_source().map_err(|error| delivery.annotate(error))?;
    let (down, up) = unicode_key_pair(&source, chunk).map_err(|error| delivery.annotate(error))?;
    let mut held = HeldKeys::new(CgEventSink {
        target_pid: Some(target_pid),
    });
    held.press(&down, up)
        .map_err(|error| delivery.annotate(error))?;
    delivery.mark_delivered();
    held.release_all().map_err(|error| delivery.annotate(error))
}

fn post_pairs(
    events: Vec<(CGEvent, CGEvent)>,
    target_pid: Option<i32>,
    deadline: Deadline,
    delivery: &mut crate::actions::DeliveryTracker,
    total: usize,
) -> Result<(), AdapterError> {
    let mut held = HeldKeys::new(CgEventSink { target_pid });
    for (down, up) in events {
        ensure_budget(deadline, total, *delivery)?;
        held.press(&down, up)
            .map_err(|error| delivery.annotate(error))?;
        delivery.mark_delivered();
    }
    sleep_bounded(deadline, KEY_SETTLE, *delivery, total)?;
    held.release_all()
        .map_err(|error| delivery.annotate(error))?;
    ensure_budget(deadline, total, *delivery)
}

struct CgEventSink {
    target_pid: Option<i32>,
}

impl KeySink for CgEventSink {
    type Event = CGEvent;

    fn post(&mut self, event: &CGEvent) -> Result<(), AdapterError> {
        post(event, self.target_pid);
        Ok(())
    }

    fn settle(&mut self) {
        std::thread::sleep(KEY_SETTLE);
    }
}

fn unicode_key_pair(
    source: &CGEventSource,
    chunk: &[u16],
) -> Result<(CGEvent, CGEvent), AdapterError> {
    let down = create_key_event(source, 0, true, CGEventFlags::empty())?;
    down.set_string_from_utf16_unchecked(chunk);
    let up = create_key_event(source, 0, false, CGEventFlags::empty())?;
    Ok((down, up))
}

fn create_key_event(
    source: &CGEventSource,
    key_code: u16,
    down: bool,
    flags: CGEventFlags,
) -> Result<CGEvent, AdapterError> {
    let event = CGEvent::new_keyboard_event(source.clone(), key_code, down)
        .map_err(|()| AdapterError::internal("CGEvent::new_keyboard_event failed"))?;
    event.set_flags(flags);
    Ok(event)
}

fn event_source() -> Result<CGEventSource, AdapterError> {
    CGEventSource::new(CGEventSourceStateID::HIDSystemState)
        .map_err(|()| AdapterError::internal("Failed to create keyboard CGEventSource"))
}

fn post(event: &CGEvent, target_pid: Option<i32>) {
    if let Some(pid) = target_pid {
        event.post_to_pid(pid);
    } else {
        event.post(CGEventTapLocation::HID);
    }
}

fn sleep_bounded(
    deadline: Deadline,
    duration: Duration,
    delivery: crate::actions::DeliveryTracker,
    total: usize,
) -> Result<(), AdapterError> {
    let pause = deadline
        .remaining_slice(duration)
        .map_err(|error| delivery.annotate(error))?;
    std::thread::sleep(pause);
    if pause < duration {
        ensure_budget(deadline, total, delivery)
    } else {
        Ok(())
    }
}

fn ensure_budget(
    deadline: Deadline,
    total: usize,
    delivery: crate::actions::DeliveryTracker,
) -> Result<(), AdapterError> {
    if !deadline.is_expired() {
        return Ok(());
    }
    Err(
        delivery.annotate(deadline.timeout_error().with_details(serde_json::json!({
            "delivered_chunks": delivery.delivered_units(),
            "total_chunks": total,
        }))),
    )
}

pub(super) fn text_chunks(text: &str) -> Result<Vec<Vec<u16>>, AdapterError> {
    let _ = planned_chunk_count(text)?;
    let mut chunks = Vec::new();
    let mut current = Vec::with_capacity(TEXT_CHUNK_UTF16);
    for character in text.chars() {
        let mut encoded = [0_u16; 2];
        let encoded = character.encode_utf16(&mut encoded);
        if !current.is_empty() && current.len() + encoded.len() > TEXT_CHUNK_UTF16 {
            chunks.push(std::mem::take(&mut current));
        }
        current.extend_from_slice(encoded);
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    Ok(chunks)
}

fn text_units(text: &str) -> Result<Vec<Vec<u16>>, AdapterError> {
    let _ = planned_unit_count(text)?;
    let lines = text.replace("\r\n", "\n").replace('\r', "\n");
    Ok(lines.encode_utf16().map(|unit| vec![unit]).collect())
}

fn planned_unit_count(text: &str) -> Result<usize, AdapterError> {
    let units = text.encode_utf16().count();
    if units > MAX_TEXT_UTF16 {
        return Err(text_too_large());
    }
    Ok(units)
}

fn planned_chunk_count(text: &str) -> Result<usize, AdapterError> {
    let mut units = 0_usize;
    let mut chunks = 0_usize;
    let mut current = 0_usize;
    for character in text.chars() {
        let encoded = character.len_utf16();
        units = units.checked_add(encoded).ok_or_else(text_too_large)?;
        if units > MAX_TEXT_UTF16 {
            return Err(text_too_large());
        }
        if current > 0 && current + encoded > TEXT_CHUNK_UTF16 {
            chunks += 1;
            current = 0;
        }
        current += encoded;
    }
    Ok(chunks + usize::from(current > 0))
}

fn text_too_large() -> AdapterError {
    AdapterError::new(
        ErrorCode::InvalidArgs,
        "Text input must not exceed 1000000 UTF-16 code units",
    )
}

#[cfg(test)]
#[path = "keyboard_event_tests.rs"]
mod tests;
