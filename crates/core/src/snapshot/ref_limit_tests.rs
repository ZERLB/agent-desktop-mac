use super::*;
use crate::NodeRelations;
use crate::refs::RefMap;
use crate::refs::ref_alloc::allocate_refs;
use crate::refs::ref_alloc_config::{
    RefAllocConfig, RefAllocOptions, RefAllocScope, RefAllocSource,
};
use crate::refs::refs_test_support::HomeGuard;
use crate::snapshot::presentation::{PresentationTiming, SnapshotFormat, SnapshotPresentation};

fn node(role: &str, name: &str, children: Vec<AccessibilityNode>) -> AccessibilityNode {
    AccessibilityNode {
        children,
        ..crate::adapter::minimal_accessibility_node(role, name)
    }
}

fn links(count: usize, name_len: usize) -> Vec<AccessibilityNode> {
    (0..count)
        .map(|index| node("link", &format!("{index:0>name_len$}"), Vec::new()))
        .collect()
}

fn snapshot_of(tree: AccessibilityNode) -> SnapshotResult {
    let mut refmap = RefMap::new();
    let config = RefAllocConfig {
        options: RefAllocOptions {
            include_bounds: false,
            interactive_only: false,
            compact: false,
            force_renderer_accessibility: false,
        },
        source: RefAllocSource {
            pid: crate::ProcessId::new(7),
            app: Some("Browser"),
            window_id: Some("w-1"),
            window_title: Some("Page"),
            window_bounds_hash: None,
            process_instance: Some("started-1"),
            surface: crate::SnapshotSurface::Window,
        },
        scope: RefAllocScope {
            root_ref_id: None,
            path_prefix: &[],
        },
        capture: None,
    };
    let tree = allocate_refs(tree, &mut refmap, &config).expect("the fixture allocates");
    SnapshotResult {
        tree,
        refmap,
        owner: crate::SnapshotOwner::Window(crate::WindowInfo {
            id: "w-1".into(),
            title: "Page".into(),
            app: "Browser".into(),
            pid: crate::ProcessId::new(7),
            process_instance: None,
            bounds: None,
            state: Default::default(),
        }),
        snapshot_id: None,
        complete: true,
        nodes_observed: 0,
        identity_unproven: None,
        refs_omitted: 0,
        changes_while_reading: 0,
    }
}

fn refs_of(node: &AccessibilityNode, out: &mut Vec<u32>) {
    out.extend(node.ref_id.as_deref().and_then(local_ref_number));
    for child in &node.children {
        refs_of(child, out);
    }
}

#[test]
fn a_page_past_the_ref_limit_saves_the_part_that_fits_in_document_order() {
    let _home = HomeGuard::new();
    let store = RefStore::new().unwrap();
    let total = 6_000;
    let list = node("list", "Results", links(total, 200));
    let footer = node("group", "Footer", links(3, 10));
    let mut result = snapshot_of(node(
        "window",
        "Page",
        vec![node("button", "Menu", Vec::new()), list, footer],
    ));
    let observed = result.refmap.len();

    let snapshot_id = result.save_refmap_or_cut(&store, |_| None).unwrap();

    let mut shown = Vec::new();
    refs_of(&result.tree, &mut shown);
    let kept = result.refmap.len();
    assert_eq!(shown, (1..=kept as u32).collect::<Vec<_>>());
    assert_eq!(result.refs_omitted, observed - kept);
    assert!(!result.complete);
    assert!(result.tree.subtree_truncated);
    assert_eq!(
        result.tree.children.len(),
        2,
        "the footer is behind the cut"
    );
    assert!(!result.tree.children[0].subtree_truncated);
    assert!(result.tree.children[1].subtree_truncated);

    let saved = store.load_snapshot(&snapshot_id).unwrap();
    assert_eq!(saved.len(), kept);
    let used = result.refmap.serialize_with_size_check().unwrap().len() as u64;
    let per_ref = used / kept as u64;
    assert!(
        used + 3 * per_ref > crate::refs::MAX_REFMAP_BYTES,
        "{used} bytes leave room for more refs"
    );
}

#[test]
fn a_page_within_the_limit_is_saved_whole_and_says_nothing() {
    let _home = HomeGuard::new();
    let store = RefStore::new().unwrap();
    let mut result = snapshot_of(node("window", "Page", links(50, 20)));

    result.save_refmap_or_cut(&store, |_| None).unwrap();

    assert!(result.complete && !result.tree.subtree_truncated);
    assert_eq!((result.refmap.len(), result.refs_omitted), (50, 0));
    assert!(result.ref_limit_note().is_none());
}

#[test]
fn a_first_ref_larger_than_the_limit_keeps_the_error() {
    let _home = HomeGuard::new();
    let store = RefStore::new().unwrap();
    let mut result = snapshot_of(node("window", "Page", links(1, 20)));
    let ancestor = |index: usize| crate::RefEntryIdentity {
        role: "group".into(),
        name: Some(format!("{index} {}", "x".repeat(60_000))),
        ..Default::default()
    };
    let mut entry = result.refmap.get("@e1").unwrap().clone();
    entry.scope.chain = crate::ScopeChain::from_owned((0..20).map(ancestor).collect());
    result.refmap = RefMap::new();
    result.refmap.allocate(entry);

    let error = result.save_refmap_or_cut(&store, |_| None).unwrap_err();

    assert_eq!(error.code(), "TREE_TOO_LARGE");
    assert!(error.to_string().contains("across 1 refs"), "got: {error}");
}

#[test]
fn a_relation_to_a_dropped_element_is_removed() {
    let mut tree = node("window", "Page", links(3, 5));
    for (index, child) in tree.children.iter_mut().enumerate() {
        child.ref_id = Some(format!("@e{}", index + 1));
    }
    tree.children[0].presentation.relations = Some(NodeRelations {
        controls: vec![
            RelationEntry::Ref("@e2".into()),
            RelationEntry::Ref("@e3".into()),
        ],
        described_by: vec![RelationEntry::Text("Opens a list".into())],
        ..Default::default()
    });
    tree.children[1].presentation.relations = Some(NodeRelations {
        controls: vec![RelationEntry::Ref("@e3".into())],
        ..Default::default()
    });

    assert!(cut_after(&mut tree, 2));
    forget_targets_after(&mut tree, 2);

    assert_eq!(tree.children.len(), 2);
    let first = tree.children[0].presentation.relations.as_ref().unwrap();
    assert_eq!(first.controls, [RelationEntry::Ref("@e2".into())]);
    assert_eq!(first.described_by.len(), 1);
    assert!(tree.children[1].presentation.relations.is_none());
}

#[test]
fn the_answer_says_how_many_refs_are_missing_and_how_to_reach_them() {
    let _home = HomeGuard::new();
    let store = RefStore::new().unwrap();
    let mut result = snapshot_of(node("window", "Page", links(6_000, 200)));
    let snapshot_id = result.save_refmap_or_cut(&store, |_| None).unwrap();
    result.bind_snapshot_id(snapshot_id);

    let body = SnapshotPresentation::request(SnapshotFormat::Text, None)
        .unwrap()
        .on_snapshot(&result, PresentationTiming::default())
        .unwrap();

    assert_eq!(body["complete"], false);
    assert_eq!(body["truncated"], true);
    assert_eq!(body["ref_limit"]["refs_omitted"], result.refs_omitted);
    let note = body["ref_limit"]["note"].as_str().unwrap();
    assert!(note.contains("find --role") && note.contains("--skeleton"));
}
