use super::SnapshotResult;
use crate::refs::{ref_token::local_ref_number, refs_store::RefStore};
use crate::{AccessibilityNode, AppError, ErrorCode, RelationEntry};
use serde_json::{Value, json};

const NOTE: &str = "One snapshot saves up to 1 MB of refs, so the tree stops after the last ref that fits, and a larger --timeout-ms does not add the rest. To reach one element run find --role <role> --name <name>, with a larger --timeout-ms if it runs out of time. To read another part run snapshot --skeleton, then snapshot --root on it.";

impl SnapshotResult {
    /// Saves every ref or, when one ref map cannot hold them, cuts the tree
    /// after the last one that fits, in document order, and saves that part.
    ///
    /// The part is a partial result like one a deadline cut: `complete` is
    /// false and each ancestor of the cut carries `subtree_truncated`. When not
    /// even the first ref fits, the `TREE_TOO_LARGE` error stands. `baseline` is
    /// taken again after a cut, so it records the tree the caller receives.
    pub(crate) fn save_refmap_or_cut(
        &mut self,
        store: &RefStore,
        baseline: impl Fn(&Self) -> Option<Vec<u8>>,
    ) -> Result<String, AppError> {
        let too_large = match self.save_refmap(store, baseline(self).as_deref()) {
            Err(AppError::Adapter(error)) if error.code == ErrorCode::TreeTooLarge => error,
            saved => return saved,
        };
        let observed = self.refmap.len();
        let last = self.refmap.keep_first_that_fit()?;
        if self.refmap.is_empty() {
            return Err(too_large.into());
        }
        cut_after(&mut self.tree, last);
        forget_targets_after(&mut self.tree, last);
        self.complete = false;
        self.refs_omitted = observed - self.refmap.len();
        self.save_refmap(store, baseline(self).as_deref())
    }

    /// What `data.ref_limit` says when the tree was cut to the refs that fit.
    pub(super) fn ref_limit_note(&self) -> Option<Value> {
        (self.refs_omitted > 0).then(|| json!({ "refs_omitted": self.refs_omitted, "note": NOTE }))
    }
}

/// Drops, in document order, the first descendant whose ref comes after `last`
/// and everything behind it. Returns whether something was dropped.
fn cut_after(node: &mut AccessibilityNode, last: u32) -> bool {
    let kept = node
        .children
        .iter_mut()
        .enumerate()
        .find_map(|(index, child)| {
            if child.ref_id.as_deref().is_some_and(|id| is_after(id, last)) {
                return Some(index);
            }
            cut_after(child, last).then_some(index + 1)
        });
    if let Some(kept) = kept {
        node.children.truncate(kept);
        node.subtree_truncated = true;
    }
    kept.is_some()
}

/// Removes the relations that name a ref the cut dropped.
fn forget_targets_after(node: &mut AccessibilityNode, last: u32) {
    if let Some(relations) = node.presentation.relations.as_mut() {
        for targets in [
            &mut relations.error_message,
            &mut relations.described_by,
            &mut relations.controls,
        ] {
            targets
                .retain(|target| !matches!(target, RelationEntry::Ref(id) if is_after(id, last)));
        }
        if relations.is_empty() {
            node.presentation.relations = None;
        }
    }
    for child in &mut node.children {
        forget_targets_after(child, last);
    }
}

fn is_after(local_ref: &str, last: u32) -> bool {
    local_ref_number(local_ref).is_some_and(|number| number > last)
}

#[cfg(test)]
#[path = "ref_limit_tests.rs"]
mod tests;
