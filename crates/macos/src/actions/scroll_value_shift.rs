//! Scrolls through a scroll bar's `AXValue` when it publishes no increment
//! action, and checks that both the bar and the content it scrolls moved.

use agent_desktop_core::{AdapterError, Deadline, Direction, ErrorCode};

use super::{ensure_budget, prepare};
use crate::tree::AXElement;

const VALUE_SHIFT_STEP: std::time::Duration = std::time::Duration::from_millis(40);
const VALUE_SHIFT_ATTEMPTS: u32 = 8;
const CONTENT_TOLERANCE: f64 = 0.5;

#[derive(Debug)]
pub(super) enum ShiftOutcome {
    NotApplied,
    ContentMoved,
    ContentUnconfirmed,
}

pub(super) fn try_value_shift(
    bar: &AXElement,
    scroll_target: &AXElement,
    direction: &Direction,
    amount: u32,
    deadline: Deadline,
) -> Result<ShiftOutcome, AdapterError> {
    use core_foundation::{base::TCFType, number::CFNumber, string::CFString};

    let mut pauses = 1;
    apply_value_shift_settling(
        direction,
        amount,
        || crate::actions::scroll_read::number(bar, "AXValue", deadline),
        || crate::actions::scroll_read::content_origin(scroll_target, deadline),
        |next| {
            prepare(bar, deadline)?;
            let value = CFNumber::from(next as f32);
            let attribute = CFString::new("AXValue");
            let error = crate::tree::properties::ax_ipc::set_attribute_value(
                bar,
                attribute.as_concrete_TypeRef(),
                value.as_CFTypeRef(),
                deadline,
            )?;
            let result = crate::actions::ax_mutation::classify_result(
                bar,
                "AXValue",
                "AXUIElementSetAttributeValue",
                error,
            );
            ensure_budget(deadline, result.as_ref().is_ok_and(|delivered| *delivered))?;
            result
        },
        || {
            pauses += 1;
            pauses <= VALUE_SHIFT_ATTEMPTS
                && deadline
                    .remaining_slice(VALUE_SHIFT_STEP)
                    .map(std::thread::sleep)
                    .is_ok()
        },
    )
}

#[cfg(test)]
pub(super) fn apply_value_shift(
    direction: &Direction,
    amount: u32,
    read_value: impl Fn() -> Result<Option<f64>, AdapterError>,
    read_content: impl FnMut() -> Result<Option<agent_desktop_core::Point>, AdapterError>,
    write_value: impl FnMut(f64) -> Result<bool, AdapterError>,
) -> Result<ShiftOutcome, AdapterError> {
    apply_value_shift_settling(
        direction,
        amount,
        read_value,
        read_content,
        write_value,
        || false,
    )
}

/// A scroll bar can report its new `AXValue` a few frames after the write
/// lands; `settle` pauses before the value is read again and returns `false`
/// once no more waiting is allowed.
fn apply_value_shift_settling(
    direction: &Direction,
    amount: u32,
    read_value: impl Fn() -> Result<Option<f64>, AdapterError>,
    mut read_content: impl FnMut() -> Result<Option<agent_desktop_core::Point>, AdapterError>,
    mut write_value: impl FnMut(f64) -> Result<bool, AdapterError>,
    mut settle: impl FnMut() -> bool,
) -> Result<ShiftOutcome, AdapterError> {
    let Some(current) = read_value()? else {
        return Ok(ShiftOutcome::NotApplied);
    };
    let next = shifted_value(current, direction, amount);
    if (next - current).abs() <= f64::EPSILON {
        return Ok(ShiftOutcome::NotApplied);
    }
    let content_before = read_content().ok().flatten();
    if !write_value(next)? {
        return Ok(ShiftOutcome::NotApplied);
    }
    let read_observed = || {
        read_value()
            .map_err(value_write_unverified)?
            .ok_or_else(|| value_write_unverified(missing_value_after_write()))
    };
    let mut observed = read_observed()?;
    while !value_shift_verified(current, observed, direction) {
        if !settle() {
            return Err(value_write_unverified(AdapterError::new(
                ErrorCode::ActionFailed,
                "Scrollbar AXValue write completed without the requested movement",
            )));
        }
        observed = read_observed()?;
    }
    let content_after = read_content().map_err(value_write_unverified)?;
    match content_moved(content_before, content_after) {
        Some(true) => Ok(ShiftOutcome::ContentMoved),
        Some(false) => Err(content_unmoved()),
        None => Ok(ShiftOutcome::ContentUnconfirmed),
    }
}

pub(super) fn shifted_value(current: f64, direction: &Direction, amount: u32) -> f64 {
    let delta = 0.1 * f64::from(amount);
    match direction {
        Direction::Down | Direction::Right => (current + delta).min(1.0),
        Direction::Up | Direction::Left => (current - delta).max(0.0),
    }
}

pub(super) fn value_shift_verified(current: f64, observed: f64, direction: &Direction) -> bool {
    match direction {
        Direction::Down | Direction::Right => observed > current + f64::EPSILON,
        Direction::Up | Direction::Left => observed < current - f64::EPSILON,
    }
}

pub(super) fn content_moved(
    before: Option<agent_desktop_core::Point>,
    after: Option<agent_desktop_core::Point>,
) -> Option<bool> {
    let (before, after) = (before?, after?);
    Some(
        (after.x - before.x).abs() > CONTENT_TOLERANCE
            || (after.y - before.y).abs() > CONTENT_TOLERANCE,
    )
}

pub(super) fn content_unmoved() -> AdapterError {
    value_write_unverified(
        AdapterError::new(
            ErrorCode::ActionFailed,
            "Scrollbar AXValue changed but the scrolled content did not move",
        )
        .with_details(serde_json::json!({ "kind": "scroll_content_unmoved" })),
    )
}

fn missing_value_after_write() -> AdapterError {
    AdapterError::new(
        ErrorCode::ActionFailed,
        "Scrollbar AXValue disappeared after a successful write",
    )
}

fn value_write_unverified(error: AdapterError) -> AdapterError {
    error
        .with_disposition(agent_desktop_core::DeliverySemantics::delivered_unverified())
        .with_suggestion("Inspect the current scroll position before deciding whether to retry.")
}
