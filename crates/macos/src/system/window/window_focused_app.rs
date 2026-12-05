//! Which application has keyboard focus.
//!
//! The system-wide accessibility element answers this question, but on some
//! systems it answers `kAXErrorCannotComplete` for every application, even
//! with accessibility granted. A focus confirmation that relies on it alone
//! then never observes the window it just focused, and waits out its whole
//! deadline before failing an action that succeeded. The window server's
//! front process is asked instead when the system-wide read gives no answer;
//! callers still confirm the application with its own `AXFrontmost`.

use agent_desktop_core::{AdapterError, ErrorCode};

#[cfg(target_os = "macos")]
use agent_desktop_core::Deadline;

/// The pid of the application with keyboard focus, or `None` when neither
/// source names one.
#[cfg(target_os = "macos")]
pub(crate) fn focused_application_pid(deadline: Deadline) -> Result<Option<i32>, AdapterError> {
    choose(
        system_wide_focused_pid(deadline),
        super::window_key_handoff::front_pid,
    )
}

#[cfg(target_os = "macos")]
fn system_wide_focused_pid(deadline: Deadline) -> Result<Option<i32>, AdapterError> {
    let system =
        crate::tree::AXElement(unsafe { accessibility_sys::AXUIElementCreateSystemWide() });
    crate::tree::surface_read::element(&system, "AXFocusedApplication", deadline)?
        .map(|app| crate::tree::properties::ax_ipc::pid(&app, deadline))
        .transpose()
        .map_err(|error| crate::system::focus::map_ax_read_error(error, "read focused application"))
}

/// Keeps the system-wide answer when there is one. A missing answer or a
/// failed read falls back to the window server; a denied permission does
/// not, because it describes the caller's access rather than the system's
/// state. A failed read that the window server cannot replace stays failed.
pub(crate) fn choose(
    system_wide: Result<Option<i32>, AdapterError>,
    window_server: impl FnOnce() -> Option<i32>,
) -> Result<Option<i32>, AdapterError> {
    match system_wide {
        Ok(Some(pid)) => Ok(Some(pid)),
        Ok(None) => Ok(window_server()),
        Err(error) if error.code == ErrorCode::PermDenied => Err(error),
        Err(error) => window_server().map(Some).ok_or(error),
    }
}

#[cfg(test)]
#[path = "window_focused_app_tests.rs"]
mod tests;
