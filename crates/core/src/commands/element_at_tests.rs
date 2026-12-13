use std::sync::Mutex;

use serde_json::{Value, json};

use super::{ElementAtArgs, Verdict, attach_verdict, candidates_at, execute, settle};
use crate::{
    AccessibilityNode, AdapterError, AppError, Deadline, ErrorCode, HitTestResult, NativeHandle,
    Point, ProcessId, Rect, RefEntry, WindowInfo,
    adapter::{ActionOps, InputOps, ObservationOps, SystemOps, WindowFilter},
    context::CommandContext,
    locator::live_locator::{ObservationRequest, ObservationRoot, ObservedTree},
    refs::refs_test_support::HomeGuard,
};

fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

fn node(
    ref_id: Option<&str>,
    bounds: Option<Rect>,
    children: Vec<AccessibilityNode>,
) -> AccessibilityNode {
    AccessibilityNode {
        ref_id: ref_id.map(str::to_string),
        role: "button".into(),
        identity: Default::default(),
        presentation: crate::NodePresentation {
            bounds,
            ..Default::default()
        },
        children_count: None,
        subtree_truncated: false,
        children,
    }
}

fn named(name: &str, bounds: Rect, children: Vec<AccessibilityNode>) -> AccessibilityNode {
    let mut named = node(None, Some(bounds), children);
    named.identity.name = Some(name.into());
    named
}

fn window() -> AccessibilityNode {
    let inner = node(Some("@s1:e2"), Some(rect(120.0, 120.0, 80.0, 30.0)), vec![]);
    let hidden = node(None, Some(rect(120.0, 120.0, 10.0, 10.0)), vec![]);
    let outer = node(
        Some("@s1:e1"),
        Some(rect(100.0, 100.0, 400.0, 300.0)),
        vec![inner, hidden],
    );
    let far = node(Some("@s1:e3"), Some(rect(600.0, 100.0, 50.0, 50.0)), vec![]);
    let boundless = node(Some("@s1:e4"), None, vec![]);
    node(None, None, vec![outer, far, boundless])
}

fn same_area() -> AccessibilityNode {
    let child = node(Some("@s1:e2"), Some(rect(0.0, 0.0, 50.0, 50.0)), vec![]);
    let parent = node(
        Some("@s1:e1"),
        Some(rect(0.0, 0.0, 50.0, 50.0)),
        vec![child],
    );
    node(None, None, vec![parent])
}

fn unseen_child(state: &str) -> AccessibilityNode {
    let mut hidden = node(Some("@s1:e9"), Some(rect(0.0, 0.0, 5.0, 5.0)), vec![]);
    hidden.presentation.states = vec![state.into()];
    let parent = node(
        Some("@s1:e1"),
        Some(rect(0.0, 0.0, 50.0, 50.0)),
        vec![hidden],
    );
    node(None, None, vec![parent])
}

fn stacked(depth: usize) -> AccessibilityNode {
    let mut children = Vec::new();
    for index in (0..depth).rev() {
        let size = 10.0 + index as f64;
        let ref_id = format!("@s1:e{index}");
        let bounds = Some(rect(0.0, 0.0, size, size));
        children = vec![node(Some(&ref_id), bounds, children)];
    }
    node(None, None, children)
}

fn refs(tree: &AccessibilityNode, x: f64, y: f64) -> Vec<String> {
    candidates_at(tree, &Point { x, y })
        .iter()
        .filter_map(|(node, _)| node.ref_id.clone())
        .collect()
}

#[test]
fn candidates_are_the_refs_holding_the_point_smallest_first_with_a_half_open_edge() {
    let cases = [
        (window(), 130.0, 130.0, vec!["@s1:e2", "@s1:e1"]),
        (window(), 650.0, 120.0, vec![]),
        (window(), 649.0, 120.0, vec!["@s1:e3"]),
        (same_area(), 10.0, 10.0, vec!["@s1:e2", "@s1:e1"]),
        (unseen_child("hidden"), 1.0, 1.0, vec!["@s1:e1"]),
        (unseen_child("offscreen"), 1.0, 1.0, vec!["@s1:e1"]),
        (unseen_child("focused"), 1.0, 1.0, vec!["@s1:e9", "@s1:e1"]),
    ];
    for (tree, x, y, expected) in cases {
        assert_eq!(refs(&tree, x, y), expected, "{x},{y}");
    }
}

#[test]
fn an_equal_area_deeper_candidate_precedes_a_later_shallower_sibling() {
    let deep = node(Some("@s1:e2"), Some(rect(0.0, 0.0, 50.0, 50.0)), vec![]);
    let branch = node(None, None, vec![deep]);
    let later = node(Some("@s1:e3"), Some(rect(0.0, 0.0, 50.0, 50.0)), vec![]);
    let tree = node(None, None, vec![branch, later]);
    assert_eq!(refs(&tree, 10.0, 10.0), vec!["@s1:e2", "@s1:e3"]);
}

fn occluder() -> HitTestResult {
    HitTestResult::InterceptedBy {
        role: Some("window".into()),
        name: Some("Other".into()),
        bounds: None,
    }
}

fn verdict(kind: usize) -> Verdict {
    match kind {
        0 => Verdict::Hit(HitTestResult::ReachesTarget),
        1 => Verdict::Hit(occluder()),
        2 => Verdict::Hit(HitTestResult::Unknown),
        _ => Verdict::CannotLand(
            AdapterError::new(ErrorCode::AmbiguousTarget, "twins")
                .with_details(json!({ "kind": "identity_unproven" })),
        ),
    }
}

fn kind_of(verdict: &Verdict) -> usize {
    match verdict {
        Verdict::Hit(HitTestResult::ReachesTarget) => 0,
        Verdict::Hit(HitTestResult::InterceptedBy { .. }) => 1,
        Verdict::Hit(HitTestResult::Unknown) => 2,
        Verdict::CannotLand(_) => 3,
    }
}

#[test]
fn every_outcome_at_every_position_settles_on_the_first_candidate_not_ruled_out() {
    for count in 0..=3usize {
        let tree = stacked(count);
        let candidates = candidates_at(&tree, &Point { x: 1.0, y: 1.0 });
        assert_eq!(candidates.len(), count);
        for code in 0..4usize.pow(count as u32) {
            let kinds: Vec<usize> = (0..count)
                .map(|slot| code / 4usize.pow(slot as u32) % 4)
                .collect();
            let mut probes = 0;
            let chosen = settle(&candidates, |_| {
                probes += 1;
                Ok(verdict(kinds[probes - 1]))
            })
            .expect("no probe fails");
            let first_open = kinds.iter().position(|kind| *kind != 1);
            let expected = first_open.or((count > 0).then_some(0));
            assert_eq!(chosen.as_ref().map(|(index, _)| *index), expected);
            if let Some((index, found)) = &chosen {
                assert_eq!(kind_of(found), kinds[*index], "{kinds:?}");
            }
            assert_eq!(probes, first_open.map_or(count, |at| at + 1), "{kinds:?}");
        }
    }
}

#[test]
fn only_the_smallest_eight_candidates_are_probed() {
    let tree = stacked(10);
    let candidates = candidates_at(&tree, &Point { x: 1.0, y: 1.0 });
    let mut probes = 0;
    let chosen = settle(&candidates, |_| {
        probes += 1;
        Ok(verdict(1))
    })
    .expect("no probe fails");
    assert_eq!(probes, 8);
    assert_eq!(chosen.map(|(index, _)| index), Some(0));
}

#[test]
fn the_response_carries_one_label_and_its_evidence_per_outcome() {
    let cases = [
        (0, json!({ "hit": "reaches_target" })),
        (2, json!({ "hit": "unknown" })),
        (
            1,
            json!({ "hit": "intercepted", "intercepted_by": { "role": "window", "name": "Other", "bounds": null } }),
        ),
        (
            3,
            json!({ "hit": "cannot_land", "ref_error": { "code": "AMBIGUOUS_TARGET", "kind": "identity_unproven", "message": "twins" } }),
        ),
    ];
    for (kind, expected) in cases {
        let mut response = json!({});
        attach_verdict(&mut response, verdict(kind));
        assert_eq!(response, expected);
    }
}

struct StubAdapter {
    tree: AccessibilityNode,
    hit: Hit,
    tested: Mutex<Vec<String>>,
    delay_ms: u64,
}

impl ObservationOps for StubAdapter {
    fn list_windows(
        &self,
        _filter: &WindowFilter,
        _deadline: Deadline,
    ) -> Result<Vec<WindowInfo>, AdapterError> {
        Ok(vec![WindowInfo {
            id: "w-1".into(),
            title: "Fixture".into(),
            app: "Fixture".into(),
            pid: ProcessId::new(1),
            process_instance: Some("inst-1".into()),
            bounds: Some(rect(0.0, 0.0, 800.0, 600.0)),
            state: crate::WindowState::default(),
        }])
    }

    fn observe_tree(
        &self,
        root: ObservationRoot<'_>,
        _request: &ObservationRequest,
    ) -> Result<ObservedTree, AdapterError> {
        std::thread::sleep(std::time::Duration::from_millis(self.delay_ms));
        match root {
            ObservationRoot::Element { .. } => crate::adapter::saved_ref_element_tree(root),
            _ => crate::adapter::observed_tree(&root, self.tree.clone()),
        }
    }

    fn resolve_locator_anchor(
        &self,
        entry: &RefEntry,
        _base: Option<&NativeHandle>,
        _deadline: Deadline,
    ) -> Result<NativeHandle, AdapterError> {
        Ok(NativeHandle::new(
            entry.identity.name.clone().unwrap_or_default(),
        ))
    }

    fn hit_test(
        &self,
        handle: &NativeHandle,
        _point: Point,
        _deadline: Deadline,
    ) -> Result<HitTestResult, AdapterError> {
        let name = handle.downcast_ref::<String>().cloned().unwrap_or_default();
        self.tested
            .lock()
            .expect("the log locks")
            .push(name.clone());
        (self.hit)(&name)
    }
}

impl ActionOps for StubAdapter {}
impl InputOps for StubAdapter {}
impl SystemOps for StubAdapter {}

type Hit = fn(&str) -> Result<HitTestResult, AdapterError>;

fn fixture() -> AccessibilityNode {
    let inner = named("Inner", rect(120.0, 120.0, 80.0, 40.0), vec![]);
    let outer = named("Outer", rect(100.0, 100.0, 200.0, 120.0), vec![inner]);
    named("Fixture", rect(0.0, 0.0, 800.0, 600.0), vec![outer])
}

fn run_at(
    tree: AccessibilityNode,
    point: Point,
    delay_ms: u64,
    hit: Hit,
    timeout_ms: u64,
) -> (Result<Value, AppError>, Vec<String>) {
    let _home = HomeGuard::new();
    let adapter = StubAdapter {
        tree,
        hit,
        tested: Mutex::new(Vec::new()),
        delay_ms,
    };
    let args = ElementAtArgs {
        app: Some("Fixture".into()),
        window_id: None,
        point,
        max_depth: 50,
        timeout_ms: Some(timeout_ms),
    };
    let response = execute(args, &adapter, &CommandContext::default());
    let tested = adapter.tested.lock().expect("the log locks").clone();
    (response, tested)
}

fn run_within(hit: Hit, timeout_ms: u64) -> (Result<Value, AppError>, Vec<String>) {
    run_at(fixture(), Point { x: 130.0, y: 130.0 }, 0, hit, timeout_ms)
}

fn run(hit: Hit) -> (Result<Value, AppError>, Vec<String>) {
    run_within(hit, 5_000)
}

#[test]
fn an_intercepted_child_is_skipped_and_the_parent_that_reaches_is_chosen() {
    let (response, tested) = run(|name| {
        Ok(if name == "Outer" {
            HitTestResult::ReachesTarget
        } else {
            occluder()
        })
    });
    let response = response.expect("element-at succeeds");
    assert_eq!(response["match"]["name"], "Outer");
    assert_eq!(response["hit"], "reaches_target");
    assert_eq!(tested, ["Inner", "Outer"]);
}

#[test]
fn a_hit_test_that_fails_makes_the_smallest_candidate_cannot_land() {
    let (response, tested) = run(|_| Err(AdapterError::not_supported("hit_test")));
    let response = response.expect("element-at succeeds");
    assert_eq!(response["match"]["name"], "Inner");
    assert_eq!(response["hit"], "cannot_land");
    assert_eq!(tested, ["Inner"]);
}

#[test]
fn a_timeout_coded_error_with_budget_left_is_cannot_land_with_its_kind() {
    let (response, _) = run(|_| {
        Err(AdapterError::new(ErrorCode::Timeout, "identity unknown")
            .with_details(json!({ "kind": "resolution_identity_unknown" })))
    });
    let response = response.expect("element-at succeeds");
    assert_eq!(response["hit"], "cannot_land");
    assert_eq!(response["ref_error"]["code"], "TIMEOUT");
    assert_eq!(response["ref_error"]["kind"], "resolution_identity_unknown");
}

#[test]
fn an_error_after_the_budget_is_spent_fails_the_command_with_timeout() {
    let (response, _) = run_within(
        |_| {
            std::thread::sleep(std::time::Duration::from_millis(250));
            Err(AdapterError::new(ErrorCode::AppUnresponsive, "stuck"))
        },
        200,
    );
    assert_eq!(response.expect_err("the command fails").code(), "TIMEOUT");
}

#[test]
fn a_reaching_hit_after_the_budget_is_spent_fails_the_command_with_timeout() {
    let (response, tested) = run_within(
        |_| {
            std::thread::sleep(std::time::Duration::from_millis(250));
            Ok(HitTestResult::ReachesTarget)
        },
        200,
    );
    assert_eq!(tested, ["Inner"]);
    assert_eq!(response.expect_err("the command fails").code(), "TIMEOUT");
}

#[test]
fn a_partial_snapshot_with_no_candidate_times_out_only_once_the_budget_is_spent() {
    let mut tree = named("Fixture", rect(0.0, 0.0, 400.0, 300.0), vec![]);
    tree.subtree_truncated = true;
    let quiet = Point { x: 500.0, y: 500.0 };
    let partial = run_at(tree.clone(), quiet.clone(), 0, |_| unreachable!(), 5_000);
    let partial = partial.0.expect("element-at succeeds");
    assert_eq!(partial["match"], Value::Null);
    assert_eq!(partial["complete"], false);
    assert_eq!(partial["truncated"], true);
    assert_eq!(partial["nodes_observed"], 1);
    let expired = run_at(tree, quiet, 250, |_| unreachable!(), 200).0;
    assert_eq!(expired.expect_err("the command fails").code(), "TIMEOUT");
}
