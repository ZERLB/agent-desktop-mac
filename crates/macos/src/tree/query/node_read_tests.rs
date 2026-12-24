use super::*;
use crate::tree::properties::{
    node_attribute_metrics::NodeAttributeMetrics, node_attribute_read::NodeAttributeRead,
    node_attribute_status::NodeAttributeStatus,
};

fn read_with(metrics: NodeAttributeMetrics, status: NodeAttributeStatus) -> NodeAttributeRead {
    NodeAttributeRead {
        metrics,
        status,
        ..NodeAttributeRead::failed(0, 0, false, 0)
    }
}

#[test]
fn a_boundary_that_stopped_where_the_plan_said_is_not_a_truncated_read() {
    use crate::tree::query::child_read_budget::ChildReadBudget;

    let mut capped = ChildRead::empty(true);
    capped.total_count = 9;
    capped
        .elements
        .push(crate::tree::AXElement(std::ptr::null_mut()));

    assert!(capped.truncated());
    assert!(
        !unplanned_truncation(
            &capped,
            ChildReadBudget {
                max_elements: 5,
                boundary: true
            }
        ),
        "a boundary loads a few children on purpose and reports its real count separately"
    );
    assert!(
        unplanned_truncation(
            &capped,
            ChildReadBudget {
                max_elements: 5,
                boundary: false
            }
        ),
        "a read that ran out of budget mid-list leaves the name genuinely uncertain"
    );
}

#[test]
fn attribute_stats_record_actual_batch_and_field_counts() {
    let mut stats = LocatorStats::default();
    let metrics = NodeAttributeMetrics {
        batch_reads: 1,
        requested_count: 22,
        ..Default::default()
    };

    record_attribute_read(
        &mut stats,
        &read_with(metrics, NodeAttributeStatus::default()),
    )
    .unwrap();

    assert_eq!(stats.reads.counts.attribute_batches, 1);
    assert_eq!(stats.reads.counts.attributes_requested, 22);
    assert_eq!(stats.reads.counts.fallback_reads, 0);
}

#[test]
fn cannot_complete_keeps_missing_fields_unknown() {
    let mut stats = LocatorStats::default();
    let metrics = NodeAttributeMetrics {
        batch_reads: 1,
        requested_count: 22,
        fallback_reads: 22,
        ..Default::default()
    };
    let mut status = NodeAttributeStatus::default();
    status.record_batch_error(accessibility_sys::kAXErrorCannotComplete);

    record_attribute_read(&mut stats, &read_with(metrics, status)).unwrap();

    assert_eq!(stats.reads.health.cannot_complete, 1);
    assert_eq!(stats.reads.counts.fallback_reads, 22);
    assert_eq!(option_field::<String>(None, true), LocatorField::Unknown);
    assert_eq!(
        option_field(Some("Save".to_string()), true),
        LocatorField::Known("Save".into())
    );
}
