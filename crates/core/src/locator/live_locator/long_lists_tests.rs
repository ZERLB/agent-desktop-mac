use super::super::test_support::{evidence, node, tree, window};
use super::*;
use crate::{
    AdapterError, Deadline, ErrorCode,
    adapter::{ActionOps, InputOps, ObservationOps, SystemOps},
    locator::live_locator::{
        LocatorMaterialization, LocatorStats, ObservedSubtree, incomplete_locator_error,
    },
    wait::deadline::{VirtualClock, sleep},
};
use std::{ops::Range, sync::Mutex};

const ON_SCREEN: Duration = Duration::from_millis(2);
const OFF_SCREEN: Duration = Duration::from_millis(10);

/// A window that holds one list. Reading a row takes time on the frozen clock,
/// and the application may rebuild the list at one of its rows.
struct ListWindow {
    rows: usize,
    shown: Range<usize>,
    rebuilds_at: fn(usize) -> Option<usize>,
    reads: Mutex<Vec<(bool, bool)>>,
}

impl ListWindow {
    fn with(rows: usize, shown: Range<usize>) -> Self {
        Self {
            rows,
            shown,
            rebuilds_at: |_| None,
            reads: Mutex::default(),
        }
    }

    fn rebuilding(rows: usize, rebuilds_at: fn(usize) -> Option<usize>) -> Self {
        Self {
            rebuilds_at,
            ..Self::with(rows, 0..10)
        }
    }

    /// Whether each read asked for the rows on screen, and to stop at a change.
    fn reads(&self) -> Vec<(bool, bool)> {
        self.reads.lock().unwrap().clone()
    }

    fn find(
        &self,
        name: &str,
        selection: LocatorSelection,
        timeout_ms: u64,
    ) -> Result<LocatorResolution, AppError> {
        let request = request(selection, timeout_ms);
        resolve_by_rows(&request, |rows| self.read(name, &request, rows))
    }

    fn read(
        &self,
        name: &str,
        request: &LocatorResolveRequest,
        rows: Rows,
    ) -> Result<LocatorResolution, AppError> {
        let query = LocatorQuery {
            identity: crate::IdentityPredicate {
                name: Some(name.into()),
                ..Default::default()
            },
            exact: true,
            ..Default::default()
        };
        let window = window();
        resolve_query_over(
            self,
            &query,
            ObservationRoot::Window(&window),
            request,
            rows,
        )
    }
}

fn request(selection: LocatorSelection, timeout_ms: u64) -> LocatorResolveRequest {
    LocatorResolveRequest {
        selection,
        deadline: Deadline::after(timeout_ms).unwrap(),
        max_raw_depth: 50,
        surface: None,
        materialization: LocatorMaterialization::None,
    }
}

impl ObservationOps for ListWindow {
    fn observe_tree(
        &self,
        root: ObservationRoot<'_>,
        request: &ObservationRequest,
    ) -> Result<ObservedTree, AdapterError> {
        let mode = request.observation_mode;
        let attempt = {
            let mut reads = self.reads.lock().unwrap();
            reads.push((mode.visible_rows, mode.stop_on_change));
            reads.len() - 1
        };
        let asked = if mode.visible_rows {
            self.shown.clone()
        } else {
            0..self.rows
        };
        let mut stats = LocatorStats::default();
        let mut rows = Vec::new();
        let mut settled = false;
        for row in asked {
            if request.deadline.is_expired() {
                stats.reads.health.deadline_exhausted = 1;
                break;
            }
            sleep(if self.shown.contains(&row) {
                ON_SCREEN
            } else {
                OFF_SCREEN
            });
            if (self.rebuilds_at)(attempt) == Some(row) {
                stats.traversal.limits.child_count_changes += 1;
                if mode.stop_on_change {
                    break;
                }
                continue;
            }
            let cell = evidence("cell", Some(&format!("row {row}")));
            settled = request
                .early_stop
                .as_ref()
                .is_some_and(|stop| stop.is_match(&cell));
            rows.push(
                ObservedSubtree::new(cell, Vec::new(), true, None)
                    .with_source_child_index(row)
                    .with_predecessors_complete(rows.len() == row),
            );
            if settled {
                break;
            }
        }
        let unread = self.rows - rows.len();
        let whole = unread == 0;
        let says_how_many = mode.visible_rows || !settled;
        if says_how_many {
            stats.traversal.limits.rows_read = rows.len() as u64;
            stats.traversal.limits.rows_unread = unread as u64;
        }
        stats.traversal.nodes_visited = rows.len() as u64;
        let holds = (!whole && says_how_many).then_some(self.rows as u32);
        let list = ObservedSubtree::new(evidence("list", Some("Rows")), rows, whole, holds);
        let window = ObservedSubtree::new(evidence("window", Some("App")), vec![list], whole, None);
        let source =
            crate::locator::live_locator::ObservationSource::from_root(&root, request.surface);
        ObservedTree::from_roots(vec![window], source, stats, whole)
    }
}

impl ActionOps for ListWindow {}
impl InputOps for ListWindow {}
impl SystemOps for ListWindow {}

const ALL: LocatorSelection = LocatorSelection::All { limit: None };

#[test]
fn a_list_that_fits_in_the_time_is_searched_whole() {
    let _clock = VirtualClock::freeze();
    let window = ListWindow::with(60, 0..10);

    let answer = window.find("row 3", ALL, 5_000).unwrap();

    assert_eq!(answer.meta.total_matches, 1);
    assert!(answer.meta.selection_complete);
    assert_eq!(answer.meta.rows_not_searched, 0);
    assert_eq!(window.reads(), [(true, true), (false, true)]);
}

#[test]
fn a_match_on_screen_answers_at_once_when_the_rest_would_not_fit() {
    let clock = VirtualClock::freeze();
    let window = ListWindow::with(1_500, 0..10);

    let answer = window.find("row 3", ALL, 5_000).unwrap();

    assert_eq!(answer.meta.total_matches, 1);
    assert_eq!(answer.meta.rows_not_searched, 1_490);
    assert!(answer.meta.truncated);
    assert_eq!(window.reads().len(), 1);
    assert!(clock.elapsed() < Duration::from_millis(100));
}

#[test]
fn a_first_match_on_screen_needs_only_the_rows_ahead_of_it() {
    let _clock = VirtualClock::freeze();
    let top = ListWindow::with(1_500, 0..10);
    let answer = top.find("row 3", LocatorSelection::First, 5_000).unwrap();
    assert!(answer.meta.selection_complete);
    assert_eq!(answer.meta.rows_not_searched, 0);
    assert_eq!(top.reads().len(), 1);

    let scrolled = ListWindow::with(1_500, 1_200..1_210);
    let answer = scrolled
        .find("row 1203", LocatorSelection::First, 5_000)
        .unwrap();
    assert_eq!(answer.meta.rows_not_searched, 1_200);
    assert_eq!(scrolled.reads().len(), 1);
}

#[test]
fn a_match_off_screen_is_found_with_the_time_there_is() {
    let _clock = VirtualClock::freeze();
    let window = ListWindow::with(1_500, 0..10);

    let answer = window.find("row 300", ALL, 5_000).unwrap();

    assert_eq!(answer.meta.total_matches, 1);
    assert!(!answer.meta.selection_complete);
    let unread = answer.meta.rows_not_searched;
    assert!((900..1_200).contains(&unread), "{unread} rows");
    assert_eq!(window.reads().len(), 2);
}

#[test]
fn rows_left_unread_without_a_match_are_an_error_that_counts_them() {
    let _clock = VirtualClock::freeze();
    let window = ListWindow::with(1_500, 0..10);

    let error = window.find("row 1400", LocatorSelection::First, 5_000);

    let AppError::Adapter(error) = error.err().unwrap() else {
        panic!("expected an adapter error");
    };
    let details = error.details.unwrap();
    assert_eq!(details["cause"], "unread_rows");
    assert_eq!(details["query_stats"]["reads"]["observation_attempts"], 1);
    let read = details["query_stats"]["traversal"]["limits"]["rows_read"].as_u64();
    let read = read.expect("the rows read");
    assert!((300..600).contains(&read), "{read} rows");
    let unread = 1_500 - read;
    assert!(
        error.message.contains(&format!("{read} rows")),
        "{}",
        error.message
    );
    assert!(
        error.message.contains(&format!("{unread} more")),
        "{}",
        error.message
    );

    let answer = window
        .find("row 1400", LocatorSelection::First, 60_000)
        .unwrap();
    assert!(answer.meta.selection_complete);
}

#[test]
fn a_count_and_a_last_match_go_straight_to_every_row() {
    for selection in [
        LocatorSelection::Count,
        LocatorSelection::Last,
        LocatorSelection::Strict,
    ] {
        let _clock = VirtualClock::freeze();
        let window = ListWindow::with(60, 0..10);
        let answer = window.find("row 40", selection, 5_000).unwrap();
        assert_eq!(answer.meta.total_matches, 1);
        assert!(answer.meta.selection_complete);
        assert_eq!(window.reads(), [(false, true)]);
    }
}

#[test]
fn a_list_rebuilt_once_is_read_again_from_that_moment() {
    let clock = VirtualClock::freeze();
    let window = ListWindow::rebuilding(300, |read| (read == 1).then_some(150));

    let answer = window.find("row 290", ALL, 60_000).unwrap();

    assert!(answer.meta.selection_complete);
    assert_eq!(answer.meta.changed_while_reading, 0);
    assert_eq!(window.reads().len(), 3);
    assert!(clock.elapsed() < Duration::from_millis(4_800));
}

#[test]
fn a_list_rebuilt_faster_than_it_can_be_read_gives_what_was_found() {
    let _clock = VirtualClock::freeze();
    let window = ListWindow::rebuilding(500, |read| (read > 0).then_some(400));

    let answer = window.find("row 200", ALL, 60_000).unwrap();

    assert_eq!(answer.meta.total_matches, 1);
    assert_eq!(answer.meta.changed_while_reading, 1);
    assert_eq!(answer.meta.rows_not_searched, 1);
    assert_eq!(
        window.reads(),
        [(true, true), (false, true), (false, true), (false, false)],
        "the same loss twice makes the next read go on past it"
    );

    let error = window.find("row 999", LocatorSelection::First, 60_000);
    let AppError::Adapter(error) = error.err().unwrap() else {
        panic!("expected an adapter error");
    };
    assert_eq!(error.details.unwrap()["cause"], "window_changed");
}

#[test]
fn a_change_with_no_time_to_read_again_does_not_stop_the_search() {
    let _clock = VirtualClock::freeze();
    let window = ListWindow::rebuilding(420, |read| (read > 0).then_some(20));

    let answer = window.find("row 200", ALL, 5_000).unwrap();

    assert_eq!(answer.meta.total_matches, 1);
    assert_eq!(answer.meta.changed_while_reading, 1);
    assert_eq!(window.reads(), [(true, true), (false, false)]);
}

#[test]
fn a_match_on_screen_outlives_a_further_read_that_loses_it() {
    for (code, stands) in [
        (ErrorCode::StaleRef, true),
        (ErrorCode::Timeout, true),
        (ErrorCode::PermDenied, false),
    ] {
        let _clock = VirtualClock::freeze();
        let window = ListWindow::with(60, 0..10);
        let request = request(ALL, 5_000);
        let answer = resolve_by_rows(&request, |rows| match rows {
            Rows::OnScreen => window.read("row 3", &request, rows),
            _ => Err(AdapterError::new(code.clone(), "the rows moved")
                .with_disposition(crate::DeliverySemantics::not_delivered())
                .into()),
        });
        assert_eq!(
            answer.ok().map(|answer| answer.meta.rows_not_searched),
            stands.then_some(50),
            "{code:?}"
        );
    }
}

#[test]
fn rows_ahead_of_the_match_are_told_from_the_ones_after_it() {
    let mut nodes = vec![
        node(0, evidence("window", None), vec![1, 5], &[]),
        node(1, evidence("list", None), vec![2, 3, 4], &[0]),
    ];
    for (order, row) in [(2, 5), (3, 6), (4, 9)] {
        nodes.push(node(order, evidence("cell", None), vec![], &[0, row]));
    }
    nodes.push(node(5, evidence("button", None), vec![], &[1]));
    nodes[1].children_count = Some(40);
    let observed = tree(nodes, vec![0], false);

    assert_eq!(unread_rows(&observed, None), 37);
    assert_eq!(unread_rows(&observed, Some(1)), 0);
    assert_eq!(unread_rows(&observed, Some(2)), 5);
    assert_eq!(unread_rows(&observed, Some(4)), 7);
    assert_eq!(unread_rows(&observed, Some(5)), 37);
}

#[test]
fn an_incomplete_count_still_says_why() {
    let _clock = VirtualClock::freeze();
    let window = ListWindow::with(1_500, 0..10);

    let count = window.find("row 3", LocatorSelection::Count, 5_000);

    let details = match count {
        Ok(answer) => incomplete_locator_error(&answer).details,
        Err(AppError::Adapter(error)) => error.details,
        Err(other) => panic!("expected an adapter error, got {other}"),
    };
    assert_ne!(details.unwrap()["cause"], "unreadable_elements");
}
