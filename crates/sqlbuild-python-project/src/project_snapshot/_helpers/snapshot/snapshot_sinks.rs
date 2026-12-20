//! A project's model sinks as snapshot nodes, each downstream of its model, so a published job that selects a model can also select its sinks.

use std::collections::BTreeMap;

use pyo3::prelude::{PyAnyMethods, PyResult, Python};
use serde_json::json;
use sqlbuild_orchestration::snapshots::models::SnapshotNode;

use crate::compiled_views::models::NativeProjectView;
use crate::graph::constants::{MODEL_RESOURCE, SINK_RESOURCE};
use crate::graph::main::project::model_sinks::model_sinks;
use crate::project_snapshot::_helpers::snapshot::snapshot_project::insert_node;

/// `nodes` with a `sink:<model>.<sink>` node for each sink each of `project`'s models lists, as the selector graph keys it.
pub(crate) fn sink_nodes(
    py: Python<'_>,
    project: &NativeProjectView,
    mut nodes: BTreeMap<String, SnapshotNode>,
) -> PyResult<BTreeMap<String, SnapshotNode>> {
    for model in project.models(py).bind(py).try_iter()? {
        for (model, entry) in model_sinks(&model?)? {
            let name: String = format!("{model}.{}", entry.sink);
            nodes = insert_node(
                nodes,
                format!("{SINK_RESOURCE}:{name}"),
                SnapshotNode {
                    kind: SINK_RESOURCE.into(),
                    definition: json!({
                        "name": name,
                        "model": model,
                        "sink": entry.sink,
                        "targets": entry.targets,
                        "full_refresh": entry.full_refresh,
                        "deps": [format!("{MODEL_RESOURCE}:{model}")],
                    }),
                    raw_sql: None,
                    compiled_sql: None,
                    python_source: None,
                },
            )?;
        }
    }
    Ok(nodes)
}
