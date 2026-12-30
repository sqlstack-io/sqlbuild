//! Refuse execution when a worker's local compilation differs from the pinned publication.

use crate::runs::models::RunExecution;
use crate::snapshots::main::reads::node_hashes::node_hashes;
use crate::snapshots::models::SnapshotInput;
use dagnet_store::store::errors::ControlError;

/// Display documents and publication generations are not execution inputs.
pub fn verify_execution(
    input: &SnapshotInput,
    expected: &RunExecution,
) -> Result<(), ControlError> {
    let request = &expected.claim.request;
    if input.location_id != request.location_id || input.target != request.target {
        return Err(ControlError::Invalid(
            "run process location or target differs from the pinned run".into(),
        ));
    }
    if input.image_id != request.image_id {
        return Err(ControlError::Invalid(
            "run process image differs from the pinned run".into(),
        ));
    }
    if input.environment_hash != expected.environment_hash {
        return Err(ControlError::Invalid(
            "run process environment differs from the pinned snapshot".into(),
        ));
    }
    if input.sqb_version != expected.sqb_version {
        return Err(ControlError::Invalid(
            "run process SQLBuild version differs from the pinned snapshot".into(),
        ));
    }
    let hashes = node_hashes(input)?;
    if let Some(key) = hashes
        .keys()
        .find(|key| !expected.node_hashes.contains_key(*key))
    {
        return Err(ControlError::Invalid(format!(
            "run process node set differs from the pinned snapshot: {key} is not in it"
        )));
    }
    if let Some(key) = expected
        .node_hashes
        .keys()
        .find(|key| !hashes.contains_key(*key))
    {
        return Err(ControlError::Invalid(format!(
            "run process node set differs from the pinned snapshot: {key} is missing"
        )));
    }
    if let Some(key) = hashes
        .iter()
        .find(|(key, hash)| expected.node_hashes.get(*key) != Some(*hash))
        .map(|(key, _)| key)
    {
        return Err(ControlError::Invalid(format!(
            "run process node content differs from the pinned snapshot: {key}"
        )));
    }
    Ok(())
}
