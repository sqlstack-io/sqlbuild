//! Validate resolved declarations before acquiring the snapshot publication lock.

use std::collections::BTreeSet;

use crate::declarations::_helpers::documents::decode_definitions;
use crate::declarations::main::groups::group_dependencies::group_dependencies;
use crate::declarations::models::{Definitions, JobWork};
use crate::sensors::main::validate_sensors::validate_sensors;
use crate::snapshots::models::SnapshotInput;
use dagnet_server::declarations::main::limits_and_reasons::limits_and_reasons;
use dagnet_server::declarations::main::validate_triggers::validate_triggers;
use dagnet_store::store::errors::ControlError;

/// Names, references and resolved selections are checked again at the native trust boundary.
pub fn snapshot_definitions(input: &SnapshotInput) -> Result<Definitions, ControlError> {
    refuse_pools(input)?;
    let definitions = decode_definitions(&input.documents).map_err(ControlError::Invalid)?;
    limits_and_reasons(&definitions.jobs, &definitions.groups, &input.nodes)?;
    for (name, job) in &definitions.jobs {
        let janitor: bool = matches!(job.work, JobWork::Janitor(_));
        if name.trim().is_empty()
            || job.description.trim().is_empty()
            || job.selection.is_empty() != janitor
            || job
                .selection
                .iter()
                .any(|key| !input.nodes.contains_key(key))
        {
            return Err(ControlError::Invalid(format!(
                "job {name} needs a description and a nonempty selection of snapshot nodes, \
                 or no selection for a janitor job"
            )));
        }
        if let Some(problem) = job.work.work_refusal(job) {
            return Err(ControlError::Invalid(format!("job {name} {problem}")));
        }
    }
    for (name, group) in &definitions.groups {
        let members: BTreeSet<String> = group.jobs.keys().cloned().collect();
        let dependencies = group_dependencies(
            (name, input),
            &definitions.jobs,
            (&members, &group.not_waited_for),
        )?;
        let selection: BTreeSet<String> = group
            .jobs
            .keys()
            .flat_map(|name| definitions.jobs[name].selection.iter().cloned())
            .collect();
        if name.trim().is_empty()
            || definitions.jobs.contains_key(name)
            || group.job.description.trim().is_empty()
            || group.job.selection != selection
            || group.jobs != dependencies.waits
            || group.not_waited_for != dependencies.not_waited_for
            || !group.job.settings.is_empty()
            || group
                .jobs
                .keys()
                .any(|member| !definitions.jobs[member].work.is_build())
        {
            return Err(ControlError::Invalid(format!(
                "job group {name} has invalid membership, selection or dependencies; only build jobs run in a job group"
            )));
        }
    }
    validate_triggers(&definitions.triggers, |key| {
        definitions.jobs.contains_key(key) || definitions.groups.contains_key(key)
    })?;
    validate_sensors(&definitions, input)?;
    Ok(definitions)
}

/// Refuses a job or group published with `pools`; stored snapshots keep reading it, new publications use the renamed key.
fn refuse_pools(input: &SnapshotInput) -> Result<(), ControlError> {
    for section in ["jobs", "groups"] {
        let entries = input
            .documents
            .get(section)
            .and_then(|value| value.as_object());
        for (name, entry) in entries.into_iter().flatten() {
            if entry.get("pools").is_some() {
                return Err(ControlError::Invalid(format!(
                    "Unknown field `{section}.{name}.pools`. Use `job_concurrency_limits` instead."
                )));
            }
        }
    }
    Ok(())
}
