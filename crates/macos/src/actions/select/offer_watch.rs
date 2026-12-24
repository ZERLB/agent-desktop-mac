//! Answering soon that an open menu or list does not hold the requested option.
//!
//! A list can be filled after it opens, so one reading without the option
//! proves nothing. Two readings in a row with the same options do, and the
//! answer names them, so the caller can choose without reading the screen again.

use agent_desktop_core::{AdapterError, Deadline, ErrorCode};
use std::time::{Duration, Instant};

use crate::tree::AXElement;

const READ_EVERY: Duration = Duration::from_millis(500);
const MAX_NAMES: usize = 60;
const MAX_NAME_CHARS: usize = 120;
const MAX_NODES: usize = 400;
const MAX_DEPTH: u8 = 4;

/// The options one reading found: the first names, and how many items follow
/// them. Only so many are read, because a list can hold thousands.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Offer {
    names: Vec<String>,
    more: usize,
}

impl Offer {
    pub(super) fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

pub(super) struct OfferWatch {
    next_read: Instant,
    last: Offer,
}

impl OfferWatch {
    pub(super) fn start(now: Instant) -> Self {
        Self {
            next_read: now + READ_EVERY,
            last: Offer::default(),
        }
    }

    /// The refusal of `value` once two readings in a row gave the same options.
    /// `read` answers no option while the list is closed, empty or unreadable.
    pub(super) fn refusal(
        &mut self,
        value: &str,
        now: Instant,
        read: impl FnOnce() -> Offer,
    ) -> Option<AdapterError> {
        if now < self.next_read {
            return None;
        }
        self.next_read = now + READ_EVERY;
        let offer = read();
        let settled = !offer.is_empty() && offer == self.last;
        self.last = offer;
        settled.then(|| not_offered(value, &self.last))
    }
}

/// The options that can be chosen in the open menu or, without one, in a list
/// of the web control itself.
pub(super) fn offered(
    menu: Option<&AXElement>,
    web_control: Option<&AXElement>,
    deadline: Deadline,
) -> Offer {
    let lists = match (menu, web_control) {
        (Some(menu), _) => vec![menu.clone()],
        (None, Some(control)) => super::select_web_list::own_lists(control, deadline),
        (None, None) => Vec::new(),
    };
    lists
        .iter()
        .map(|list| read_offer(list, deadline).unwrap_or_default())
        .find(|offer| !offer.is_empty())
        .unwrap_or_default()
}

fn read_offer(list: &AXElement, deadline: Deadline) -> Result<Offer, AdapterError> {
    let mut names = Vec::new();
    let mut stack = vec![(list.clone(), 0_u8)];
    for _ in 0..MAX_NODES {
        if names.len() == MAX_NAMES {
            break;
        }
        let Some((candidate, depth)) = stack.pop() else {
            break;
        };
        if let Some(name) = super::select_name::choosable_name(&candidate, deadline)? {
            names.push(name.chars().take(MAX_NAME_CHARS).collect());
        } else if depth < MAX_DEPTH {
            let children = crate::tree::surface_read::elements(&candidate, "AXChildren", deadline)?;
            stack.extend(children.into_iter().rev().map(|child| (child, depth + 1)));
        }
    }
    Ok(Offer {
        names,
        more: stack.len(),
    })
}

/// The `details` of an option that is not offered, with the names that are when
/// they could be read.
pub(super) fn refusal_details(value: &str, offer: &Offer) -> serde_json::Value {
    let mut details = serde_json::json!({
        "kind": "option_not_offered",
        "requested_chars": value.chars().count(),
    });
    if !offer.is_empty() {
        details["option_names"] = serde_json::json!(offer.names);
        details["option_count"] = serde_json::json!(offer.names.len() + offer.more);
    }
    details
}

fn not_offered(value: &str, offer: &Offer) -> AdapterError {
    AdapterError::new(
        ErrorCode::ActionFailed,
        "The control does not offer the requested option, so nothing was chosen",
    )
    .with_details(refusal_details(value, offer))
    .with_suggestion(
        "Select one of details.option_names by its exact name. When details.option_count is larger than that list, open the control with click and run snapshot --surface menu to read the rest.",
    )
}

#[cfg(test)]
#[path = "offer_watch_tests.rs"]
mod tests;
