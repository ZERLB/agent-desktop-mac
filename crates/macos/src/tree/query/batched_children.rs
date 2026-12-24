//! The children an element's attribute batch already carried. Asked for on
//! their own they cost a count, one copy per page and a second count to prove
//! the list did not move in between. An array that arrives whole, with the
//! attributes, is one answer from one moment and needs none of that.

use super::{
    child_page::is_absent_for_read, child_read::ChildRead, child_read_budget::ChildReadBudget,
    child_read_status::ChildReadStatus, child_source::CANONICAL_CHILDREN,
};
use crate::tree::{AXElement, properties::ax_value, properties::node_attribute_decode::slot_error};
use core_foundation::{
    array::CFArray,
    base::{CFType, TCFType},
};

#[derive(Default)]
pub(crate) enum BatchedChildren {
    /// The batch did not ask for them, or its answer settles nothing.
    #[default]
    NotRead,
    Refused(i32),
    Listed(Vec<AXElement>),
}

impl BatchedChildren {
    pub(crate) fn decode(item: &CFType) -> Self {
        if let Some(error) = slot_error(item) {
            return Self::Refused(error);
        }
        let Some(array) = item.downcast::<CFArray>() else {
            return Self::NotRead;
        };
        let elements = array
            .iter()
            .filter_map(|entry| {
                ax_value::retained_ax_element(&unsafe { CFType::wrap_under_get_rule(*entry) })
            })
            .collect::<Vec<_>>();
        if elements.len() == array.len() as usize {
            Self::Listed(elements)
        } else {
            Self::NotRead
        }
    }

    /// The read these children amount to for an element of `role`, or `None`
    /// when the element still has to be asked for them.
    pub(super) fn as_read(&self, role: Option<&str>, budget: ChildReadBudget) -> Option<ChildRead> {
        match self {
            Self::NotRead => None,
            Self::Refused(error) => is_absent_for_read(CANONICAL_CHILDREN, role, *error)
                .then(|| ChildRead::unavailable(ChildReadStatus::default())),
            Self::Listed(elements) => Some(ChildRead {
                total_count: elements.len(),
                elements: elements.iter().take(budget.max_elements).cloned().collect(),
                ..ChildRead::empty(true)
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::child_source_availability::ChildSourceAvailability;
    use super::*;
    use accessibility_sys::{
        AXUIElementCreateSystemWide, AXValueCreate, kAXErrorAttributeUnsupported,
        kAXErrorCannotComplete, kAXErrorFailure, kAXErrorInvalidUIElement, kAXErrorNoValue,
        kAXValueTypeAXError,
    };
    use core_foundation::string::CFString;

    fn element() -> CFType {
        unsafe { CFType::wrap_under_create_rule(AXUIElementCreateSystemWide() as _) }
    }

    fn array(items: &[CFType]) -> CFType {
        CFArray::from_CFTypes(items).as_CFType()
    }

    fn error_slot(error: i32) -> CFType {
        let value = unsafe { AXValueCreate(kAXValueTypeAXError, (&error as *const i32).cast()) };
        unsafe { CFType::wrap_under_create_rule(value as _) }
    }

    fn read(item: &CFType, role: &str, max_elements: usize) -> Option<ChildRead> {
        BatchedChildren::decode(item).as_read(Some(role), max_elements.into())
    }

    #[test]
    fn a_listed_array_is_a_whole_read_of_the_children() {
        let read = read(&array(&[element(), element()]), "AXRow", 128).unwrap();

        assert_eq!((read.elements.len(), read.total_count), (2, 2));
        assert!(read.complete && read.prefix_certain && !read.truncated());
        assert_eq!(read.source_availability, ChildSourceAvailability::Available);
        assert_eq!(read.status.attempts, 0);
    }

    #[test]
    fn an_empty_array_proves_there_are_no_children() {
        let read = read(&array(&[]), "AXCell", 128).unwrap();

        assert!(read.elements.is_empty() && read.complete);
        assert_eq!(read.source_availability, ChildSourceAvailability::Available);
    }

    #[test]
    fn a_budget_keeps_the_real_count_beside_the_children_it_admits() {
        let read = read(&array(&[element(), element(), element()]), "AXCell", 1).unwrap();

        assert_eq!((read.elements.len(), read.total_count), (1, 3));
        assert!(read.complete && read.truncated());
    }

    #[test]
    fn an_absent_attribute_leaves_the_other_sources_to_answer() {
        for (role, error) in [
            ("AXGroup", kAXErrorAttributeUnsupported),
            ("AXGroup", kAXErrorNoValue),
            ("AXStaticText", kAXErrorFailure),
        ] {
            let read = read(&error_slot(error), role, 128).unwrap();

            assert!(read.complete && read.elements.is_empty());
            assert_eq!(
                read.source_availability,
                ChildSourceAvailability::Unavailable
            );
        }
    }

    #[test]
    fn an_answer_that_settles_nothing_sends_the_read_back_to_the_element() {
        for (role, item) in [
            ("AXGroup", error_slot(kAXErrorFailure)),
            ("AXGroup", error_slot(kAXErrorCannotComplete)),
            ("AXRow", error_slot(kAXErrorInvalidUIElement)),
            ("AXRow", CFString::new("not children").as_CFType()),
            ("AXRow", array(&[element(), CFString::new("x").as_CFType()])),
        ] {
            assert!(read(&item, role, 128).is_none());
        }
        assert!(
            BatchedChildren::NotRead
                .as_read(Some("AXRow"), 128.into())
                .is_none()
        );
    }
}
