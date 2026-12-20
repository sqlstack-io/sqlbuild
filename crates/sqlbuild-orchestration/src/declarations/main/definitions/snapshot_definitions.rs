//! Validate resolved declarations before acquiring the snapshot publication lock.

use std::collections::BTreeSet;

use crate::declarations::_helpers::documents::{decode_definitions, limits_and_reasons};
use crate::declarations::main::groups::group_dependencies::group_dependencies;
use crate::declarations::models::{Definitions, JobWork};
use crate::sensors::main::validate_sensors::validate_sensors;
use crate::snapshots::models::SnapshotInput;
use dagnet_control::scheduler::constants::MAX_TICKS_PER_BATCH;
use dagnet_control::scheduler::main::parse_cron::parse_cron;
use dagnet_control::scheduler::models::Schedule;
use dagnet_store::store::errors::ControlError;

/// Names, references and resolved selections are checked again at the native trust boundary.
pub fn snapshot_definitions(input: &SnapshotInput) -> Result<Definitions, ControlError> {
    let definitions = decode_definitions(&input.documents).map_err(ControlError::Invalid)?;
    limits_and_reasons(&definitions, input)?;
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
        if let Some(problem) = job.work_refusal() {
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
    for (name, trigger) in &definitions.triggers {
        if name.trim().is_empty()
            || trigger.description.trim().is_empty()
            || (!definitions.jobs.contains_key(&trigger.job_key)
                && !definitions.groups.contains_key(&trigger.job_key))
        {
            return Err(ControlError::Invalid(format!(
                "trigger {name} needs a description and a known job"
            )));
        }
        match &trigger.schedule {
            Schedule::Cron {
                expression,
                timezone,
            } => {
                parse_cron(expression, timezone)?;
            }
            Schedule::Calendar { times, .. } if times.len() > MAX_TICKS_PER_BATCH => {
                return Err(ControlError::Invalid(format!(
                    "calendar {name} exceeds {MAX_TICKS_PER_BATCH} upcoming times"
                )));
            }
            Schedule::Calendar { .. } => {}
        }
    }
    validate_sensors(&definitions, input)?;
    Ok(definitions)
}
