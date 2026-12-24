//! What a `find` answer says about the part of the window it did not search.

use crate::locator::live_locator::LocatorResolutionMeta;
use serde_json::{Value, json};

const ROWS_NOTE: &str = "A list in this window is too long to read whole in time, so a match in these rows, or further down the window, may be missing here. To search them too, raise --timeout-ms, allowing about 15 seconds for each thousand rows, or filter or scroll the list and run find again.";

const CHANGES_NOTE: &str = "The application replaced part of this window while it was read, so a match among the elements it replaced may be missing here. Run find again, or filter or scroll the list first.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct FindGaps {
    rows: u64,
    changes: u64,
}

impl FindGaps {
    pub(super) fn of(meta: &LocatorResolutionMeta) -> Self {
        Self {
            rows: meta.rows_not_searched,
            changes: meta.changed_while_reading,
        }
    }

    pub(super) fn attach(self, response: &mut Value) {
        if self.rows > 0 {
            response["rows_not_searched"] = json!({ "rows": self.rows, "note": ROWS_NOTE });
        }
        if self.changes > 0 {
            response["changed_while_reading"] =
                json!({ "changes": self.changes, "note": CHANGES_NOTE });
        }
    }
}

#[cfg(test)]
#[path = "find_gaps_tests.rs"]
mod tests;
