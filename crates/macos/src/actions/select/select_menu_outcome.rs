use agent_desktop_core::{AdapterError, DeliverySemantics, ErrorCode};

/// Opening the menu is already a delivery. In a menu that was open before,
/// an item that was never found means nothing was pressed; any other error
/// keeps the disposition its own mutation reported.
pub(super) fn failed_selection(opened_menu: bool, error: AdapterError) -> AdapterError {
    if opened_menu {
        return error.with_disposition(DeliverySemantics::delivered_unverified());
    }
    let item_not_found = error
        .details
        .as_ref()
        .and_then(|details| details.get("kind"))
        .and_then(serde_json::Value::as_str)
        .is_some_and(|kind| matches!(kind, "select_menu_item_not_found" | "option_not_offered"));
    if item_not_found {
        error.with_disposition(DeliverySemantics::not_delivered())
    } else {
        error
    }
}

/// The control's own open menu is the one to choose from. A menu that some
/// other control opened is refused before anything is pressed, because an
/// item of the same name there would select into the wrong control.
pub(super) fn needs_opening(
    own_menu_open: bool,
    any_menu_open: impl FnOnce() -> Result<bool, AdapterError>,
) -> Result<bool, AdapterError> {
    if own_menu_open {
        return Ok(false);
    }
    if any_menu_open()? {
        return Err(AdapterError::new(
            ErrorCode::ActionFailed,
            "Select refused to use a menu that another control opened",
        )
        .with_suggestion("Dismiss the open menu and retry select.")
        .with_disposition(DeliverySemantics::not_delivered()));
    }
    Ok(true)
}
