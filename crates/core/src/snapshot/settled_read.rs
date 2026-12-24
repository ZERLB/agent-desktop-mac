//! Repeats a window read that the application changed while it ran.
//!
//! A live list (a process table, a feed, a log) replaces its elements from time
//! to time. A walk that crosses one of those changes still holds elements that
//! are gone, so whole rows are missing from its tree and nothing tells it apart
//! from a whole one. Reading again a moment later returns them.

use std::time::Duration;

use super::SnapshotResult;
use crate::{AppError, Deadline, locator::live_locator::ObservedTree, wait::deadline};
use serde_json::{Value, json};

/// Reads of one window at most, the first one included.
const MAX_READS: usize = 3;

/// A read is repeated only while the reads so far took less than this, so a
/// large page that never stops changing costs one read and not three.
const REPEAT_WHILE_UNDER: Duration = Duration::from_secs(1);

const REPEAT_PAUSE: Duration = Duration::from_millis(10);

const NOTE: &str = "The application replaced part of this window while it was read, so some elements are missing from the tree. Run snapshot again to read them.";

/// Reads until a tree comes out that the application did not change meanwhile.
/// When none does, returns the one with the most elements, whose stats still
/// count the changes.
pub(super) fn settled(
    deadline: Deadline,
    mut read: impl FnMut() -> Result<ObservedTree, AppError>,
) -> Result<ObservedTree, AppError> {
    let started = deadline::now();
    let mut kept = read()?;
    for _ in 1..MAX_READS {
        let spent = deadline::now().saturating_duration_since(started);
        if changes(&kept) == 0 || spent >= REPEAT_WHILE_UNDER || deadline.remaining() <= spent {
            break;
        }
        deadline.pause(REPEAT_PAUSE);
        let Ok(again) = read() else {
            break;
        };
        let same_result = outline(&again) == outline(&kept);
        if ended_whole(&again) || again.nodes.len() > kept.nodes.len() {
            kept = again;
        }
        if same_result {
            break;
        }
    }
    Ok(kept)
}

/// How many times this read found the application changing what it was reading.
/// A change that left the structure whole, such as one inside a label, loses no
/// element and counts as none.
pub(super) fn changes(observed: &ObservedTree) -> u64 {
    if observed.is_complete() {
        0
    } else {
        observed.stats.traversal.limits.child_count_changes
    }
}

fn ended_whole(observed: &ObservedTree) -> bool {
    changes(observed) == 0 && observed.stats.reads.health.deadline_exhausted == 0
}

/// An application that always lists elements it no longer has gives the same
/// outline twice, and more reads would not change it.
fn outline(observed: &ObservedTree) -> (usize, u64) {
    (observed.nodes.len(), changes(observed))
}

impl SnapshotResult {
    /// What `data.changed_while_reading` says when elements are missing because
    /// the application replaced them during the read.
    pub(super) fn changed_while_reading_note(&self) -> Option<Value> {
        (self.changes_while_reading > 0)
            .then(|| json!({ "changes": self.changes_while_reading, "note": NOTE }))
    }
}

#[cfg(test)]
#[path = "settled_read_tests.rs"]
mod tests;
