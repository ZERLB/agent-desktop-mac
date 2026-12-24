use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LocatorResolutionMeta {
    pub total_matches: u32,
    pub complete: bool,
    pub selection_complete: bool,
    pub truncated: bool,
    /// Rows of long lists that stayed unread and could change this answer. Zero
    /// when the matches are proven over every row that bears on them.
    pub rows_not_searched: u64,
    /// Elements that were gone or new before they could be read, and could
    /// change this answer. Zero when the matches are proven without them.
    pub changed_while_reading: u64,
    pub roles_present: Vec<String>,
}

impl LocatorResolutionMeta {
    /// Whether this answer found something in a window it could not read whole,
    /// and what it missed is counted: rows left unread, or elements the
    /// application changed before they could be read.
    pub(crate) fn found_with_a_counted_gap(&self) -> bool {
        self.total_matches > 0 && (self.rows_not_searched > 0 || self.changed_while_reading > 0)
    }
}
