//! Each load as a snapshot node: its settings, the sources it fills, what it runs after and its fingerprint.

use std::collections::{BTreeMap, HashMap};

use pyo3::prelude::{PyAnyMethods, PyResult, Python};
use serde_json::json;
use sqlbuild_orchestration::snapshots::models::SnapshotNode;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

use crate::compiled_project::main::plain_value::plain_value;
use crate::compiled_views::models::NativeProjectView;
use crate::graph::main::nodes::native_keys::native_keys;
use crate::project_snapshot::_helpers::snapshot::relative_path::relative_path;
use crate::project_snapshot::_helpers::snapshot::snapshot_project::dependency_keys;
use crate::project_snapshot::_helpers::snapshot::snapshot_project::insert_node;

/// `nodes` with a `load:<name>` node for each load the project compiles.
pub(crate) fn load_nodes(
    py: Python<'_>,
    project: &NativeProjectView,
    mut nodes: BTreeMap<String, SnapshotNode>,
) -> PyResult<BTreeMap<String, SnapshotNode>> {
    let python_keys: HashMap<String, String> = python_node_keys(py, project)?;
    for load in project.loads(py)?.try_iter()? {
        let load = load?;
        let name: String = native_field(&load, "name")?.extract()?;
        let sources: Vec<String> = native_field(&load, "sources")?.extract()?;
        let mut deps: Vec<String> = dependency_keys(&native_keys(&native_field(&load, "deps")?)?);
        let python_deps: Vec<String> = native_field(&load, "python_deps")?.extract()?;
        deps.extend(
            python_deps
                .iter()
                .filter_map(|dep| python_keys.get(dep).cloned()),
        );
        nodes = insert_node(
            nodes,
            format!("load:{name}"),
            SnapshotNode {
                kind: "load".into(),
                definition: json!({
                    "name": name,
                    "path": relative_path(&load)?,
                    "settings": plain_value(&native_field(&load, "settings")?)?,
                    "sources": sources,
                    "fingerprint": native_field(&load, "fingerprint")?.extract::<String>()?,
                    "deps": deps,
                }),
                raw_sql: None,
                compiled_sql: None,
                python_source: None,
            },
        )?;
    }
    Ok(nodes)
}

/// Each published asset's and loader's name, with its snapshot key, such as `asset:export_orders`.
fn python_node_keys(
    py: Python<'_>,
    project: &NativeProjectView,
) -> PyResult<HashMap<String, String>> {
    let mut keys: HashMap<String, String> = project
        .python_execution_inputs()
        .into_keys()
        .filter_map(|key| Some((key.split_once(':')?.1.to_owned(), key)))
        .collect();
    for loader in project.loader_functions(py).bind(py).try_iter()? {
        let name: String = native_field(&loader?, "name")?.extract()?;
        keys.insert(name.clone(), format!("loader:{name}"));
    }
    Ok(keys)
}
