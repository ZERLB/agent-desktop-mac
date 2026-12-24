use crate::tree::AXElement;
use crate::tree::properties::{
    node_attribute_names::{BatchArrays, ValueReadMode},
    node_attribute_read::NodeAttributeRead,
    node_attribute_status::{ROLE, SUBROLE, TITLE, VALUE},
};
use crate::tree::query::node_read::record_attribute_read;
use agent_desktop_core::{Deadline, EvidenceRequirements};

pub(crate) const MAX_LABEL_ELEMENTS: usize = 5;

pub(crate) struct NameEvidenceSinks<'a> {
    pub(crate) stats: &'a mut agent_desktop_core::LocatorStats,
    pub(crate) usage: &'a mut crate::tree::observation_usage::ObservationUsage,
    /// Where to leave what is read of a child, when the walk is about to visit
    /// that child too.
    pub(crate) ahead: Option<&'a mut crate::tree::query::read_ahead::ReadAhead>,
}

pub(crate) fn complete_name_evidence_with_deadline(
    attrs: &crate::tree::NodeAttrs,
    role: &str,
    children: &[AXElement],
    deadline: Deadline,
    mut sinks: NameEvidenceSinks<'_>,
) -> Result<(agent_desktop_core::NameEvidence, bool), agent_desktop_core::AdapterError> {
    let mut evidence = attrs.name_evidence.clone();
    if !should_read_child_label(role, &evidence) {
        return Ok((evidence, true));
    }
    let (label, complete) = label_from_children(children, deadline, &mut sinks)?;
    evidence.child_label = label;
    Ok((evidence, complete))
}

pub(crate) fn should_read_child_label(
    role: &str,
    evidence: &agent_desktop_core::NameEvidence,
) -> bool {
    names_from_child_content(role) && !has_name_without_child_content(evidence)
}

fn names_from_child_content(role: &str) -> bool {
    agent_desktop_core::tree::roles::INTERACTIVE_ROLES.contains(&role) || role == "row"
}

fn has_name_without_child_content(evidence: &agent_desktop_core::NameEvidence) -> bool {
    [
        evidence.explicit_label.as_deref(),
        evidence.labelled_by_text.as_deref(),
        evidence.native_title.as_deref(),
        evidence.static_value.as_deref(),
        evidence.description.as_deref(),
    ]
    .into_iter()
    .any(|value| value.is_some_and(|value| !value.trim().is_empty()))
}

fn label_from_children(
    children: &[AXElement],
    deadline: Deadline,
    sinks: &mut NameEvidenceSinks<'_>,
) -> Result<(Option<String>, bool), agent_desktop_core::AdapterError> {
    let mut labels = Vec::new();
    note_label_limit(children.len(), sinks.stats);
    let capped = children.len() > MAX_LABEL_ELEMENTS;
    let mut reads_complete = true;
    for child in children.iter().take(MAX_LABEL_ELEMENTS) {
        let read = sinks.read(child, deadline)?;
        reads_complete &= !read.status.field_unknown(ROLE);
        match read.attrs.role.as_deref() {
            Some("AXStaticText") => {
                reads_complete &= push_static_text(&mut labels, &read);
                sinks.keep(child, read);
            }
            Some("AXCell") | Some("AXGroup") => {
                reads_complete &= !read.status.field_unknown(TITLE);
                labels.extend(read.attrs.name_evidence.native_title.clone());
                let grandchildren = crate::tree::query::child_read::read_children(
                    child,
                    read.attrs.role.as_deref(),
                    crate::tree::query::child_read_budget::ChildReadBudget::inferred(
                        MAX_LABEL_ELEMENTS,
                    ),
                    &read.children,
                    deadline,
                );
                sinks.keep(child, read);
                record_child_read(&grandchildren, sinks.stats)?;
                reads_complete &= grandchildren.complete
                    && !grandchildren.truncated()
                    && !grandchildren.status.invalid_element;
                for grandchild in grandchildren.elements {
                    let read = sinks.read(&grandchild, deadline)?;
                    reads_complete &= !read.status.field_unknown(ROLE);
                    if read.attrs.role.as_deref() == Some("AXStaticText") {
                        reads_complete &= push_static_text(&mut labels, &read);
                    }
                    sinks.keep(&grandchild, read);
                }
            }
            _ => sinks.keep(child, read),
        }
    }
    let (label, join_complete) = join_unique_labels(labels, sinks.usage);
    let complete =
        label_read_completeness(reads_complete && join_complete, capped, label.is_some());
    Ok((label, complete))
}

fn label_read_completeness(reads_complete: bool, capped: bool, label_found: bool) -> bool {
    reads_complete && (!capped || !label_found)
}

impl NameEvidenceSinks<'_> {
    /// Reads one element for the text it lends to a name. An element the walk
    /// is about to visit is asked for all the walk wants, so that it is asked
    /// only once.
    fn read(
        &mut self,
        element: &AXElement,
        deadline: Deadline,
    ) -> Result<NodeAttributeRead, agent_desktop_core::AdapterError> {
        self.stats.semantic_reads.child_label_reads += 1;
        let (requirements, arrays) = match self.ahead.as_deref() {
            Some(ahead) => (ahead.requirements, ahead.arrays),
            None => (
                EvidenceRequirements {
                    role: true,
                    name: true,
                    ..EvidenceRequirements::default()
                },
                BatchArrays {
                    relations: false,
                    children: true,
                },
            ),
        };
        let read = crate::tree::properties::element::fetch_node_attrs_with_status_for(
            element,
            requirements,
            ValueReadMode::RoleFiltered,
            arrays,
            deadline,
            self.usage,
        );
        record_attribute_read(self.stats, &read)?;
        Ok(read)
    }

    fn keep(&mut self, element: &AXElement, read: NodeAttributeRead) {
        if let Some(ahead) = self.ahead.as_deref_mut() {
            ahead.keep(element, read);
        }
    }
}

/// Adds the text an `AXStaticText` shows, or its title when it has no value.
/// Returns whether everything that decides the text could be read. A secure
/// field never lends its text.
fn push_static_text(labels: &mut Vec<String>, read: &NodeAttributeRead) -> bool {
    let known = |slot| !read.status.field_unknown(slot);
    if read.attrs.subrole.as_deref() == Some("AXSecureTextField") {
        return known(SUBROLE);
    }
    let mut complete = known(SUBROLE) && known(VALUE);
    let mut text = read.attrs.value.clone();
    if text.is_none() && complete {
        text = read.attrs.name_evidence.native_title.clone();
        complete &= known(TITLE);
    }
    labels.extend(text);
    complete
}

fn record_child_read(
    read: &crate::tree::query::child_read::ChildRead,
    stats: &mut agent_desktop_core::LocatorStats,
) -> Result<(), agent_desktop_core::AdapterError> {
    stats.reads.counts.child_reads += read.status.attempts;
    stats.reads.health.cannot_complete += read.status.health.cannot_complete;
    stats.reads.health.native_read_failures += read.status.health.native_read_failures;
    stats.reads.health.deadline_exhausted += read.status.health.deadline_exhausted;
    stats.traversal.limits.child_count_changes += u64::from(read.status.count_changed);
    stats.traversal.limits.child_label_hits += u64::from(read.truncated());
    stats.traversal.limits.child_hits += u64::from(read.status.cursor_stalled);
    if read.status.api_disabled {
        return Err(crate::tree::query::read_error::semantic_read(
            accessibility_sys::kAXErrorAPIDisabled,
            "child_label.children",
        ));
    }
    Ok(())
}

fn note_label_limit(child_count: usize, stats: &mut agent_desktop_core::LocatorStats) {
    stats.traversal.limits.child_label_hits += u64::from(child_count > MAX_LABEL_ELEMENTS);
}

fn join_unique_labels(
    labels: impl IntoIterator<Item = String>,
    usage: &mut crate::tree::observation_usage::ObservationUsage,
) -> (Option<String>, bool) {
    let mut joined = String::new();
    let mut seen = Vec::new();
    let capacity = usage.string_capacity();
    let mut complete = true;
    for label in labels {
        let normalized = label.split_whitespace().collect::<Vec<_>>().join(" ");
        if normalized.is_empty() || seen.iter().any(|value| value == &normalized) {
            continue;
        }
        let separator = usize::from(!joined.is_empty());
        let remaining = capacity.saturating_sub(joined.len().saturating_add(separator));
        if remaining == 0 {
            complete = false;
            break;
        }
        if separator == 1 {
            joined.push(' ');
        }
        let mut end = remaining.min(normalized.len());
        while !normalized.is_char_boundary(end) {
            end = end.saturating_sub(1);
        }
        joined.push_str(&normalized[..end]);
        complete &= end == normalized.len();
        seen.push(normalized);
        if !complete {
            break;
        }
    }
    usage.claim_text(joined.len());
    ((!joined.is_empty()).then_some(joined), complete)
}

#[cfg(test)]
#[path = "child_labels_tests.rs"]
mod tests;
