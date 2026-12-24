//! The menu a browser shows for a `<select>` of a page.
//!
//! Chromium publishes the options twice: below the control, as page content
//! without titles, and in the menu on the screen, beside the page. Only that
//! menu closes when an item is pressed or the menu is cancelled; the copy in
//! the page answers both as done and leaves it open over every window.

use agent_desktop_core::{AdapterError, Deadline};

use super::{
    AXElement,
    app_menu::displayed_menu,
    surface_read,
    surface_search::{ChildExpansion, find_surface_descendant_with},
};

pub(crate) fn shown_beside_page(
    control: &AXElement,
    deadline: Deadline,
) -> Result<Option<AXElement>, AdapterError> {
    let Some(window) = surface_read::element(control, "AXWindow", deadline)? else {
        return Ok(None);
    };
    let found = find_surface_descendant_with(
        window,
        "window".into(),
        ChildExpansion::AnchorsOnly,
        deadline,
        |element, expand| {
            let role = surface_read::string(element, "AXRole", deadline)?;
            let role = role.as_deref();
            if role == Some("AXMenu") {
                return Ok((displayed_menu(element, deadline)?, Vec::new()));
            }
            if !expand || is_outside_the_search(role) {
                return Ok((false, Vec::new()));
            }
            Ok((
                false,
                surface_read::elements(element, "AXChildren", deadline)?,
            ))
        },
    )?;
    Ok(found.map(|(_, menu)| menu))
}

/// The page itself, whose copy of the menu is not the one on the screen, and
/// the toolbar, which never holds it.
fn is_outside_the_search(role: Option<&str>) -> bool {
    matches!(role, Some("AXWebArea" | "AXToolbar"))
}

#[cfg(test)]
mod tests {
    use super::is_outside_the_search;

    #[test]
    fn the_copy_of_the_menu_inside_the_page_is_never_the_one_on_the_screen() {
        assert!(is_outside_the_search(Some("AXWebArea")));
        for role in ["AXScrollArea", "AXGroup", "AXWindow"] {
            assert!(!is_outside_the_search(Some(role)));
        }
    }
}
