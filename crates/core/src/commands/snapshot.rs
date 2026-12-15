use crate::{
    AppError,
    adapter::{PlatformAdapter, SnapshotSurface},
    commands::{wait_selector, wait_selector::WaitSelectorInput, window_affinity},
    context::CommandContext,
    refs::validate_ref_id,
    snapshot,
    snapshot::snapshot_ref,
};
use serde_json::{Value, json};

pub struct SnapshotArgs {
    pub app: Option<String>,
    pub window_id: Option<String>,
    pub max_depth: u8,
    pub include_bounds: bool,
    pub interactive_only: bool,
    pub compact: bool,
    pub surface: SnapshotSurface,
    pub skeleton: bool,
    pub root_ref: Option<String>,
    /// Snapshot deadline in milliseconds. A16-11 measured a cold Chromium
    /// settle at 10-25 s against a hardcoded 3 s deadline, so the caller can
    /// raise it when the post-settle still-thin guidance names
    /// `--timeout-ms`.
    pub timeout_ms: Option<u64>,
    /// Parenthetical spelling the observation-mode sub-struct: the caller says
    /// Chromium accessibility is or will be forced, so the adapter does not
    /// need to guess at guidance. Threaded into the request's observation
    /// mode.
    pub force_electron_a11y: bool,
    /// An earlier snapshot of the same window to compare against: the result then
    /// carries a `diff` block with the nodes that appeared and how many are gone.
    pub diff_from: Option<String>,
    /// Report only what changed since this snapshot of the same target.
    pub since: Option<String>,
}

fn tree_options(args: &SnapshotArgs) -> crate::adapter::TreeOptions {
    let skeleton_applies = args.skeleton && args.root_ref.is_none();
    let effective_depth = if skeleton_applies {
        args.max_depth.min(3)
    } else {
        args.max_depth
    };

    crate::adapter::TreeOptions {
        max_depth: effective_depth,
        include_bounds: args.include_bounds,
        interactive_only: args.interactive_only,
        compact: args.compact,
        surface: args.surface,
        skeleton: skeleton_applies,
        force_renderer_accessibility: args.force_electron_a11y,
    }
}

pub fn execute(
    args: SnapshotArgs,
    adapter: &dyn PlatformAdapter,
    context: &CommandContext,
) -> Result<Value, AppError> {
    tracing::debug!(
        max_depth = args.max_depth,
        interactive_only = args.interactive_only,
        compact = args.compact,
        "tree: snapshot"
    );

    if args.diff_from.is_some() && (args.root_ref.is_some() || context.wait_selector().is_some()) {
        return Err(AppError::invalid_input_with_suggestion(
            "--diff cannot be combined with --root, --wait-for or --wait-for-gone",
            "Run snapshot --diff <snapshot_id> on the whole window, without those flags.",
        ));
    }

    if let Some(root) = args.root_ref.as_deref() {
        if context.wait_selector().is_some() {
            return Err(AppError::invalid_input_with_suggestion(
                "--root cannot be combined with --wait-for or --wait-for-gone",
                "Run snapshot without --root, or omit the wait selector flags.",
            ));
        }
        super::surface_scope::reject_root_with_surface("snapshot", Some(root), args.surface)?;
        validate_ref_id(root)?;
    }
    if let Some(since) = args.since.as_deref() {
        crate::refs::validate_snapshot_id(since)?;
        if args.root_ref.is_some() || context.wait_selector().is_some() {
            return Err(AppError::invalid_input(
                "--since cannot be combined with --root, --wait-for or --wait-for-gone",
            ));
        }
    }

    adapter.check_surface_support(args.surface)?;

    let opts = tree_options(&args);

    if let Some(root) = args.root_ref {
        return format_result(snapshot_ref::run_from_ref_with_context(
            adapter,
            &opts,
            &root,
            context,
            args.timeout_ms
                .unwrap_or(snapshot::DEFAULT_SNAPSHOT_TIMEOUT_MS),
        )?);
    }

    let window_surface = args.surface == SnapshotSurface::Window;
    if let Some(wait) = context.wait_selector() {
        let sticky = window_affinity::sticky_target(
            context,
            args.app.as_deref(),
            args.window_id.as_deref(),
            window_surface,
        );
        return wait_selector::execute(
            WaitSelectorInput {
                query_raw: wait.query_raw.clone(),
                gone: wait.gone,
                app: args.app.clone(),
                window_id: args
                    .window_id
                    .clone()
                    .or(sticky.map(|affinity| affinity.window_id)),
                opts,
                timeout_ms: wait.timeout_ms,
            },
            adapter,
            context,
        );
    }

    let baseline = args
        .since
        .as_deref()
        .map(|since| {
            let store = crate::refs::refs_store::RefStore::for_session(context.session_id())?;
            snapshot::since::Baseline::load(&store, since)
        })
        .transpose()?;
    let take = |window_id: Option<&str>| {
        snapshot::run_with_context(
            adapter,
            &opts,
            &snapshot::SnapshotTarget {
                app_name: args.app.as_deref(),
                window_id,
                since: baseline.as_ref(),
            },
            context,
            args.timeout_ms
                .unwrap_or(snapshot::DEFAULT_SNAPSHOT_TIMEOUT_MS),
        )
    };
    let (mut result, kept) = window_affinity::with_sticky_window(
        context,
        args.app.as_deref(),
        args.window_id.as_deref(),
        window_surface,
        take,
    )?;
    let covered_note = match super::window_reveal::reveal(&result, adapter, context) {
        Some((window_id, note)) => {
            result = take(Some(&window_id))?;
            Some(note)
        }
        None => covered_note(&result, adapter),
    };
    let affinity_note = remember_window(&result, &args, kept.as_ref(), context);

    let diff = compare_with_baseline(&result, &opts, args.diff_from.as_deref(), context)?;
    let mut body = snapshot_body(&result, None, None, baseline.is_none())?;
    if let Some(baseline) = &baseline {
        baseline.apply(&result, &mut body);
    }
    if let Some(diff) = diff {
        body["diff"] = diff;
    }
    if let Some(note) = affinity_note {
        body["window_affinity"] = note;
    }
    if let Some(note) = covered_note {
        body["window_covered"] = note;
    }
    Ok(body)
}

/// Says that the window is completely behind another one. A web page that
/// loads there publishes little or none of its content, which reads as a
/// nearly empty window and not as an error.
fn covered_note(result: &snapshot::SnapshotResult, adapter: &dyn PlatformAdapter) -> Option<Value> {
    let crate::SnapshotOwner::Window(window) = &result.owner else {
        return None;
    };
    covered_note_for(adapter.window_is_covered(window))
}

fn covered_note_for(covered: Option<bool>) -> Option<Value> {
    (covered == Some(true)).then(|| {
        serde_json::json!({
            "covered": true,
            "note": "Another window covers this window completely. A web page that loads while covered publishes little or none of its content. Let part of the window show, for example with 'move-window' toward a screen edge the window in front does not reach, then snapshot again.",
        })
    })
}

/// Remembers the window a whole-window snapshot observed, and describes a
/// remembered window that was kept over the application's focused one.
fn remember_window(
    result: &snapshot::SnapshotResult,
    args: &SnapshotArgs,
    kept: Option<&window_affinity::Affinity>,
    context: &CommandContext,
) -> Option<Value> {
    let crate::SnapshotOwner::Window(window) = &result.owner else {
        return None;
    };
    if args.surface != SnapshotSurface::Window {
        return None;
    }
    window_affinity::remember(context, args.app.as_deref(), window);
    kept.and_then(|affinity| window_affinity::kept_note(affinity, window.state.is_focused))
}

/// Keeps the fingerprints of this snapshot for a later `--diff`, and compares it with
/// `baseline` when one is named. Saving is best effort: a snapshot never fails for it.
fn compare_with_baseline(
    result: &snapshot::SnapshotResult,
    opts: &crate::adapter::TreeOptions,
    baseline: Option<&str>,
    context: &CommandContext,
) -> Result<Option<Value>, AppError> {
    let store = crate::refs::refs_store::RefStore::for_session(context.session_id())?;
    let (app, window_id) = match &result.owner {
        crate::SnapshotOwner::Window(window) => (window.app.as_str(), window.id.as_str()),
        crate::SnapshotOwner::Application(app) => (app.name.as_str(), ""),
    };
    let window = crate::tree::tree_diff::DiffWindow {
        app,
        window_id,
        view: crate::tree::tree_diff::view_of(opts),
        complete: result.complete,
    };
    if let Some(snapshot_id) = result.snapshot_id.as_deref()
        && let Err(error) =
            crate::tree::tree_diff::save_fingerprints(&store, snapshot_id, &result.tree, &window)
    {
        tracing::debug!(?error, "snapshot: fingerprints not saved");
    }
    baseline
        .map(|baseline| {
            crate::tree::tree_diff::diff_against(&store, baseline, &result.tree, &window)
        })
        .transpose()
}

fn format_result(result: snapshot::SnapshotResult) -> Result<Value, AppError> {
    format_snapshot_fields(&result, None, None)
}

pub(crate) fn format_snapshot_fields(
    result: &snapshot::SnapshotResult,
    elapsed_ms: Option<u128>,
    matched_selector: Option<&str>,
) -> Result<Value, AppError> {
    snapshot_body(result, elapsed_ms, matched_selector, true)
}

/// The snapshot envelope; `with_tree` is false when the caller replaces the
/// tree with a delta, so the full tree is never serialized.
fn snapshot_body(
    result: &snapshot::SnapshotResult,
    elapsed_ms: Option<u128>,
    matched_selector: Option<&str>,
    with_tree: bool,
) -> Result<Value, AppError> {
    let ref_count = result.refmap.len();

    tracing::debug!(refs = ref_count, "tree: snapshot complete");

    let mut body = json!({
        "app": result.owner.app_name(),
        "ref_count": ref_count,
        "snapshot_id": result.snapshot_id,
        "complete": result.complete && result.identity_unproven.is_none(),
    });
    if with_tree {
        body["tree"] = serde_json::to_value(&result.tree)?;
    }
    if let Some(window) = result.owner.window() {
        body["window"] = json!({ "id": window.id, "title": window.title });
    }
    if !result.complete {
        body["truncated"] = json!(true);
        body["nodes_observed"] = json!(result.nodes_observed);
    }
    if let Some(reason) = &result.identity_unproven {
        body["identity_unproven"] = json!(true);
        body["identity_unproven_reason"] = json!(reason);
    }
    if let Some(ms) = elapsed_ms {
        body["elapsed_ms"] = json!(ms);
    }
    if let Some(selector) = matched_selector {
        body["matched_selector"] = json!(selector);
    }
    Ok(body)
}

#[cfg(test)]
#[path = "snapshot_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "snapshot_covered_tests.rs"]
mod covered_tests;

#[cfg(test)]
#[path = "snapshot_since_tests.rs"]
mod since_tests;
