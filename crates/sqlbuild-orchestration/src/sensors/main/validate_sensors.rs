//! Native publication validates every sensor before any snapshot pointer moves.

use crate::declarations::models::Definitions;
use crate::sensors::constants::SOURCE_NODE_KIND;
use crate::sensors::main::sensor_setting_error::sensor_setting_error;
use crate::sensors::models::{SensorCondition, SensorDefinition};
use crate::snapshots::models::SnapshotInput;
use dagnet_store::store::errors::ControlError;

pub(crate) fn validate_sensors(
    definitions: &Definitions,
    input: &SnapshotInput,
) -> Result<(), ControlError> {
    for (name, sensor) in &definitions.sensors {
        if let Some(error) = sensor_setting_error(name, sensor) {
            return Err(ControlError::Invalid(error));
        }
        let valid_condition = sensor
            .when
            .as_ref()
            .is_none_or(|condition| valid_condition(definitions, input, condition));
        if name.trim().is_empty()
            || sensor.description.trim().is_empty()
            || !valid_function(sensor)
            || !valid_condition
        {
            return Err(ControlError::Invalid(format!(
                "sensor {name} needs a description, a function and nonempty event kinds; run_event must name a known job or group, executed_successfully nonempty nodes it selects, and scopes a nonempty list for a group only; node_event and check_event must select nonempty snapshot nodes; source_new_data and source_stale must select nonempty snapshot sources"
            )));
        }
    }
    Ok(())
}

fn valid_function(sensor: &SensorDefinition) -> bool {
    !sensor.function.trim().is_empty() && !sensor.code_hash.is_empty()
}

fn valid_condition(
    definitions: &Definitions,
    input: &SnapshotInput,
    condition: &SensorCondition,
) -> bool {
    match condition {
        SensorCondition::PlatformEvent { kinds } => !kinds.is_empty(),
        SensorCondition::NodeEvent { selection, kinds } => {
            !kinds.is_empty()
                && !selection.is_empty()
                && selection.iter().all(|key| input.nodes.contains_key(key))
        }
        SensorCondition::CheckEvent { selection, kinds } => {
            !kinds.is_empty()
                && !selection.is_empty()
                && selection.iter().all(|key| input.nodes.contains_key(key))
        }
        SensorCondition::SourceNewData { selection }
        | SensorCondition::SourceStale { selection, .. } => {
            !selection.is_empty()
                && selection.iter().all(|key| {
                    input
                        .nodes
                        .get(key)
                        .is_some_and(|node| node.kind == SOURCE_NODE_KIND)
                })
        }
        SensorCondition::RunEvent {
            job_key,
            kinds,
            executed_successfully,
            scopes,
        } => {
            !kinds.is_empty()
                && scopes.as_ref().is_none_or(|scopes| {
                    !scopes.is_empty() && definitions.groups.contains_key(job_key)
                })
                && definitions
                    .jobs
                    .get(job_key)
                    .or_else(|| definitions.groups.get(job_key).map(|group| &group.job))
                    .is_some_and(|source| {
                        executed_successfully.as_ref().is_none_or(|nodes| {
                            !nodes.is_empty() && nodes.is_subset(&source.selection)
                        })
                    })
        }
    }
}
