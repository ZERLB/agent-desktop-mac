use super::*;
use crate::adapter::{minimal_accessibility_node, observed_tree};
use crate::locator::live_locator::ObservationRoot;
use crate::wait::deadline::VirtualClock;

/// A read of a window that lists `rows` rows after losing `changes` elements.
fn read_with(rows: usize, changes: u64) -> ObservedTree {
    let mut root = minimal_accessibility_node("window", "Fixture");
    root.children = (0..rows)
        .map(|row| minimal_accessibility_node("row", &format!("Row {row}")))
        .collect();
    root.subtree_truncated = changes > 0;
    let mut observed = observed_tree(&ObservationRoot::Window(&window()), root).unwrap();
    observed.stats.traversal.limits.child_count_changes = changes;
    observed
}

fn window() -> crate::WindowInfo {
    crate::WindowInfo {
        id: "w-1".into(),
        title: "Fixture".into(),
        app: "Fixture".into(),
        pid: crate::ProcessId::new(1),
        process_instance: Some("test-instance".into()),
        bounds: None,
        state: crate::WindowState::default(),
    }
}

/// Runs `settled` over `reads`, each taking `read_ms`, and returns how many
/// elements the kept tree has, its changes and how many reads were made.
fn settle(reads: Vec<ObservedTree>, read_ms: u64, timeout_ms: u64) -> (usize, u64, usize) {
    let clock = VirtualClock::freeze();
    let deadline = Deadline::after(timeout_ms).unwrap();
    let mut reads = reads.into_iter();
    let mut made = 0;
    let kept = settled(deadline, || {
        made += 1;
        clock.advance(Duration::from_millis(read_ms));
        reads
            .next()
            .ok_or_else(|| crate::AdapterError::internal("no more reads").into())
    })
    .expect("the first read succeeds");
    (kept.nodes.len(), changes(&kept), made)
}

#[test]
fn a_read_the_application_left_alone_is_made_once() {
    assert_eq!(settle(vec![read_with(30, 0)], 200, 3_000), (31, 0, 1));
}

#[test]
fn a_read_the_application_changed_is_repeated_until_one_is_whole() {
    let reads = vec![read_with(5, 2), read_with(12, 1), read_with(30, 0)];
    assert_eq!(settle(reads, 200, 3_000), (31, 0, 3));
}

#[test]
fn when_no_read_is_whole_the_one_with_most_elements_stays() {
    let reads = vec![read_with(5, 2), read_with(20, 3), read_with(9, 1)];
    assert_eq!(settle(reads, 200, 3_000), (21, 3, 3));
}

/// Elements that an application lists and no longer has are missing from every
/// read, so the second one already shows that a third would not help.
#[test]
fn an_application_that_always_loses_the_same_elements_is_read_twice() {
    let reads = vec![read_with(30, 1), read_with(30, 1), read_with(30, 1)];
    assert_eq!(settle(reads, 200, 3_000), (31, 1, 2));
}

#[test]
fn a_large_window_that_keeps_changing_is_read_once() {
    let reads = vec![read_with(3_000, 4), read_with(3_000, 3)];
    assert_eq!(settle(reads, 1_200, 10_000), (3_001, 4, 1));
}

#[test]
fn a_read_that_would_not_fit_in_the_timeout_is_not_repeated() {
    let reads = vec![read_with(30, 1), read_with(40, 0)];
    assert_eq!(settle(reads, 600, 1_000), (31, 1, 1));
}

#[test]
fn a_repeated_read_that_fails_keeps_the_first_tree() {
    assert_eq!(settle(vec![read_with(30, 1)], 200, 3_000), (31, 1, 2));
}

/// The deadline can cut the repeated read. It lost no element to the
/// application, but it is not the whole window either.
#[test]
fn a_repeated_read_the_deadline_cut_does_not_replace_a_fuller_one() {
    let mut cut = read_with(4, 0);
    cut.stats.reads.health.deadline_exhausted = 1;
    assert_eq!(settle(vec![read_with(30, 1), cut], 200, 3_000).0, 31);
}

#[test]
fn a_change_that_loses_no_element_is_not_a_reason_to_read_again() {
    let mut whole = read_with(30, 0);
    whole.stats.traversal.limits.child_count_changes = 1;
    assert_eq!(settle(vec![whole], 200, 3_000), (31, 0, 1));
}
