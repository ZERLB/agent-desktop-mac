use crate::tree::renderer_evidence::RendererEvidence;
use agent_desktop_core::{AdapterError, Deadline};

/// The least time the probe gets once a whole tree has been read. It is a few
/// attribute reads on the application element, so a walk that finished just as
/// its budget ran out is still answered, and an application that stopped
/// answering overruns the budget by no more than this.
const PROBE_FLOOR_MS: u64 = 250;

/// Whether the application still has to be activated, given a tree that was
/// already read.
///
/// A walk cut short by its deadline is not probed. Activation could not be
/// followed by another walk, and failing would discard the part of the tree
/// that was read, which already reports itself incomplete.
pub(super) fn activation_required(
    (pid, process_instance): (i32, Option<&str>),
    evidence: RendererEvidence,
    tree_complete: bool,
    deadline: Deadline,
) -> Result<bool, AdapterError> {
    let Some(process_instance) = process_instance else {
        return Ok(false);
    };
    match probe_deadline(tree_complete, deadline)? {
        Some(deadline) => crate::tree::renderer_probe::activation_required(
            pid,
            process_instance,
            evidence,
            deadline,
        ),
        None => Ok(false),
    }
}

fn probe_deadline(
    tree_complete: bool,
    deadline: Deadline,
) -> Result<Option<Deadline>, AdapterError> {
    if deadline.is_expired() && !tree_complete {
        return Ok(None);
    }
    if deadline.remaining_ms() < PROBE_FLOOR_MS {
        return Deadline::after(PROBE_FLOOR_MS).map(Some);
    }
    Ok(Some(deadline))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spent() -> Deadline {
        let deadline = Deadline::after(1).unwrap();
        while !deadline.is_expired() {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        deadline
    }

    #[test]
    fn a_walk_cut_by_its_deadline_is_kept_without_a_probe() {
        assert!(probe_deadline(false, spent()).unwrap().is_none());
    }

    #[test]
    fn a_whole_tree_is_still_probed_when_the_walk_spent_the_budget() {
        let probe = probe_deadline(true, spent()).unwrap().unwrap();
        assert!(!probe.is_expired());
        assert_eq!(probe.timeout_ms(), PROBE_FLOOR_MS);
    }

    #[test]
    fn a_probe_with_budget_left_keeps_the_callers_deadline() {
        for complete in [false, true] {
            let probe = probe_deadline(complete, Deadline::after(60_000).unwrap())
                .unwrap()
                .unwrap();
            assert_eq!(probe.timeout_ms(), 60_000);
        }
    }
}
