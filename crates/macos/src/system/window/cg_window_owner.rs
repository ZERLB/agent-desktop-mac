use super::cg_window::{
    ForeignOwnerWatch, WindowRecord, WindowRecordScope, capture_scoped_until,
    ensure_before_deadline,
};
use crate::system::process::process_identity::{PidOwnership, instance_matches_launch_time};
use crate::system::window::window_inventory_global::{
    OwnerGeneration, OwnerSnapshotView, owner_churn_error, unique_process_instances,
};
use agent_desktop_core::{AdapterError, Deadline, ErrorCode};

/// Reads each owner's identity and drops the records of owners that are gone
/// or whose identity libproc denies, so an unreadable neighbor never blocks a
/// readable window. A record kept always carries its instance. A scope that
/// names one pid or one window still fails on a denied owner, since the
/// caller asked for exactly that owner.
pub(crate) fn capture_process_instances(
    records: &mut Vec<WindowRecord>,
    deadline: Deadline,
    scope: WindowRecordScope<'_>,
) -> Result<(), AdapterError> {
    capture_process_instances_with(records, deadline, |pid| {
        admit_owner(
            crate::system::process::process_identity::classify_owner(pid)?,
            pid,
            scope,
        )
    })
}

fn admit_owner(
    ownership: PidOwnership,
    pid: i32,
    scope: WindowRecordScope<'_>,
) -> Result<PidOwnership, AdapterError> {
    match ownership {
        PidOwnership::Denied if scope.names_one_owner() => {
            Err(crate::system::process::process_identity::denied_owner_error(pid))
        }
        ownership => Ok(ownership),
    }
}

/// Window records for the pids an app name resolved to. A window another
/// process of the same name owns appeared during the read when that name had
/// no pid in this set, which makes the read a churn the caller retries. When
/// none survive, it fails with the permission error if every live pid is
/// denied, so an app whose windows were all dropped is not reported as having
/// none. Owners are read again only for an empty result, never on the hot path.
pub(super) fn app_records_until(
    deadline: Deadline,
    owners: &crate::system::app::workspace_apps::WindowOwnerSnapshot,
    pids: &rustc_hash::FxHashSet<i32>,
    app_filter: &str,
) -> Result<Vec<WindowRecord>, AdapterError> {
    let watched = watched_owner_names(owners, pids, app_filter);
    let watch = |pid: i32, owner: &str| {
        owners.owner(pid).is_none() && matches_watched_owner(owner, &watched)
    };
    let capture = capture_scoped_until(
        deadline,
        WindowRecordScope::Pids(pids),
        ForeignOwnerWatch::Named(&watch),
    )?;
    if let Some(owner) = capture.foreign_owner {
        return Err(foreign_window_owner_error(&owner));
    }
    if capture.records.is_empty() {
        require_readable_app_owner_with(
            pids,
            crate::system::process::process_identity::classify_owner,
        )?;
    }
    Ok(capture.records)
}

/// Names CoreGraphics may report for another instance of the selected app: the
/// caller's filter plus each matched owner's display and executable names, so
/// bundle-id or alias filters still catch a newly launched sibling instance.
fn watched_owner_names(
    owners: &crate::system::app::workspace_apps::WindowOwnerSnapshot,
    pids: &rustc_hash::FxHashSet<i32>,
    app_filter: &str,
) -> Vec<String> {
    let matched = pids.iter().filter_map(|pid| {
        owners
            .owner(*pid)
            .map(|owner| (owner.name.as_str(), owner.executable.as_deref()))
    });
    watched_owner_names_for(matched, app_filter)
}

fn watched_owner_names_for<'a>(
    matched: impl IntoIterator<Item = (&'a str, Option<&'a str>)>,
    app_filter: &str,
) -> Vec<String> {
    let mut names = vec![app_filter.to_string()];
    for (display_name, executable) in matched {
        if !display_name.is_empty() && !names.iter().any(|existing| existing == display_name) {
            names.push(display_name.to_string());
        }
        if let Some(executable) = executable.filter(|name| !name.is_empty())
            && !names.iter().any(|existing| existing == executable)
        {
            names.push(executable.to_string());
        }
    }
    names
}

fn matches_watched_owner(owner: &str, watched: &[String]) -> bool {
    watched
        .iter()
        .any(|candidate| agent_desktop_core::app_name_matches(owner, candidate))
}

/// Confirms the application the caller named is still the same processes after
/// the accessibility reads, from libproc instead of a second AppKit
/// enumeration: every selected pid must still be the live instance the
/// snapshot named, and a recorded owner must be the instance the window read
/// saw. A selected pid that exited or was replaced makes the capture a churn
/// the caller retries, so a relaunch during the read is never reported as an
/// empty list.
pub(in crate::system) fn validate_scoped_capture<S: OwnerSnapshotView>(
    owners: &S,
    selected_pids: &rustc_hash::FxHashSet<i32>,
    records: &[WindowRecord],
) -> Result<(), AdapterError> {
    let captured = unique_process_instances(records)?;
    let mut selected = selected_pids.iter().copied().collect::<Vec<_>>();
    selected.sort_unstable();
    for pid in selected {
        let live = match crate::system::process::process_identity::classify_owner(pid)? {
            PidOwnership::Owned(instance) => instance,
            PidOwnership::Gone => {
                return Err(owner_churn_error(Some(pid), "selected_owner_exited"));
            }
            PidOwnership::Denied => continue,
        };
        let generation = owners
            .generation(pid)
            .ok_or_else(|| owner_churn_error(Some(pid), "owner_not_eligible"))?;
        if let OwnerGeneration::LaunchTime(launch_time) = generation
            && !instance_matches_launch_time(pid, &live, launch_time)?
        {
            return Err(owner_churn_error(Some(pid), "selected_owner_replaced"));
        }
        if let Some((_, seen)) = captured.iter().find(|(owner_pid, _)| *owner_pid == pid)
            && *seen != live
        {
            return Err(owner_churn_error(Some(pid), "process_generation_changed"));
        }
    }
    Ok(())
}

fn require_readable_app_owner_with(
    pids: &rustc_hash::FxHashSet<i32>,
    mut resolve: impl FnMut(i32) -> Result<PidOwnership, AdapterError>,
) -> Result<(), AdapterError> {
    let mut sorted = pids.iter().copied().collect::<Vec<_>>();
    sorted.sort_unstable();
    let mut first_denied = None;
    for pid in sorted {
        match resolve(pid)? {
            PidOwnership::Denied => {
                first_denied.get_or_insert(pid);
            }
            PidOwnership::Owned(_) => return Ok(()),
            PidOwnership::Gone => {}
        }
    }
    first_denied.map_or(Ok(()), |pid| {
        Err(crate::system::process::process_identity::denied_owner_error(pid))
    })
}

fn foreign_window_owner_error(owner: &str) -> AdapterError {
    AdapterError::new(
        ErrorCode::AppUnresponsive,
        "A process of the same application opened a window during the window read",
    )
    .with_suggestion("Retry the call")
    .with_details(serde_json::json!({
        "kind": "global_window_owner_churn",
        "phase": "foreign_window_owner_appeared",
        "owner": owner,
        "complete": false,
        "retryable": true,
    }))
}

pub(super) fn capture_process_instances_with(
    records: &mut Vec<WindowRecord>,
    deadline: Deadline,
    mut resolve: impl FnMut(i32) -> Result<PidOwnership, AdapterError>,
) -> Result<(), AdapterError> {
    let mut owners = std::collections::HashMap::<i32, Option<String>>::new();
    for mut record in std::mem::take(records) {
        ensure_before_deadline(deadline)?;
        let instance = match owners.entry(record.pid) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(match resolve(record.pid)? {
                    PidOwnership::Owned(instance) => Some(instance),
                    PidOwnership::Denied | PidOwnership::Gone => None,
                })
            }
        };
        if let Some(instance) = instance {
            record.process_instance = Some(instance.clone());
            records.push(record);
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "cg_window_owner_tests.rs"]
mod tests;
