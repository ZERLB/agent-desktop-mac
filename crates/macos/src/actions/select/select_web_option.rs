//! Choosing from a list a web page draws for a combobox of its own.
//!
//! Writing the text of an option into such a combobox shows the text and
//! chooses nothing: the page acts on the option being pressed. The list is on
//! the page only while it is open, and pages open it on focus, on a click or
//! once text is entered, so each is tried in that order until the option is
//! there to press. A page in a background window hears no focus event, so it is
//! focused again while its application handles input as the active one does.

use agent_desktop_core::{AdapterError, Deadline, DeliverySemantics, ErrorCode};
use std::time::{Duration, Instant};

use super::offer_watch::{Offer, offered, refusal_details};
use super::select_web_list::{linked_list_item, open_list_item};
use crate::tree::AXElement;

const LIST_WAIT: Duration = Duration::from_millis(500);
const VALUE_WAIT: Duration = Duration::from_millis(600);
const POLL: Duration = Duration::from_millis(30);

/// What makes a page open the list of its combobox.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Opening {
    AlreadyOpen,
    Focus,
    Press,
    FocusAwake,
    Text,
}

const OPENINGS: [Opening; 5] = [
    Opening::AlreadyOpen,
    Opening::Focus,
    Opening::Press,
    Opening::FocusAwake,
    Opening::Text,
];

/// Whether `element` is a combobox a page draws, which says that it owns a
/// popup and whether that is open. A native text field with suggestions does
/// not say the second, and its value write is the choice itself; a native
/// `<select>` opens a menu of the application.
pub(crate) fn owns_page_list(element: &AXElement, deadline: Deadline) -> bool {
    crate::tree::surface_read::string(element, "AXRole", deadline)
        .is_ok_and(|role| role.as_deref() == Some("AXComboBox"))
        && crate::actions::owned_menu::has_popup(element, deadline)
        && crate::tree::properties::ax_ipc::attribute_names(element, deadline)
            .is_some_and(|names| names.iter().any(|name| name == "AXExpanded"))
        && crate::tree::web_content::is_inside_web_area(element, deadline)
}

/// Presses the option named `value`, opening the list first when it is closed.
/// Returns whether the control then showed that value with its list closed. An
/// option the page never offers is an error, because the text entered to look
/// for it is not a choice.
pub(crate) fn select(
    element: &AXElement,
    value: &str,
    deadline: Deadline,
) -> Result<bool, AdapterError> {
    let pid =
        crate::system::app::app_ops::pid_from_element(element, deadline).filter(|pid| *pid > 0);
    let _keyboard =
        pid.and_then(|pid| crate::actions::web_keyboard::claim(element, pid, deadline).ok());
    let mut awake = None;
    let mut seen = Offer::default();
    let option = first_offered(
        |opening| {
            if opening == Opening::FocusAwake {
                awake = pid.and_then(|pid| crate::system::window::window_key::wake(pid, deadline));
                if awake.is_none() {
                    return Ok(false);
                }
            }
            open(element, value, opening, deadline)
        },
        |opening| {
            let option = wait_for_option(element, value, opening, deadline)?;
            if option.is_none() && seen.is_empty() {
                seen = offered(None, Some(element), deadline);
            }
            Ok(option)
        },
    )?;
    let Some(option) = option else {
        return Err(not_offered(value, &seen));
    };
    super::select_menu::prepare(&option, deadline)?;
    if !crate::actions::ax_helpers::try_ax_action_or_err(&option, "AXPress", deadline)? {
        return Err(not_offered(value, &seen));
    }
    Ok(took_value(element, value, deadline))
}

fn not_offered(value: &str, seen: &Offer) -> AdapterError {
    AdapterError::new(
        ErrorCode::ActionFailed,
        "The page did not offer the requested option, so nothing was chosen",
    )
    .with_details(refusal_details(value, seen))
    .with_disposition(DeliverySemantics::delivered_unverified())
    .with_suggestion(
        "The control may hold the requested text without a choice. Select one of details.option_names by its exact name; without that list, snapshot the control to read the options it shows. Use 'set-value' for free text.",
    )
}

/// Runs the openings in order and stops at the first after which the option is
/// offered, so a list that is open is never pressed closed. Once an opening was
/// delivered, a later error is no longer one that sent nothing.
fn first_offered<T>(
    mut open: impl FnMut(Opening) -> Result<bool, AdapterError>,
    mut offered: impl FnMut(Opening) -> Result<Option<T>, AdapterError>,
) -> Result<Option<T>, AdapterError> {
    let mut delivered = false;
    let mark = |delivered: bool, error: AdapterError| {
        if delivered {
            error.with_disposition(DeliverySemantics::delivered_unverified())
        } else {
            error
        }
    };
    for opening in OPENINGS {
        if !open(opening).map_err(|error| mark(delivered, error))? {
            continue;
        }
        delivered |= opening != Opening::AlreadyOpen;
        if let Some(option) = offered(opening).map_err(|error| mark(delivered, error))? {
            return Ok(Some(option));
        }
    }
    Ok(None)
}

/// Performs one opening. `false` means it does not apply or was refused, so
/// there is nothing to wait for.
fn open(
    element: &AXElement,
    value: &str,
    opening: Opening,
    deadline: Deadline,
) -> Result<bool, AdapterError> {
    super::select_menu::prepare(element, deadline)?;
    match opening {
        Opening::AlreadyOpen => Ok(is_expanded(element, deadline)),
        Opening::Focus | Opening::FocusAwake => {
            crate::tree::web_content::focus_text_control(element, deadline);
            Ok(true)
        }
        Opening::Press if is_expanded(element, deadline) => Ok(false),
        Opening::Press => {
            crate::actions::ax_helpers::try_ax_action_or_err(element, "AXPress", deadline)
        }
        Opening::Text => Ok(crate::actions::ax_helpers::is_attr_settable(
            element, "AXValue", deadline,
        )? && crate::actions::ax_helpers::set_ax_value_coerced(
            element, value, deadline,
        )
        .is_ok()),
    }
}

pub(super) fn is_expanded(element: &AXElement, deadline: Deadline) -> bool {
    crate::tree::surface_read::boolean(element, "AXExpanded", deadline)
        .ok()
        .flatten()
        == Some(true)
}

/// Looks for the option while the page opens its list. Until the control says
/// that the list is open, only one it names is its own: another list nearby can
/// hold an item of the same name.
fn wait_for_option(
    element: &AXElement,
    value: &str,
    opening: Opening,
    deadline: Deadline,
) -> Result<Option<AXElement>, AdapterError> {
    let wait = if opening == Opening::AlreadyOpen {
        Duration::ZERO
    } else {
        LIST_WAIT
    };
    poll(wait, deadline, || {
        if is_expanded(element, deadline) {
            open_list_item(element, value, deadline)
        } else {
            Ok(linked_list_item(element, value, deadline))
        }
    })
}

/// Whether the control shows `value` and closed its list. The text alone is no
/// proof, because entering it may have been what opened the list.
fn took_value(element: &AXElement, value: &str, deadline: Deadline) -> bool {
    poll(VALUE_WAIT, deadline, || {
        Ok(crate::tree::copy_value_typed(element, deadline)
            .filter(|shown| shown.trim().eq_ignore_ascii_case(value.trim()))
            .filter(|_| !is_expanded(element, deadline)))
    })
    .is_ok_and(|shown| shown.is_some())
}

/// Reads until `read` has an answer or `wait` is over. One read always runs.
fn poll<T>(
    wait: Duration,
    deadline: Deadline,
    mut read: impl FnMut() -> Result<Option<T>, AdapterError>,
) -> Result<Option<T>, AdapterError> {
    let end = Instant::now() + wait;
    loop {
        if let Some(answer) = read()? {
            return Ok(Some(answer));
        }
        if Instant::now() >= end {
            return Ok(None);
        }
        std::thread::sleep(deadline.remaining_slice(POLL)?.min(POLL));
    }
}

#[cfg(test)]
#[path = "select_web_option_tests.rs"]
mod tests;
