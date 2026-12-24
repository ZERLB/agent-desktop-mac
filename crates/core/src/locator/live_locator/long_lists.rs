//! Searches a window whose lists are too long to read whole in time.
//!
//! A native list publishes every row it holds, and a search reads all of them
//! to prove its answer. A thousand rows can take longer than the timeout, and
//! an application that rebuilds its list every few seconds may never give a
//! whole read, however long the timeout is. The rows on screen take a fraction
//! of a second. The search reads those first, goes on to every row it has time
//! for, and answers with what it found and how much it did not search.

use super::{
    AttemptRead, LocatorResolution, LocatorResolveRequest, LocatorSelection, ObservationRequest,
    ObservationRoot, ObservedObservation, ObservedTree,
    hydrate::retryable_error,
    resolve::{observation_deadline, resolve_query_from},
};
use crate::{
    AppError, ErrorCode, adapter::PlatformAdapter, locator::LocatorQuery, wait::deadline::now,
};
use std::time::Duration;

/// How much longer an application takes over a row off screen, which it often
/// has to build first, than over one it already draws. It is three times in
/// Activity Monitor and up to seven in Finder.
const OFF_SCREEN_COST: f64 = 4.0;

/// Times a search starts over because its match moved to another row before it
/// could be returned, as in a process table that sorts itself again and again.
const ROUNDS: usize = 3;

/// Which rows of a long list one pass of a search reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rows {
    /// Those on screen, however many there are off it.
    OnScreen,
    /// As many as there is time for. Reading all of them should take about
    /// `whole_read`.
    InTime { whole_read: Duration },
    /// Every one of them, or there is no answer.
    All,
}

/// What a search can do with an attempt that did not read the whole window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PartialAnswer {
    usable: bool,
    lacks_only_rows: bool,
}

impl Rows {
    pub(crate) fn only_on_screen(self) -> bool {
        self == Self::OnScreen
    }

    /// Whether an answer may leave rows unread, as long as it counts them.
    pub(super) fn may_stay_unread(self) -> bool {
        self != Self::All
    }

    /// Whether an attempt that stops at a change leaves time for a whole one.
    pub(super) fn can_be_read_again(self, remaining: Duration) -> bool {
        match self {
            Self::InTime { whole_read } => remaining >= whole_read.saturating_mul(2),
            Self::OnScreen | Self::All => true,
        }
    }

    pub(super) fn partial_answer(self, resolution: &LocatorResolution) -> PartialAnswer {
        let meta = &resolution.meta;
        let counted = self.may_stay_unread() && resolution.read_well();
        PartialAnswer {
            usable: counted
                && (meta.found_with_a_counted_gap()
                    || (self.only_on_screen() && meta.rows_not_searched > 0)),
            lacks_only_rows: counted
                && meta.rows_not_searched > 0
                && meta.changed_while_reading == 0,
        }
    }
}

impl PartialAnswer {
    /// Whether it says something: a match, or rows left for the next pass.
    pub(super) fn is_usable(self) -> bool {
        self.usable
    }

    /// Whether another attempt would come out the same. This one lacks only
    /// rows there was no time for, or it already read on through the changes.
    pub(super) fn ends_the_search(self, stopped_at_changes: bool) -> bool {
        self.lacks_only_rows || (self.usable && !stopped_at_changes)
    }
}

/// Resolves `query` like `resolve_query` over the rows of one pass.
pub(crate) fn resolve_query_over(
    adapter: &dyn PlatformAdapter,
    query: &LocatorQuery,
    root: ObservationRoot<'_>,
    request: &LocatorResolveRequest,
    rows: Rows,
) -> Result<LocatorResolution, AppError> {
    resolve_query_from(adapter, query, request, rows, |attempt| {
        let observation = search_request(query, request, root, (rows, attempt));
        crate::tree::renderer_accessibility::observe_tree(
            adapter,
            root,
            &observation.validate()?,
            None,
        )
        .map(ObservedObservation::whole)
    })
}

/// The read of `root` that one attempt of a pass over `rows` takes.
pub(crate) fn search_request(
    query: &LocatorQuery,
    request: &LocatorResolveRequest,
    root: ObservationRoot<'_>,
    (rows, attempt): (Rows, AttemptRead),
) -> ObservationRequest {
    let mut observation =
        ObservationRequest::locator_for_root(query, request, root, attempt.deadline);
    if attempt.names {
        observation = observation.with_positional_name_evidence();
    }
    observation.observation_mode.visible_rows = rows.only_on_screen();
    observation.observation_mode.stop_on_change = attempt.stop_on_change;
    observation
}

/// Runs a search over the rows on screen and then, unless that settles it,
/// over every row there is time for. `meta.rows_not_searched` of the answer
/// counts the rows that stayed unread and could change it.
///
/// A match on screen stands when the search beyond it runs out of time or loses
/// its element, because the application moves the rows while they are read.
///
/// A count, a last match and an n-th match say something about every row, so
/// they go straight to all of them.
pub(crate) fn resolve_by_rows(
    request: &LocatorResolveRequest,
    mut resolve: impl FnMut(Rows) -> Result<LocatorResolution, AppError>,
) -> Result<LocatorResolution, AppError> {
    if !matches!(
        request.selection,
        LocatorSelection::First | LocatorSelection::Limit(_) | LocatorSelection::All { .. }
    ) {
        return resolve(Rows::All);
    }
    let mut rounds = ROUNDS;
    loop {
        let started = now();
        let on_screen = resolve(Rows::OnScreen)?;
        let whole_read = time_for_every_row(&on_screen, now().saturating_duration_since(started));
        let found = on_screen.meta.total_matches > 0;
        if on_screen.meta.rows_not_searched == 0
            || (found && whole_read >= observation_deadline(request).remaining())
        {
            return Ok(on_screen);
        }
        match resolve(Rows::InTime { whole_read }) {
            Ok(further) if !found || says_more(&further, &on_screen) => return Ok(further),
            Ok(_) => return Ok(on_screen),
            Err(AppError::Adapter(error)) if found && retryable_error(&error) => {
                return Ok(on_screen);
            }
            Err(error) => {
                rounds -= 1;
                let moved = error.code() == ErrorCode::StaleRef.as_str();
                let round_took = now().saturating_duration_since(started);
                if !moved || rounds == 0 || observation_deadline(request).remaining() < round_took {
                    return Err(error);
                }
            }
        }
    }
}

/// Whether reading further was worth it to a search that had already found
/// something: it proved its answer, or it found more.
fn says_more(further: &LocatorResolution, on_screen: &LocatorResolution) -> bool {
    further.meta.selection_complete || further.meta.total_matches > on_screen.meta.total_matches
}

/// How long the whole window should take, from the rows on screen and the time
/// they took.
fn time_for_every_row(on_screen: &LocatorResolution, spent: Duration) -> Duration {
    let read = on_screen.stats.traversal.limits.rows_read.max(1) as f64;
    let rest = on_screen.meta.rows_not_searched as f64;
    spent + spent.mul_f64(rest / read * OFF_SCREEN_COST)
}

/// The rows that stayed unread ahead of the element at `before`, or in the
/// whole tree when no element settles the search. A list says how many rows it
/// holds, and each one that was read keeps its place among them.
pub(super) fn unread_rows(tree: &ObservedTree, before: Option<usize>) -> u64 {
    let target = before.and_then(|index| tree.nodes.get(index));
    tree.nodes
        .iter()
        .take(before.unwrap_or(tree.nodes.len()))
        .filter_map(|list| {
            let holds = list.children_count? as usize;
            let read = list.children.len();
            let depth = list.path.len();
            let place = target
                .filter(|target| target.path.starts_with(&list.path))
                .and_then(|target| target.path.get(depth).copied());
            Some(match place {
                None => holds.saturating_sub(read),
                Some(place) => {
                    let read_before = list
                        .children
                        .iter()
                        .filter_map(|child| tree.nodes.get(*child as usize)?.path.get(depth))
                        .filter(|sibling| **sibling < place)
                        .count();
                    place.saturating_sub(read_before)
                }
            } as u64)
        })
        .sum()
}

#[cfg(test)]
#[path = "long_lists_tests.rs"]
mod tests;
