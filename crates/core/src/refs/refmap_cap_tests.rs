use super::*;
use crate::refs::tests::entry;

fn nested_entry(depth: usize) -> crate::RefEntry {
    let mut deep = entry("button", Some("x"));
    deep.scope.path = (0..depth).collect();
    deep
}

/// An oversized refmap used to surface as a bare `INTERNAL`, which reads as a
/// crash. The caller can act on it, so it carries its own code, the size it
/// measured against the cap, the depth observed and a safe disposition.
#[test]
fn tree_too_large_names_size_cap_depth_and_a_safe_narrower_retry() {
    let mut map = RefMap::new();
    map.allocate(nested_entry(3));
    map.allocate(nested_entry(7));

    let error = tree_too_large(&map, 1_200_000);

    assert_eq!(error.code, ErrorCode::TreeTooLarge);
    assert_eq!(error.code.as_str(), "TREE_TOO_LARGE");
    assert!(error.message.contains("1200000") && error.message.contains("1048576"));
    let suggestion = error.suggestion.as_deref().unwrap_or_default();
    assert!(
        suggestion.contains("depth 7")
            && suggestion.contains("--skeleton")
            && suggestion.contains("--root")
            && suggestion.contains("find --role")
    );
    let details = error.details.as_ref().unwrap();
    assert_eq!(details["kind"], "refmap_too_large");
    assert_eq!(details["serialized_bytes"], 1_200_000);
    assert_eq!(details["limit_bytes"], MAX_REFMAP_BYTES);
    assert_eq!(details["ref_count"], 2);
    assert_eq!(details["observed_depth"], 7);
    assert_eq!(error.disposition, DeliverySemantics::not_delivered());
    assert!(error.is_explicitly_retryable());
}

/// 4,000 refs that share 40 ancestors: a chain is written once, so counting it
/// again for each ref would drop refs that fit.
#[test]
fn the_refs_that_fit_count_each_shared_chain_once() {
    let ancestor = |index: usize| {
        crate::ScopeChain::from_owned(vec![crate::RefEntryIdentity {
            role: "group".into(),
            name: Some(format!("Section {index} {}", "x".repeat(400))),
            ..Default::default()
        }])
    };
    let chains: Vec<_> = (0..40).map(ancestor).collect();
    let mut map = RefMap::new();
    for index in 0..4_000 {
        let mut link = entry("link", Some(&format!("{index:0>200}")));
        link.scope.chain = chains[index % chains.len()].clone();
        map.allocate(link);
    }

    let last = map.keep_first_that_fit().unwrap();

    assert_eq!(map.len(), last as usize);
    assert!(map.get(&format!("@e{last}")).is_some() && last < 4_000);
    let used = map.serialize_with_size_check().unwrap().len() as u64;
    assert!(
        used * 100 > MAX_REFMAP_BYTES * 98,
        "{used} bytes waste the space the shared chains save"
    );
}

#[test]
fn a_dropped_ref_number_is_never_given_again() {
    let mut map = RefMap::new();
    for _ in 0..600 {
        map.allocate(entry("button", Some(&"x".repeat(4_000))));
    }

    let last = map.keep_first_that_fit().unwrap();

    assert!(last < 600);
    assert_eq!(map.allocate(entry("button", Some("OK"))), "@e601");
}
