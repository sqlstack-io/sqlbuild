//! A snapshot's nodes and orchestration declarations: what planning a job group reads, and what a publication starts from.

use std::collections::BTreeMap;
use std::path::Path;

use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, IntoPyObject, Py, PyAny, PyAnyMethods, PyRef, PyResult};
use serde_json::json;
use sqlbuild_core::models::DiagnosticSeverity;
use sqlbuild_discovery::orchestration_files::models::OrchestrationInventory;
use sqlbuild_discovery::project_validation::main::validate_orchestration_names::validate_orchestration_names;
use sqlbuild_orchestration::discovered_sets::constants::{
    DISCOVERED_ASSETS_DOCUMENT, DISCOVERED_DOCUMENT,
};
use sqlbuild_orchestration::snapshots::models::{SnapshotInput, SnapshotNode};
use sqlbuild_python_base::records::main::fields::field::field;
use sqlbuild_python_front::command_runtime::main::published_concurrency::published_concurrency;
use sqlbuild_python_front::discovered_sets::main::for_each_assets::for_each_assets;
use sqlbuild_python_front::discovered_sets::main::used_discovered_sets::used_discovered_sets;
use sqlbuild_python_front::discovery::main::project::named_node_rows::named_node_rows;
use sqlbuild_python_front::discovery::main::project::project_facts::project_facts;
use sqlbuild_python_front::discovery::main::project::validation_error::validation_error;
use sqlbuild_python_front::discovery::main::sources::orchestration_declarations::orchestration_declarations;

use crate::compiled_views::models::NativeProjectView;
use crate::graph::models::{NativeProjectGraph, ProjectSelection};
use crate::project_snapshot::main::_compile_declarations::compile_declarations;
use crate::project_snapshot::main::_model_nodes::model_nodes;
use crate::project_snapshot::main::_providers_document::providers_document;
use crate::project_snapshot::main::_resource_nodes::resource_nodes;
use crate::project_snapshot::main::python_declarations::python_declarations;

/// The snapshot's nodes and declarations, without the documents and identities only a publication reads; planning a job group over it resolves the same resources and jobs as over the full snapshot.
pub(crate) fn planning_input<'py>(
    project: &PyRef<'py, NativeProjectView>,
    metadata_json: &str,
    project_dir: &Path,
    (discovered_inputs, (declared, imports)): (&Bound<'py, PyAny>, (bool, bool)),
) -> PyResult<(SnapshotInput, Py<NativeProjectGraph>, ProjectSelection)> {
    let py = project.py();
    let mut input: SnapshotInput = serde_json::from_str(metadata_json)
        .map_err(|error| PyValueError::new_err(error.to_string()))?;
    if !input.nodes.is_empty() {
        return Err(PyValueError::new_err(
            "snapshot nodes must come from the compiled project",
        ));
    }
    if project
        .effective_target_name()
        .is_some_and(|target| target != input.target)
    {
        return Err(PyValueError::new_err(
            "snapshot target differs from the compiled project",
        ));
    }
    for diagnostic in project.diagnostics(py).bind(py).try_iter()? {
        let severity: String = field(&field(&diagnostic?, "severity")?, "value")?.extract()?;
        if severity == DiagnosticSeverity::Error.as_str() {
            return Err(PyValueError::new_err(
                "cannot publish a project with compiler errors",
            ));
        }
    }
    input.sqb_version = env!("CARGO_PKG_VERSION").into();
    let owner = project.owner().bind(py).borrow();
    let (nodes, columns) = model_nodes(py, project, &owner, input.nodes)?;
    input.nodes = nodes;
    if !columns.is_empty() {
        input
            .documents
            .insert("columns".into(), serde_json::Value::Object(columns));
    }
    input.nodes = resource_nodes(py, project, &owner, input.nodes)?;
    drop(owner);
    let selected = ProjectSelection::new(project.into_pyobject(py)?.as_any(), discovered_inputs)?;
    input.nodes = python_nodes(&selected, input.nodes)?;
    if let Some(providers) = providers_document(discovered_inputs, &input.nodes)? {
        input.documents.insert("providers".into(), providers);
    }
    let sets = used_discovered_sets();
    if !sets.is_empty() {
        let document = serde_json::to_value(&sets)
            .map_err(|error| PyValueError::new_err(error.to_string()))?;
        input.documents.insert(DISCOVERED_DOCUMENT.into(), document);
        input.documents.insert(
            DISCOVERED_ASSETS_DOCUMENT.into(),
            json!(for_each_assets(discovered_inputs)?),
        );
    }
    let graph = project.lineage_graph(py)?;
    let inventory = if declared {
        orchestration_declarations(project_dir.to_path_buf().into_pyobject(py)?.as_any())?
    } else {
        OrchestrationInventory::default()
    };
    if !inventory.is_empty() {
        let mut facts = project_facts(py, discovered_inputs, named_node_rows(discovered_inputs)?)?;
        facts.orchestration = inventory.names();
        validate_orchestration_names(&facts).map_err(|failure| validation_error(py, failure))?;
        let inventory = if imports {
            inventory
        } else {
            OrchestrationInventory {
                calendars: Vec::new(),
                sensors: Vec::new(),
                modules: Vec::new(),
                ..inventory
            }
        };
        let declarations = python_declarations(py, project_dir, &inventory)?;
        let concurrency = published_concurrency(
            &discovered_inputs,
            project.effective_target_name().as_deref(),
        )?;
        input = compile_declarations(
            py,
            input,
            (
                (project_dir, graph.bind(py).get().graph(), &selected),
                (
                    concurrency,
                    (
                        discovered_inputs,
                        project.effective_target_name().as_deref(),
                    ),
                ),
            ),
            (&inventory, declarations),
        )?;
    }
    Ok((input, graph, selected))
}

/// Python nodes publish their `deps` and tags, and each intermediate loader publishes the source it writes, so the server orders, selects and grants them as the CLI does.
fn python_nodes(
    selected: &ProjectSelection,
    mut nodes: BTreeMap<String, SnapshotNode>,
) -> PyResult<BTreeMap<String, SnapshotNode>> {
    let graph = &selected.nodes;
    let mut tags: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (tag, names) in &graph.tags {
        for name in names {
            tags.entry(name.as_str()).or_default().push(tag.as_str());
        }
    }
    let mut outputs: Vec<(String, SnapshotNode)> = Vec::new();
    for (node, (key, deps)) in graph.nodes.iter().zip(selected.node_deps()) {
        let Some(published) = nodes.get_mut(&key) else {
            return Err(PyValueError::new_err(format!(
                "Python node {key} is missing from the snapshot"
            )));
        };
        published.definition["deps"] = json!(deps);
        if let Some(sets) = selected.set_dependencies(&node.name) {
            published.definition["set_dependencies"] = sets;
        }
        published.definition["tags"] =
            json!(tags.get(node.name.as_str()).cloned().unwrap_or_default());
        if let Some(source) = selected.intermediate_source(&node.kind, &node.name) {
            let mut definition = json!({
                "name": node.name,
                "entry": {"loader": node.name},
                "intermediate_loader": true,
                "deps": [key],
            });
            if let Some(path) = published.definition.get("path") {
                definition["path"] = path.clone();
            }
            outputs.push((
                source,
                SnapshotNode {
                    kind: "source".into(),
                    definition,
                    raw_sql: None,
                    compiled_sql: None,
                    python_source: None,
                },
            ));
        }
    }
    for (key, node) in outputs {
        if nodes.insert(key.clone(), node).is_some() {
            return Err(PyValueError::new_err(format!(
                "intermediate loader {key} collides with a published node"
            )));
        }
    }
    Ok(nodes)
}
