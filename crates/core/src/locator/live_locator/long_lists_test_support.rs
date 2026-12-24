use super::super::super::test_support::{evidence, window};
use super::super::*;
use crate::{
    AdapterError, Deadline,
    adapter::{ActionOps, InputOps, ObservationOps, SystemOps},
    locator::live_locator::{LocatorMaterialization, LocatorStats, ObservedSubtree},
    wait::deadline::sleep,
};
use std::{ops::Range, sync::Mutex};

const ON_SCREEN: Duration = Duration::from_millis(2);
const OFF_SCREEN: Duration = Duration::from_millis(10);

/// A window that holds one list. Reading a row takes time on the frozen clock,
/// and the application may rebuild the list at one of its rows.
pub(super) struct ListWindow {
    rows: usize,
    shown: Range<usize>,
    rebuilds_at: fn(usize) -> Option<usize>,
    reads: Mutex<Vec<(bool, bool)>>,
}

impl ListWindow {
    pub(super) fn with(rows: usize, shown: Range<usize>) -> Self {
        Self {
            rows,
            shown,
            rebuilds_at: |_| None,
            reads: Mutex::default(),
        }
    }

    pub(super) fn rebuilding(rows: usize, rebuilds_at: fn(usize) -> Option<usize>) -> Self {
        Self {
            rebuilds_at,
            ..Self::with(rows, 0..10)
        }
    }

    /// Whether each read asked for the rows on screen, and to stop at a change.
    pub(super) fn reads(&self) -> Vec<(bool, bool)> {
        self.reads.lock().unwrap().clone()
    }

    pub(super) fn find(
        &self,
        name: &str,
        selection: LocatorSelection,
        timeout_ms: u64,
    ) -> Result<LocatorResolution, AppError> {
        let request = request(selection, timeout_ms);
        resolve_by_rows(&request, |rows| self.read(name, &request, rows))
    }

    pub(super) fn read(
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

pub(super) fn request(selection: LocatorSelection, timeout_ms: u64) -> LocatorResolveRequest {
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
