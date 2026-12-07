//! Compile project roles. A selector that selects a loader also grants its `loader:` node, which the snapshot publishes beside the source the loader writes.

use crate::graph::constants::LOADER_KIND;
use crate::graph::models::ProjectSelection;
use crate::project_snapshot::_helpers::snapshot::snapshot_roles::ROLES_FILE;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::{PyResult, Python};
use sqlbuild_analysis::graph::models::ProjectGraph;
use sqlbuild_analysis::python_selection::main::resolve_python_sql_nodes::resolve_python_sql_nodes;
use sqlbuild_analysis::python_selection::models::{PythonSelectionGraph, RunSelection};
use sqlbuild_orchestration::authorization::main::roles::compile_roles::compile_roles;
use sqlbuild_orchestration::snapshots::models::SnapshotInput;
use sqlbuild_python_base::native_host::main::write_console::write_console;
use std::collections::HashSet;
use std::path::Path;

/// Compile project roles.
pub fn compile_project_roles(
    py: Python<'_>,
    mut input: SnapshotInput,
    (project_dir, graph, selected): (&Path, &ProjectGraph, &ProjectSelection),
) -> PyResult<SnapshotInput> {
    let path = project_dir.join(ROLES_FILE);
    if !path.is_file() {
        return Ok(input);
    }
    if input.documents.contains_key("roles") {
        return Err(PyValueError::new_err(
            "roles.toml cannot overwrite a snapshot roles document",
        ));
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|error| PyValueError::new_err(format!("roles.toml: {error}")))?;
    let (document, warnings) = compile_roles(&text, |selector| {
        let tokens: Vec<String> = selector.split_whitespace().map(str::to_owned).collect();
        let selection =
            resolve_python_sql_nodes(selected.sql(graph), &selected.nodes, &tokens, &[]);
        let loaders = selection
            .as_ref()
            .map(|selection| loader_keys(selection, &selected.nodes))
            .unwrap_or_default();
        let mut keys = selected.keys(selection)?;
        keys.extend(loaders);
        Ok(keys)
    })
    .map_err(PyValueError::new_err)?;
    for warning in warnings {
        write_console(py, "stderr", &format!("Warning: {warning}\n"))?;
    }
    input.documents.insert("roles".into(), document);
    Ok(input)
}

/// The `loader:` keys of the loaders in a selection.
fn loader_keys(selection: &RunSelection, nodes: &PythonSelectionGraph) -> Vec<String> {
    let loaders: HashSet<&str> = nodes
        .nodes
        .iter()
        .filter(|node| node.kind == LOADER_KIND)
        .map(|node| node.name.as_str())
        .collect();
    selection
        .python_node_names
        .iter()
        .filter(|name| loaders.contains(name.as_str()))
        .map(|name| format!("{LOADER_KIND}:{name}"))
        .collect()
}
