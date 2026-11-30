use agent_desktop_core::{AdapterError, Deadline, ErrorCode};
use std::time::{Duration, Instant};

use crate::actions::physical_keyboard::focused_element_matches;

use crate::system::window::window_key::{self, KeyboardClaim};
use crate::tree::AXElement;

const BACKGROUND_FOCUS_FIRST_WAIT: Duration = Duration::from_millis(300);
const BACKGROUND_FOCUS_WAIT: Duration = Duration::from_millis(1_000);
const BACKGROUND_FOCUS_RECHECK: Duration = Duration::from_millis(150);

/// Claims its application's keyboard for a web control before keys are posted
/// to the process. A runtime that focuses web content inside a background
/// application on its own keeps the application as it is, so a list that
/// closes on blur stays open between commands. Any other runtime also gets
/// the application awake, because it would otherwise refuse the focus or
/// bring the application forward to take it.
pub(crate) fn claim(
    element: &AXElement,
    pid: i32,
    deadline: Deadline,
) -> Result<KeyboardClaim, AdapterError> {
    if crate::tree::web_content::focuses_in_background(element, deadline) {
        window_key::claim_for_element(element, pid, deadline)
    } else {
        window_key::claim_awake_for_element(element, pid, deadline)
    }
}

/// Types `text` into a web text control by posting Unicode key events to its own
/// process, the way headless `press --app` delivers keys: the application is not
/// activated and the pointer does not move. Rich web editors (`contenteditable`, as in
/// chat and document apps) and fields driven by page scripts apply only text that
/// arrives as input events, which a semantic `AXValue` or `AXSelectedText` write never
/// fires. With `append`, the caret moves to the end once the control holds focus; in a
/// `multiline` control each line break goes as Shift+Return, which adds a line in a chat
/// box instead of sending it.
/// Returns `Ok(false)`, with nothing sent, when the control does not hold its
/// application's keyboard focus or the text cannot be sent within the deadline.
pub(crate) fn type_text_into_focused_web_control(
    element: &AXElement,
    text: &str,
    append: bool,
    multiline: bool,
    deadline: Deadline,
) -> Result<bool, AdapterError> {
    if crate::input::keyboard::preflight_text_by_unit(text, deadline).is_err() {
        return Ok(false);
    }
    let Some(pid) =
        crate::system::app::app_ops::pid_from_element(element, deadline).filter(|pid| *pid > 0)
    else {
        return Ok(false);
    };
    let Some(identity) = crate::system::process::process_identity::ProcessIdentity::capture(pid)?
    else {
        return Ok(false);
    };
    let Some(_awake) = focus_in_background(element, pid, deadline) else {
        tracing::debug!(
            pid,
            "keyboard: web control did not take focus; semantic write instead"
        );
        return Ok(false);
    };
    if append {
        crate::tree::web_content::move_caret_to_end(element, deadline);
    }
    crate::input::keyboard::synthesize_text_by_unit(text, pid, deadline, multiline, |deadline| {
        verify_background_delivery_target(element, identity, deadline)
    })?;
    Ok(true)
}

/// Waits for `element` to hold its application's keyboard focus. A background
/// application can keep its web content from taking focus until it handles
/// keys as the active application does, so a control that stays unfocused is
/// focused again with the application awake. Returns the wake to hold while
/// the keys are sent, or `None` when the control never took focus.
fn focus_in_background(
    element: &AXElement,
    pid: i32,
    deadline: Deadline,
) -> Option<Option<crate::system::window::window_key::KeyboardClaim>> {
    if background_focus_matches(element, pid, deadline, BACKGROUND_FOCUS_FIRST_WAIT) {
        return Some(None);
    }
    let awake = crate::system::window::window_key::wake(pid, deadline);
    if awake.is_some() {
        crate::tree::web_content::focus_text_control(element, deadline);
    }
    background_focus_matches(element, pid, deadline, BACKGROUND_FOCUS_WAIT).then_some(awake)
}

fn verify_background_delivery_target(
    expected: &AXElement,
    identity: crate::system::process::process_identity::ProcessIdentity,
    deadline: Deadline,
) -> Result<(), AdapterError> {
    if !identity.still_matches()? {
        return Err(AdapterError::new(
            ErrorCode::StaleRef,
            "Keyboard target process instance changed before PID-targeted text delivery",
        )
        .with_disposition(agent_desktop_core::DeliverySemantics::not_delivered()));
    }
    if background_focus_matches(expected, identity.pid(), deadline, BACKGROUND_FOCUS_RECHECK) {
        return Ok(());
    }
    Err(AdapterError::new(
        ErrorCode::ActionFailed,
        "Target element lost focus before PID-targeted text delivery",
    )
    .with_disposition(agent_desktop_core::DeliverySemantics::not_delivered()))
}

/// Whether `expected` holds its application's keyboard focus within `wait`. A busy
/// application can fail a focus read with a transient error, which counts as "not yet"
/// instead of ending the wait.
fn background_focus_matches(
    expected: &AXElement,
    pid: i32,
    deadline: Deadline,
    wait: Duration,
) -> bool {
    let local_deadline = Instant::now() + wait;
    loop {
        if focused_element_matches(expected, pid, deadline).unwrap_or(false) {
            return true;
        }
        if Instant::now() >= local_deadline {
            return false;
        }
        let Ok(pause) = deadline.remaining_slice(Duration::from_millis(10)) else {
            return false;
        };
        std::thread::sleep(pause);
    }
}
