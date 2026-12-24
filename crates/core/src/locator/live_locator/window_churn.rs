//! What the attempts so far say about a window its application keeps changing.
//!
//! An attempt stops at the first change it meets, because the one after it then
//! starts right after that change, with the longest quiet spell ahead. When
//! that is not enough either, the window changes faster than it can be read.

use super::LocatorStats;
use std::time::Duration;

/// An attempt this long read a good part of the window before the change.
const LONG_ATTEMPT: Duration = Duration::from_secs(1);

/// Long attempts in a row, each cut by a change, that settle the matter. The
/// first of them may have started right before a change.
const LONG_ATTEMPTS_CUT: usize = 3;

#[derive(Debug, Default)]
pub(super) struct WindowChurn {
    last_lost: Option<(u64, u64)>,
    same_loss_again: bool,
    long_attempts_cut: usize,
}

impl WindowChurn {
    pub(super) fn note(&mut self, stats: &LocatorStats, took: Duration) {
        let lost = lost_elements(stats);
        self.same_loss_again = lost.is_some() && lost == self.last_lost;
        self.last_lost = lost;
        self.long_attempts_cut = if lost.is_some() && took >= LONG_ATTEMPT {
            self.long_attempts_cut + 1
        } else {
            0
        };
    }

    /// Whether the last two attempts lost the same elements. An application
    /// that lists elements it no longer has loses them every time, so stopping
    /// there again would leave the rest of the window unread.
    pub(super) fn loses_the_same(&self) -> bool {
        self.same_loss_again
    }

    pub(super) fn outpaces_reading(&self) -> bool {
        self.long_attempts_cut >= LONG_ATTEMPTS_CUT
    }
}

/// How many elements an attempt lost to changes in the application, with the
/// size of that attempt, when changes are all that cut it short.
fn lost_elements(stats: &LocatorStats) -> Option<(u64, u64)> {
    let changes = stats.traversal.limits.child_count_changes;
    let health = &stats.reads.health;
    (changes > 0 && health.cannot_complete == 0 && health.deadline_exhausted == 0)
        .then_some((changes, stats.traversal.nodes_visited))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut_after(nodes: u64) -> LocatorStats {
        let mut stats = LocatorStats::default();
        stats.traversal.limits.child_count_changes = 1;
        stats.traversal.nodes_visited = nodes;
        stats
    }

    #[test]
    fn three_long_attempts_in_a_row_say_the_window_never_reads_whole() {
        let mut churn = WindowChurn::default();
        for nodes in [900, 4000] {
            churn.note(&cut_after(nodes), Duration::from_secs(4));
            assert!(!churn.outpaces_reading());
        }
        churn.note(&cut_after(4100), Duration::from_secs(4));
        assert!(churn.outpaces_reading());
    }

    #[test]
    fn a_short_or_a_quiet_attempt_starts_the_count_again() {
        let mut churn = WindowChurn::default();
        for quiet in [cut_after(30), LocatorStats::default()] {
            churn.note(&cut_after(900), Duration::from_secs(4));
            churn.note(&cut_after(901), Duration::from_secs(4));
            churn.note(&quiet, Duration::from_millis(80));
            churn.note(&cut_after(902), Duration::from_secs(4));
            assert!(!churn.outpaces_reading());
        }
    }

    #[test]
    fn a_window_that_keeps_moving_quickly_is_read_until_the_time_is_over() {
        let mut churn = WindowChurn::default();
        for nodes in 0..50 {
            churn.note(&cut_after(nodes), Duration::from_millis(80));
            assert!(!churn.outpaces_reading());
        }
    }

    #[test]
    fn the_same_loss_twice_in_a_row_is_an_element_that_is_never_there() {
        let mut churn = WindowChurn::default();
        churn.note(&cut_after(30), Duration::from_millis(80));
        assert!(!churn.loses_the_same());
        churn.note(&cut_after(30), Duration::from_millis(80));
        assert!(churn.loses_the_same());
        churn.note(&cut_after(31), Duration::from_millis(80));
        assert!(!churn.loses_the_same());
    }

    #[test]
    fn a_read_that_ran_out_of_time_says_nothing_about_the_window() {
        let mut churn = WindowChurn::default();
        let mut late = cut_after(30);
        late.reads.health.deadline_exhausted = 1;
        for _ in 0..4 {
            churn.note(&late, Duration::from_secs(4));
        }
        assert!(!churn.loses_the_same() && !churn.outpaces_reading());
    }
}
