use crate::tree::NodeAttrs;
use crate::tree::properties::node_attribute_status::NodeAttributeStatus;
use crate::tree::properties::node_identifiers::NodeIdentifiers;

pub(crate) struct NodeAttributeRead {
    pub(crate) attrs: NodeAttrs,
    pub(crate) identifiers: NodeIdentifiers,
    pub(crate) metrics: super::node_attribute_metrics::NodeAttributeMetrics,
    pub(crate) status: NodeAttributeStatus,
    #[cfg(target_os = "macos")]
    pub(crate) relations: super::relations::RawNodeRelations,
    pub(crate) children: crate::tree::query::batched_children::BatchedChildren,
}

impl NodeAttributeRead {
    /// A read whose batch failed as a whole, so every attribute is unknown.
    pub(crate) fn failed(
        error: i32,
        requested_count: u64,
        deadline_exhausted: bool,
        batch_reads: u64,
    ) -> Self {
        let mut status = NodeAttributeStatus::default();
        status.record_batch_error(error);
        Self {
            attrs: NodeAttrs::default(),
            identifiers: NodeIdentifiers::from_fields(
                agent_desktop_core::LocatorField::Unknown,
                agent_desktop_core::LocatorField::Unknown,
            ),
            metrics: super::node_attribute_metrics::NodeAttributeMetrics {
                batch_reads,
                requested_count,
                fallback_reads: 0,
                settable_reads: 0,
                deadline_exhausted,
            },
            status,
            #[cfg(target_os = "macos")]
            relations: super::relations::RawNodeRelations::default(),
            children: Default::default(),
        }
    }

    /// Whether every slot answered, so that asking the element again could only
    /// repeat what this read already holds.
    pub(crate) fn is_whole(&self) -> bool {
        !self.metrics.deadline_exhausted
            && !self.status.cannot_complete
            && !self.status.invalid_element
            && !self.status.api_disabled
            && self.status.native_read_failures == 0
            && self.status.text_truncations == 0
    }
}
