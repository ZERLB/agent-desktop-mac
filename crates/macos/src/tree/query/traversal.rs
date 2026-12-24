use super::{
    arena::TraversalArena,
    child_read::ChildRead,
    node_read::{NodeRead, read_node},
    read_ahead::ReadAhead,
};
use crate::tree::AXElement;
use agent_desktop_core::{
    AdapterError, Deadline, ErrorCode, ObservationRequest, ObservationSource, ObservedSubtree,
    ObservedTree,
};
use serde_json::json;
use std::time::Duration;

pub(crate) struct LocatorTraversal {
    request: ObservationRequest,
    context: crate::tree::TreeBuildContext,
    deadline: Deadline,
    arena: TraversalArena,
    usage: crate::tree::observation_usage::ObservationUsage,
    early_stop: agent_desktop_core::EarlyStopProgress,
    parent: Parent,
    ahead: Option<ReadAhead>,
}

/// What is known of the element about to be visited from the one that holds
/// it. A root has no parent, and nothing is assumed about it.
#[derive(Clone, Copy, Default)]
struct Parent {
    tab_list: bool,
    batches_children: bool,
}

impl Parent {
    /// A scroll area is where an application puts the lists that can run to
    /// any length, and the text whose children take laying it all out. What it
    /// holds is asked for its children apart, once its role is known; anything
    /// else has them brought along with its attributes.
    fn of(read: &NodeRead) -> Self {
        Self {
            tab_list: read
                .evidence
                .role
                .known()
                .is_some_and(|role| role == "tablist"),
            batches_children: read.attrs.role.as_deref() != Some("AXScrollArea"),
        }
    }
}

impl LocatorTraversal {
    pub(crate) fn new(
        request: &ObservationRequest,
        context: crate::tree::TreeBuildContext,
        deadline: Deadline,
    ) -> Self {
        Self {
            request: request.clone(),
            context,
            deadline,
            arena: TraversalArena::new(request),
            usage: crate::tree::observation_usage::ObservationUsage::new(request.budget),
            early_stop: agent_desktop_core::EarlyStopProgress::default(),
            parent: Parent::default(),
            ahead: ReadAhead::for_walk(
                request.descendant_evidence(),
                request.observation_mode.relations != agent_desktop_core::RelationReadPolicy::None,
            ),
        }
    }

    pub(crate) fn build(
        mut self,
        root: AXElement,
        source: ObservationSource,
    ) -> Result<(ObservedTree, bool, bool, agent_desktop_core::LocatorStats), AdapterError> {
        let _processes = crate::tree::resolve::retained::ObservedProcesses::open();
        self.arena.add_handles(1);
        let root = self.visit(root, 0, 0)?;
        let complete = self.arena.structurally_complete;
        let renderer_ready = self.arena.stats.activation.ready;
        let native_content = self.arena.native_content_observed;
        let stats = self.arena.finish()?;
        let root = root.ok_or_else(|| {
            let code = if stats.reads.health.deadline_exhausted > 0 {
                ErrorCode::Timeout
            } else {
                ErrorCode::AppUnresponsive
            };
            AdapterError::new(
                code,
                "Accessibility observation ended before reading its root",
            )
            .with_details(json!({
                "kind": "observation_root_incomplete",
                "complete": false,
                "query_stats": stats,
            }))
        })?;
        let tree = ObservedTree::from_roots(vec![root], source, stats.clone(), complete)?;
        Ok((tree, renderer_ready, native_content, stats))
    }

    fn visit(
        &mut self,
        element: AXElement,
        logical_depth: u8,
        raw_depth: u8,
    ) -> Result<Option<ObservedSubtree>, AdapterError> {
        let parent = std::mem::take(&mut self.parent);
        let Some(_) = self.remaining_budget() else {
            self.note_deadline_exhausted();
            self.arena.drop_handles(1);
            return Ok(None);
        };
        let pointer = element.0 as usize;
        if !self.arena.ancestors.insert(pointer) {
            self.arena.stats.traversal.cycles_skipped += 1;
            self.arena.drop_handles(1);
            return Ok(None);
        }
        if !self.usage.claim_node() {
            self.arena.stats.traversal.limits.node_hits += 1;
            self.arena.mark_incomplete();
            self.arena.ancestors.remove(&pointer);
            self.arena.drop_handles(1);
            return Ok(None);
        }
        self.note_visit(logical_depth, raw_depth);
        let requirements = self.request.evidence_for_raw_depth(raw_depth);
        let boundary_elements = boundary_label_elements(&self.request, raw_depth);
        let child_plan = super::child_read_plan::ChildReadPlan::boundary_aware(
            self.usage.child_capacity(),
            boundary_elements,
            logical_depth,
            self.request.max_logical_depth,
        )
        .with_visible_rows(self.request.observation_mode.visible_rows)
        .with_batched_children(parent.batches_children);
        let include_relations = self.arena.reads_relations();
        let read = read_node(
            &element,
            super::node_read_context::NodeReadContext {
                tree: &self.context,
                stats: &mut self.arena.stats,
                usage: &mut self.usage,
                requirements,
                value_mode:
                    crate::tree::properties::node_attribute_names::ValueReadMode::RoleFiltered,
                deadline: self.deadline,
                child_plan,
                include_relations,
                ahead: self.ahead.as_mut(),
            },
        )?;
        let role = read.evidence.role.known().map(String::as_str);
        self.arena.native_content_observed |= role.is_some_and(|role| {
            crate::tree::renderer_evidence::proves_native_content(role, parent.tab_list)
        });
        if role == Some("webarea") {
            self.arena.stats.activation.ready = true;
        }
        if read.invalid_element {
            self.arena.ancestors.remove(&pointer);
            self.arena.drop_handles(1);
            if raw_depth == 0 {
                return Err(AdapterError::new(
                    ErrorCode::StaleRef,
                    "Live locator root is no longer a valid accessibility element",
                )
                .with_suggestion("Refresh the source snapshot and retry the locator")
                .with_details(json!({ "kind": "locator_root_invalid", "ax_error": accessibility_sys::kAXErrorInvalidUIElement, "complete": false })));
            }
            self.arena.stats.traversal.limits.child_count_changes += 1;
            self.arena.mark_changed();
            return Ok(None);
        }
        if read.child_read.status.count_changed {
            self.arena.mark_changed();
        }
        self.note_match(&read.evidence);
        let child_logical_depth = logical_depth + u8::from(!read.web_wrapper);
        if read.web_wrapper {
            self.arena.stats.traversal.web_wrapper_nodes += 1;
        }
        self.usage
            .note_child_demand(read.child_read.total_count, &mut self.arena.stats);
        let loaded_child_count = read.child_read.elements.len();
        let long_list =
            super::visible_rows::is_long_list(read.attrs.role.as_deref(), loaded_child_count);
        self.arena.add_handles(loaded_child_count);
        let at_requested_boundary = child_logical_depth > self.request.max_logical_depth;
        let relations = self.arena.observe_relations(&element, &read);
        let (children, children_count, subtree_complete) = if self.early_stop.stopped() {
            self.arena.drop_handles(loaded_child_count);
            (Vec::new(), None, false)
        } else if at_requested_boundary {
            self.arena.drop_handles(loaded_child_count);
            (
                Vec::new(),
                u32::try_from(read.child_read.total_count)
                    .ok()
                    .filter(|count| *count > 0),
                read.child_read.complete,
            )
        } else {
            let children_count = published_child_count(&read.child_read);
            self.usage.claim_edges(loaded_child_count);
            let original_viewport = self.context.window_bounds;
            self.context.window_bounds = crate::tree::element_bounds::clipped_viewport(
                original_viewport,
                read.attrs.role.as_deref().unwrap_or(""),
                read.attrs.subrole.as_deref(),
                crate::tree::scroll_clip::clip_bounds(
                    read.attrs.role.as_deref().unwrap_or(""),
                    read.attrs.bounds,
                    read.attrs.bars.horizontal,
                    read.attrs.bars.vertical,
                ),
            );
            self.parent = Parent::of(&read);
            let result = self.visit_children(read.child_read, (child_logical_depth, raw_depth));
            self.context.window_bounds = original_viewport;
            let (children, complete) = result?;
            let holds = if long_list && !complete && children_count.is_none() {
                self.note_unread_rows(children.len(), loaded_child_count)
            } else {
                children_count
            };
            (children, holds, complete)
        };
        self.arena.ancestors.remove(&pointer);
        self.arena.drop_handles(1);
        if !subtree_complete {
            self.arena.mark_incomplete();
        }
        Ok(Some(
            ObservedSubtree::new(read.evidence, children, subtree_complete, children_count)
                .with_wrapper(read.web_wrapper)
                .with_relations(relations),
        ))
    }

    fn visit_children(
        &mut self,
        read: ChildRead,
        depths: (u8, u8),
    ) -> Result<(Vec<ObservedSubtree>, bool), AdapterError> {
        let mut complete = read.complete && !read.truncated();
        if !complete {
            self.arena.mark_incomplete();
        }
        if depths.1 >= self.request.max_raw_depth && !read.elements.is_empty() {
            self.arena.stats.traversal.limits.depth_hits += 1;
            self.arena.drop_handles(read.elements.len());
            self.arena.mark_incomplete();
            return Ok((Vec::new(), false));
        }
        let total = read.elements.len();
        let parent = self.parent;
        let source_indices = read.source_indices;
        let skips_rows = read.status.rows_unread > 0;
        let mut children = Vec::new();
        let mut predecessors_complete = read.prefix_certain;
        for (child_index, child) in read.elements.into_iter().enumerate() {
            if self.early_stop.stopped() || self.stops_at_a_change() {
                self.arena.drop_handles(total.saturating_sub(child_index));
                complete = false;
                break;
            }
            if self.remaining_budget().is_none() {
                self.note_deadline_exhausted();
                self.arena.drop_handles(total.saturating_sub(child_index));
                complete = false;
                break;
            }
            self.parent = parent;
            let source_index = source_indices.index_of(child_index);
            predecessors_complete &= !skips_rows || source_index == child_index;
            match self.visit(child, depths.0, depths.1.saturating_add(1))? {
                Some(subtree) => {
                    complete &= subtree.is_complete();
                    let edge_complete = retained_edge_certainty(&mut predecessors_complete, true);
                    children.push(
                        subtree
                            .with_source_child_index(source_index)
                            .with_predecessors_complete(edge_complete),
                    );
                }
                None => {
                    complete = false;
                    retained_edge_certainty(&mut predecessors_complete, false);
                }
            }
        }
        if !complete {
            self.arena.mark_incomplete();
        }
        Ok((children, complete))
    }

    fn remaining_budget(&self) -> Option<Duration> {
        Some(
            self.deadline
                .remaining()
                .min(crate::tree::properties::ax_ipc::MAX_IPC_SLICE),
        )
        .filter(|remaining| !remaining.is_zero())
    }

    fn note_match(&mut self, evidence: &agent_desktop_core::LocatorEvidence) {
        self.early_stop
            .note(self.request.early_stop.as_ref(), evidence);
    }

    fn note_deadline_exhausted(&mut self) {
        self.arena.stats.reads.health.deadline_exhausted += 1;
        self.arena.mark_incomplete();
    }

    /// A walk its caller repeats when the application changes the window gains
    /// nothing from going on after a change.
    fn stops_at_a_change(&self) -> bool {
        self.arena.changed && self.request.observation_mode.stop_on_change
    }

    /// A long list that was cut short says how many rows it holds, so the ones
    /// left unread can be told from rows that are not there. A list left at the
    /// match that settles the search has none to count.
    fn note_unread_rows(&mut self, visited: usize, listed: usize) -> Option<u32> {
        let unread = listed.checked_sub(visited).filter(|unread| *unread > 0)?;
        if self.remaining_budget().is_some() && !self.stops_at_a_change() {
            return None;
        }
        let limits = &mut self.arena.stats.traversal.limits;
        limits.rows_read += visited as u64;
        limits.rows_unread += unread as u64;
        u32::try_from(listed).ok()
    }

    fn note_visit(&mut self, logical_depth: u8, raw_depth: u8) {
        self.arena.stats.traversal.nodes_visited += 1;
        self.arena.stats.traversal.max_logical_depth = self
            .arena
            .stats
            .traversal
            .max_logical_depth
            .max(logical_depth);
        self.arena.stats.traversal.max_raw_depth =
            self.arena.stats.traversal.max_raw_depth.max(raw_depth);
    }
}

/// A read that stopped at its element budget knows the true total. A saturated
/// read with no count carries a one-past sentinel and is not `complete`, so it
/// publishes nothing.
fn published_child_count(read: &ChildRead) -> Option<u32> {
    (read.truncated() && read.complete)
        .then(|| u32::try_from(read.total_count).ok())
        .flatten()
}

fn retained_edge_certainty(prefix_certain: &mut bool, retained: bool) -> bool {
    let edge_certain = *prefix_certain;
    *prefix_certain &= retained;
    edge_certain
}

/// How many children a node at the depth boundary may load purely to compute
/// its own name from child content. A selected locator root hydrates this way
/// only at its own boundary; a skeleton observation clamps depth everywhere,
/// so every boundary node in the walk needs the same chance to name itself,
/// not only the root.
fn boundary_label_elements(request: &ObservationRequest, raw_depth: u8) -> usize {
    let hydrates_selected_root = raw_depth == 0 && request.hydrates_root_name_from_children();
    if hydrates_selected_root || request.observation_mode.skeleton {
        crate::tree::child_labels::MAX_LABEL_ELEMENTS
    } else {
        0
    }
}

#[cfg(test)]
#[path = "traversal_tests.rs"]
mod tests;
