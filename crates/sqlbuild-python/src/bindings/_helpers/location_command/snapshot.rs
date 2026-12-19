//! Location publication assembles catalog data and planner-owned local identities.

use crate::bindings::_helpers::janitor::janitor_retention::janitor_retention;
use crate::bindings::_helpers::location_command::snapshot_lineage::column_lineage_document;
use crate::bindings::_helpers::location_command::snapshot_variables::variables_document;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyRef, PyResult};
use pyo3::types::{PyDict, PyDictMethods};
use pyo3::{IntoPyObject, pyfunction};
use serde_json::{Value, json};
use sqlbuild_analysis::planner_scope::main::node_loads::node_loads;
use sqlbuild_orchestration::snapshots::constants::{JANITOR_DOCUMENT, VARIABLES_DOCUMENT};
use sqlbuild_orchestration::snapshots::models::SnapshotNode;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::orchestration_reads::main::environment_hash::environment_hash;
use sqlbuild_python_base::records::main::fields::field::field;
use sqlbuild_python_planner::planner_identity::main::direct_model_version_identities::direct_model_version_identities;
use sqlbuild_python_project::compiled_views::models::NativeProjectView;
use sqlbuild_python_project::planner_identity::main::execution_deps::execution_deps;
use sqlbuild_python_project::planner_scope::main::build_planner_scope::build_planner_scope;
use sqlbuild_python_project::planner_scope::main::project_graph::project_graph;
use sqlbuild_python_project::project_snapshot::main::compile_project_roles::compile_project_roles;
use sqlbuild_python_project::project_snapshot::main::planning_input::planning_input;
use sqlbuild_python_project::project_snapshot::models::NativeOrchestrationSnapshot;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Compile catalog nodes and identities in the location, never in the server; with `planning_only`, only what planning a job group reads.
#[pyfunction]
#[pyo3(signature = (project, metadata_json, project_dir, **options))]
pub(crate) fn build_orchestration_snapshot<'py>(
    project: PyRef<'py, NativeProjectView>,
    metadata_json: &str,
    project_dir: PathBuf,
    options: Option<Bound<'py, PyDict>>,
) -> PyResult<NativeOrchestrationSnapshot> {
    let arguments = KeywordArguments::read(
        project.py(),
        "build_orchestration_snapshot",
        options,
        (&["discovered_inputs"], &["planning_only"]),
    )?;
    let discovered = arguments.value("discovered_inputs")?;
    if arguments.flag("planning_only")? {
        let (input, _, _) = planning_input(
            &project,
            metadata_json,
            &project_dir,
            (&discovered, (true, false)),
        )?;
        return Ok(NativeOrchestrationSnapshot { input });
    }
    orchestration_snapshot(project, metadata_json, project_dir, (discovered, true))
}

/// Compile the snapshot from the project, its discovery and, when `declared`, its orchestration declarations.
pub(crate) fn orchestration_snapshot<'py>(
    project: PyRef<'py, NativeProjectView>,
    metadata_json: &str,
    project_dir: PathBuf,
    (discovered_inputs, declared): (Bound<'py, PyAny>, bool),
) -> PyResult<NativeOrchestrationSnapshot> {
    let py = project.py();
    let (mut input, graph, selected) = planning_input(
        &project,
        metadata_json,
        &project_dir,
        (&discovered_inputs, (declared, true)),
    )?;
    input.environment_hash = environment_hash(py, &project_dir, env!("CARGO_PKG_VERSION"))?;
    input = compile_project_roles(
        py,
        input,
        (&project_dir, graph.bind(py).get().graph(), &selected),
    )?;
    let (retention_days, direct_state_history_versions) = janitor_retention(
        (None, None),
        &field(&field(&discovered_inputs, "project_config")?, "janitor")?,
    )?;
    input.documents.insert(
        JANITOR_DOCUMENT.into(),
        json!({"retention_days": retention_days, "direct_state_history_versions": direct_state_history_versions}),
    );
    let project = project.into_pyobject(py)?;
    if let Some(lineage) = column_lineage_document(project.as_any())? {
        input.documents.insert("lineage".into(), lineage);
    }
    input.nodes = identity_nodes(project.as_any(), input.nodes)?;
    input.nodes = load_nodes(project.as_any(), input.nodes)?;
    if let Some(variables) = variables_document(
        (
            &field(&discovered_inputs, "project_config")?,
            &field(&discovered_inputs, "local_config")?,
        ),
        &input.target,
        &input.nodes,
    )? {
        input.documents.insert(VARIABLES_DOCUMENT.into(), variables);
    }
    Ok(NativeOrchestrationSnapshot { input })
}

fn identity_nodes(
    project: &Bound<'_, PyAny>,
    mut nodes: BTreeMap<String, SnapshotNode>,
) -> PyResult<BTreeMap<String, SnapshotNode>> {
    let py = project.py();
    let options = PyDict::new(py);
    options.set_item("project", project)?;
    let scope = build_planner_scope(py, Some(options))?;
    let dialect: Option<String> = field(project, "sql_analysis_dialect")?.extract()?;
    let identities = direct_model_version_identities(
        (&field(project, "functions")?, &scope),
        dialect.clone(),
        (
            &field(project, "seeds")?,
            &py.None().into_bound(py),
            &field(project, "hook_functions")?,
        ),
        &py.None().into_bound(py),
    )?;
    for node in nodes.values_mut() {
        let (hashes, with_dialect) = match node.kind.as_str() {
            "model" => ("model_local_hashes", true),
            "udf" | "table_fn" => ("function_local_hashes", false),
            "seed" => ("seed_version_hashes", false),
            _ => continue,
        };
        let name = node.definition["name"].as_str().unwrap_or_default();
        let hash: String = field(&identities, hashes)?.get_item(name)?.extract()?;
        node.definition["planner_identity"] = if with_dialect {
            json!({"local_hash": hash, "dialect": dialect})
        } else {
            json!({"local_hash": hash})
        };
    }
    Ok(nodes)
}

/// `loads` lists the source writers a loading build of the node plans beyond its compiled `deps`, absent when none.
fn load_nodes(
    project: &Bound<'_, PyAny>,
    mut nodes: BTreeMap<String, SnapshotNode>,
) -> PyResult<BTreeMap<String, SnapshotNode>> {
    for ((kind, name), writers) in node_loads(&project_graph(project)?, &execution_deps(project)?) {
        let Some(node) = nodes.get_mut(&format!("{kind}:{name}")) else {
            continue;
        };
        let deps: Vec<Value> = node
            .definition
            .get("deps")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let loads: Vec<String> = writers
            .into_iter()
            .map(|(kind, name)| format!("{kind}:{name}"))
            .filter(|key| !listed(&deps, key))
            .collect();
        if !loads.is_empty() {
            node.definition["loads"] = json!(loads);
        }
    }
    Ok(nodes)
}

/// Whether `key` is already one of the node's compiled `deps`.
fn listed(deps: &[Value], key: &str) -> bool {
    deps.iter().any(|dep| dep.as_str() == Some(key))
}
