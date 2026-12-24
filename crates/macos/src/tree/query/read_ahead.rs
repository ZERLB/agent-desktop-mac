//! Naming a row takes the text of its cells, and the walk reaches those same
//! cells a moment later. Each of them is read once, with everything the walk
//! is going to ask of it, and the answer waits here until the walk arrives.

use crate::tree::{
    AXElement,
    properties::{node_attribute_names::BatchArrays, node_attribute_read::NodeAttributeRead},
};
use agent_desktop_core::EvidenceRequirements;
use rustc_hash::FxHashMap;

/// Reads made before the walk reached their element. Each is held with the
/// element itself, so the address that finds it cannot come to mean another.
pub(crate) struct ReadAhead {
    pub(crate) requirements: EvidenceRequirements,
    pub(crate) arrays: BatchArrays,
    kept: FxHashMap<usize, (AXElement, NodeAttributeRead)>,
}

impl ReadAhead {
    /// For a walk that asks `descendants` of every element below its root. A
    /// walk that names nothing below the root would ask again for all that a
    /// label reads, so there is nothing to keep for it.
    pub(crate) fn for_walk(descendants: EvidenceRequirements, relations: bool) -> Option<Self> {
        descendants.name.then(|| Self {
            requirements: descendants,
            arrays: BatchArrays {
                relations,
                children: true,
            },
            kept: FxHashMap::default(),
        })
    }

    /// Leaves `read` for the walk to find. One that missed anything is let go,
    /// because the walk may do better a moment later.
    pub(crate) fn keep(&mut self, element: &AXElement, read: NodeAttributeRead) {
        if read.is_whole() {
            self.kept
                .insert(element.0 as usize, (element.clone(), read));
        }
    }

    pub(crate) fn take(&mut self, element: &AXElement) -> Option<NodeAttributeRead> {
        self.kept
            .remove(&(element.0 as usize))
            .map(|(_, read)| read)
    }
}

#[cfg(test)]
#[path = "read_ahead_tests.rs"]
mod tests;
