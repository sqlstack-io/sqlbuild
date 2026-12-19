//! What planning reads from a snapshot, as one JSON document, so a local group build and a server plan can be shown to read the same thing.

use serde_json::{Value, json};
use sqlbuild_orchestration::declarations::main::definitions::snapshot_definitions::snapshot_definitions;
use sqlbuild_orchestration::runs::main::requests::published_planner_inputs::published_planner_inputs;
use sqlbuild_orchestration::snapshots::models::SnapshotInput;

/// The selector resources and published jobs of `input`, in a stable order, or why its declarations don't decode.
pub(crate) fn planner_inputs_document(input: &SnapshotInput) -> Result<Value, String> {
    let definitions = snapshot_definitions(input).map_err(|error| error.to_string())?;
    let (resources, jobs) = published_planner_inputs(&input.nodes, definitions);
    let resources: Vec<Value> = resources
        .into_iter()
        .map(|resource| {
            json!({
                "key": resource.key,
                "deps": resource.deps,
                "tags": resource.tags,
                "folder": resource.folder,
                "loader": resource.loader,
            })
        })
        .collect();
    Ok(json!({
        "resources": resources,
        "jobs": {
            "selections": jobs.selections,
            "groups": jobs.groups,
            "settings": jobs.settings,
            "written": jobs.written,
            "files": jobs.files,
        },
    }))
}
