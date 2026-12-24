use super::incomplete_error::{
    IncompleteLocator, has_deterministic_limit, has_transient_incompleteness,
};
use super::{
    LocatorResolution, LocatorResolveRequest, LocatorStats, ObservationRoot, ObservedObservation,
    long_lists::Rows, validate_query, validate_request, window_churn::WindowChurn,
};
use crate::{AppError, adapter::PlatformAdapter, locator::LocatorQuery, wait::deadline::now};
use serde_json::json;
use std::time::{Duration, Instant};

pub fn resolve_query(
    adapter: &dyn PlatformAdapter,
    query: &LocatorQuery,
    root: ObservationRoot<'_>,
    request: &LocatorResolveRequest,
) -> Result<LocatorResolution, AppError> {
    super::long_lists::resolve_query_over(adapter, query, root, request, Rows::All)
}

/// How one attempt at a search reads the window.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AttemptRead {
    pub(crate) deadline: crate::Deadline,
    /// Names too, to tell elements without a token apart.
    pub(crate) names: bool,
    pub(crate) stop_on_change: bool,
}

/// Resolves a query over trees the caller observes. A caller that already holds
/// the read its root resolution took hands that same tree back here, so the refs
/// it publishes are proven by one observation rather than by a second one.
/// `rows` says which rows of long lists those trees hold, and whether an answer
/// may leave part of the window out, as long as it counts it. Such an answer is
/// the last resort: it is given when no attempt could read the window whole.
pub(crate) fn resolve_query_from(
    adapter: &dyn PlatformAdapter,
    query: &LocatorQuery,
    request: &LocatorResolveRequest,
    rows: Rows,
    observe: impl FnMut(AttemptRead) -> Result<ObservedObservation, AppError>,
) -> Result<LocatorResolution, AppError> {
    let mut found = None;
    match resolve_attempts(adapter, query, request, (rows, &mut found), observe) {
        Err(error) if error.code() == crate::ErrorCode::Timeout.as_str() => found.ok_or(error),
        outcome => outcome,
    }
}

fn resolve_attempts(
    adapter: &dyn PlatformAdapter,
    query: &LocatorQuery,
    request: &LocatorResolveRequest,
    (rows, found): (Rows, &mut Option<LocatorResolution>),
    mut observe: impl FnMut(AttemptRead) -> Result<ObservedObservation, AppError>,
) -> Result<LocatorResolution, AppError> {
    validate_query(query)?;
    validate_request(request)?;
    let started = Instant::now();
    let deadline = request.deadline;
    let mut aggregate = LocatorStats::default();
    let mut last_incomplete = None;
    let mut churn = WindowChurn::default();
    let mut selection_retry_used = false;
    let mut read_positional_names = false;
    let target = AttemptTarget {
        adapter,
        query,
        request,
    };
    loop {
        if deadline.remaining().is_zero() {
            return Err(
                IncompleteLocator::Deadline(deadline, &aggregate, last_incomplete)
                    .error()
                    .into(),
            );
        }
        let attempt_started = now();
        let read_by = observation_deadline(request);
        let attempt = AttemptRead {
            deadline: read_by,
            names: read_positional_names,
            stop_on_change: !churn.loses_the_same() && rows.can_be_read_again(read_by.remaining()),
        };
        match observe(attempt).and_then(|observed| {
            resolve_observed_attempt(target, observed, !read_positional_names, &mut aggregate)
        }) {
            Ok(AttemptOutcome::RetryWithNames(stats)) => {
                aggregate.merge_attempt(&stats);
                read_positional_names = true;
            }
            Ok(AttemptOutcome::Resolved(mut resolution)) => {
                resolution.stats.reads.counts.observation_attempts =
                    resolution.stats.reads.counts.observation_attempts.max(1);
                if !resolution.meta.selection_complete && has_deterministic_limit(&resolution.stats)
                {
                    return Err(IncompleteLocator::Search(&resolution).error().into());
                }
                let took = now().saturating_duration_since(attempt_started);
                churn.note(&resolution.stats, took);
                let partial = rows.partial_answer(&resolution);
                let time_is_up =
                    rows.may_stay_unread() && observation_deadline(request).remaining() < took;
                let last_attempt = partial.ends_the_search(attempt.stop_on_change)
                    || time_is_up
                    || churn.outpaces_reading();
                if !resolution.meta.selection_complete
                    && has_transient_incompleteness(&resolution.stats)
                    && !last_attempt
                {
                    last_incomplete = Some(incomplete_evidence(&resolution));
                    aggregate.merge_attempt(&resolution.stats);
                    if partial.is_usable() {
                        *found = Some(resolution);
                    }
                    if deadline.is_expired() {
                        return Err(IncompleteLocator::Deadline(
                            deadline,
                            &aggregate,
                            last_incomplete,
                        )
                        .error()
                        .into());
                    }
                    deadline.pause(RETRY_PAUSE);
                    continue;
                }
                if !resolution.meta.selection_complete
                    && !partial.is_usable()
                    && requires_authoritative_result(request)
                {
                    return Err(IncompleteLocator::Search(&resolution).error().into());
                }
                aggregate.merge_attempt(&resolution.stats);
                aggregate.elapsed_us =
                    u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX);
                resolution.stats = aggregate;
                return Ok(resolution);
            }
            Err(AppError::Adapter(error))
                if request.materialization == super::LocatorMaterialization::SelectedMatches
                    && super::hydrate::retryable_error(&error)
                    && !selection_retry_used
                    && !deadline.is_expired() =>
            {
                selection_retry_used = true;
                last_incomplete = Some(json!({
                    "phase": "hydration",
                    "code": error.code.as_str(),
                    "details": error.details,
                }));
                deadline.pause(RETRY_PAUSE);
            }
            Err(error) => return Err(error),
        }
    }
}

const RETRY_PAUSE: Duration = Duration::from_millis(10);

fn requires_authoritative_result(request: &LocatorResolveRequest) -> bool {
    request.materialization == super::LocatorMaterialization::SelectedMatches
        || !matches!(
            request.selection,
            super::LocatorSelection::All { .. }
                | super::LocatorSelection::Limit(_)
                | super::LocatorSelection::Count
        )
}

fn incomplete_evidence(resolution: &LocatorResolution) -> serde_json::Value {
    json!({
        "observed_matches": resolution.meta.total_matches,
        "child_count_changes": resolution.stats.traversal.limits.child_count_changes,
        "cannot_complete": resolution.stats.reads.health.cannot_complete,
        "deadline_exhausted": resolution.stats.reads.health.deadline_exhausted,
    })
}

#[derive(Clone, Copy)]
struct AttemptTarget<'a> {
    adapter: &'a dyn PlatformAdapter,
    query: &'a LocatorQuery,
    request: &'a LocatorResolveRequest,
}

enum AttemptOutcome {
    Resolved(LocatorResolution),
    RetryWithNames(LocatorStats),
}

fn needs_positional_name_read(resolution: &LocatorResolution, tree: &super::ObservedTree) -> bool {
    let has_tokenless_match = resolution.matches.iter().any(|matched| {
        tree.nodes
            .get(matched.document_order as usize)
            .is_some_and(|node| node.evidence.identifiers.element_token().is_none())
    });
    has_tokenless_match
        && tree.nodes.iter().any(|node| {
            node.native_id_is_positional
                && (node.evidence.name.is_unknown()
                    || (node.evidence.value.is_unknown()
                        && node
                            .evidence
                            .role
                            .known()
                            .is_some_and(|role| crate::tree::roles::is_mutable_value_role(role))))
        })
}

fn resolve_observed_attempt(
    target: AttemptTarget<'_>,
    observed: ObservedObservation,
    allow_name_retry: bool,
    aggregate: &mut LocatorStats,
) -> Result<AttemptOutcome, AppError> {
    let ObservedObservation { mut tree, scope } = observed;
    tree.stats.reads.counts.observation_attempts =
        tree.stats.reads.counts.observation_attempts.max(1);
    let evaluation_request = LocatorResolveRequest {
        materialization: match target.request.materialization {
            super::LocatorMaterialization::SelectedMatches => super::LocatorMaterialization::None,
            other => other,
        },
        ..*target.request
    };
    let (mut resolution, tree) = super::evaluate::evaluate_locator_tree_in(
        tree,
        scope.as_ref(),
        target.query,
        &evaluation_request,
    )?;
    if target.request.materialization == super::LocatorMaterialization::SelectedMatches {
        if allow_name_retry && needs_positional_name_read(&resolution, &tree) {
            return Ok(AttemptOutcome::RetryWithNames(resolution.stats));
        }
        if let Err(error) = super::hydrate::selected_matches(
            target.adapter,
            target.query,
            target.request,
            &mut resolution,
            &tree,
        ) {
            aggregate.merge_attempt(&resolution.stats);
            return Err(error);
        }
    }
    Ok(AttemptOutcome::Resolved(resolution))
}

pub(super) fn observation_deadline(request: &LocatorResolveRequest) -> crate::Deadline {
    if request.materialization != super::LocatorMaterialization::SelectedMatches {
        return request.deadline;
    }
    let remaining = request.deadline.remaining();
    let reserve = (remaining / 2).min(Duration::from_secs(1));
    request.deadline.capped(remaining.saturating_sub(reserve))
}

#[cfg(test)]
mod budget_tests {
    use super::*;

    #[test]
    fn selected_ref_hydration_has_budget_without_extending_the_operation() {
        let request = LocatorResolveRequest {
            selection: super::super::LocatorSelection::First,
            deadline: crate::Deadline::after(60_000).unwrap(),
            max_raw_depth: 50,
            surface: None,
            materialization: super::super::LocatorMaterialization::SelectedMatches,
        };
        let observation = observation_deadline(&request);
        assert!(observation.was_capped());
        assert!(!request.deadline.was_capped());
        assert_eq!(observation.timeout_ms(), request.deadline.timeout_ms());
        let count_request = LocatorResolveRequest {
            materialization: super::super::LocatorMaterialization::None,
            ..request
        };
        assert_eq!(observation_deadline(&count_request), request.deadline);
    }
}
