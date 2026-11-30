//! Keeps the person in front of a headless shortcut, and wakes a background
//! application so it handles a shortcut or finds its focused element.

use agent_desktop_core::{
    ActionResult, AdapterError, Deadline, InteractionPolicy, KeyCombo, ProcessIdentity,
};

use crate::system::window::person_front::{self, Patience, PersonFront};
use crate::tree::AXElement;

const SHORTCUT_PATIENCE: Patience = Patience {
    window_looks: 12,
    app_looks: 30,
};

/// A headless shortcut can open a new window, which comes up in front of the
/// window the person is using in that application, or brings a background
/// application forward with it.
pub(super) fn person_front(
    process: &ProcessIdentity,
    combo: &KeyCombo,
    policy: InteractionPolicy,
    deadline: Deadline,
) -> Option<PersonFront> {
    if policy.allow_focus_steal || !is_shortcut(combo) {
        return None;
    }
    let pid = crate::system::process::process_identity::require_core(process)
        .ok()?
        .pid();
    Some(person_front::watch(pid, SHORTCUT_PATIENCE, deadline))
}

pub(super) fn keep_person_in_front(
    front: Option<PersonFront>,
    result: Result<ActionResult, AdapterError>,
) -> Result<ActionResult, AdapterError> {
    match front {
        Some(front) => front.keep(SHORTCUT_PATIENCE, result),
        None => result,
    }
}

/// A background application leaves a shortcut unhandled for seconds, or drops
/// it, though it takes plain keys at once, so a headless shortcut is sent
/// while the application handles keys as the active one does.
pub(super) fn wake_for_shortcut(
    process: &ProcessIdentity,
    combo: &KeyCombo,
    policy: InteractionPolicy,
    deadline: Deadline,
) -> Option<crate::system::window::window_key::KeyboardClaim> {
    if policy.allow_focus_steal || !is_shortcut(combo) {
        return None;
    }
    let pid = crate::system::process::process_identity::require_core(process)
        .ok()?
        .pid();
    crate::system::window::window_key::wake(pid, deadline)
}

/// A background application whose web runtime focuses nothing until it is
/// awake reports no focused element, so a headless key that finds none wakes
/// the application and looks again before it gives up.
pub(super) fn focused_or_awake(
    app: &AXElement,
    pid: i32,
    policy: InteractionPolicy,
    deadline: Deadline,
) -> Result<Option<crate::system::window::window_key::KeyboardClaim>, AdapterError> {
    let Err(error) = super::require_focused_element(app, policy, deadline) else {
        return Ok(None);
    };
    if policy.allow_focus_steal {
        return Err(error);
    }
    let Some(awake) = crate::system::window::window_key::wake(pid, deadline) else {
        return Err(error);
    };
    super::require_focused_element(app, policy, deadline)?;
    Ok(Some(awake))
}

fn is_shortcut(combo: &KeyCombo) -> bool {
    combo
        .modifiers
        .iter()
        .any(|modifier| !matches!(modifier, agent_desktop_core::Modifier::Shift))
}
