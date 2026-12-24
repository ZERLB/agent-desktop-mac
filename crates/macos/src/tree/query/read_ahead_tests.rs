use super::*;
use crate::tree::properties::node_attribute_status::NodeAttributeStatus;

fn ahead() -> ReadAhead {
    ReadAhead::for_walk(EvidenceRequirements::snapshot(), false).unwrap()
}

fn failed_read() -> NodeAttributeRead {
    NodeAttributeRead::failed(accessibility_sys::kAXErrorCannotComplete, 22, false, 1)
}

#[test]
fn a_read_made_ahead_answers_the_walk_once() {
    let mut ahead = ahead();
    let element = AXElement(std::ptr::null_mut());
    let whole = NodeAttributeRead {
        status: NodeAttributeStatus::default(),
        ..failed_read()
    };

    ahead.keep(&element, whole);

    assert!(ahead.take(&element).is_some());
    assert!(ahead.take(&element).is_none());
}

#[test]
fn a_read_that_missed_something_is_left_for_the_walk_to_make() {
    let mut ahead = ahead();
    let element = AXElement(std::ptr::null_mut());

    ahead.keep(&element, failed_read());

    assert!(ahead.take(&element).is_none());
}

#[test]
fn a_walk_that_names_nothing_below_its_root_reads_nothing_ahead() {
    let nameless = EvidenceRequirements {
        name: false,
        ..EvidenceRequirements::snapshot()
    };

    assert!(ReadAhead::for_walk(nameless, false).is_none());
    assert!(ahead().arrays.children);
}
