use agent_desktop_core::{
    ActionResult, AdapterError, Deadline, DeliverySemantics, InteractionPolicy, KeyCombo,
    ProcessIdentity, WindowInfo,
};

use super::person::{keep_person_in_front, person_front, wake_for_shortcut};
use crate::tree::AXElement;

/// Sends `combo` to the process that owns `window` while that window holds the
/// application's keyboard. Keys posted to a process reach its key window, so a
/// window behind a sibling is handed the keyboard for the key and the sibling
/// gets it back afterwards.
pub(crate) fn press_for_window_impl(
    window: &WindowInfo,
    combo: &KeyCombo,
    policy: InteractionPolicy,
    deadline: Deadline,
) -> Result<ActionResult, AdapterError> {
    let instance = window
        .process_instance
        .as_deref()
        .filter(|instance| !instance.is_empty())
        .ok_or_else(|| {
            AdapterError::stale_ref_because("Window has no process-instance identity")
                .with_disposition(DeliverySemantics::not_delivered())
        })?;
    let process = ProcessIdentity::new(window.pid, instance);
    crate::system::process::process_identity::require_core(&process)?;
    let element =
        crate::system::window::window_resolve::window_element_for_command(window, deadline)?;
    let front = person_front(&process, combo, policy, deadline);
    let target = TargetWindow {
        element: &element,
        id: &window.id,
    };
    let result = press_in_claimed_window(target, process, combo, policy, deadline);
    keep_person_in_front(front, result)
}

struct TargetWindow<'a> {
    element: &'a AXElement,
    id: &'a str,
}

fn press_in_claimed_window(
    target: TargetWindow<'_>,
    process: ProcessIdentity,
    combo: &KeyCombo,
    policy: InteractionPolicy,
    deadline: Deadline,
) -> Result<ActionResult, AdapterError> {
    let pid = crate::system::process::process_identity::require_core(&process)?.pid();
    let claim = crate::system::window::window_key::claim(target.element, pid, deadline)?;
    if let Some(cause) = claim.refusal() {
        return Err(crate::system::window::window_key::refusal(
            cause,
            Some(target.id),
        ));
    }
    let _awake = (!claim.handed_over())
        .then(|| wake_for_shortcut(&process, combo, policy, deadline))
        .flatten();
    let mut result = super::deliver(process, combo, policy, deadline)?;
    if claim.handed_over() {
        result
            .steps
            .insert(0, super::semantic_step("KeyWindowHandOver"));
    }
    Ok(result)
}
