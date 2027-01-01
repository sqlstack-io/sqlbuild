//! `sqb dag`: build the project graph and print its JSON or a one-line summary.

use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::PyDict;
use sqlbuild_core::query_command::main::render_dag_summary::render_dag_summary;
use sqlbuild_python_base::build_progress::main::terminal::write::write;
use sqlbuild_python_base::python_entry;

use crate::bindings::_helpers::dbt_interop::reference_resolver::resolve_external_sql_reference_resolver;
use crate::bindings::_helpers::query_command::project::{
    ProjectAdapter, ProjectInputs, project_adapter,
};
use dagnet_python::bindings::models::KeywordArguments;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_compile::compile_driver::main::setup::build_project_graph::build_project_graph;
use sqlbuild_python_compile::compile_driver::models::CompiledProjectRequest;
use sqlbuild_python_compile::dag_artifact::main::build_dag_json::build_dag_json;
use sqlbuild_python_project::graph::main::python_nodes::python_node_graph::python_node_graph;

fn array_length(document: &serde_json::Value, key: &str) -> PyResult<usize> {
    document
        .get(key)
        .and_then(serde_json::Value::as_array)
        .map(Vec::len)
        .ok_or_else(|| PyValueError::new_err(format!("DAG JSON has no '{key}' list")))
}

/// Run one `sqb dag` invocation.
#[python_entry("run_dag_command", signature = (**options))]
pub(crate) fn run_dag_command<'py>(
    py: Python<'py>,
    options: Option<Bound<'py, PyDict>>,
) -> PyResult<i32> {
    let arguments: KeywordArguments<'py> = KeywordArguments::read(
        py,
        "run_dag_command",
        options,
        (
            &["project_dir"],
            &["no_sql_validation", "json_output", "cli_vars"],
        ),
    )?;
    let project_dir: Option<Bound<'py, PyAny>> = Some(arguments.value("project_dir")?);
    let no_sql_validation: bool = arguments.flag("no_sql_validation")?;
    let json_output: bool = arguments.flag("json_output")?;
    let cli_vars: Bound<'py, PyAny> = arguments.value("cli_vars")?;
    let ProjectAdapter {
        project_dir,
        discovered,
        adapter,
    } = project_adapter(py, project_dir, ProjectInputs::Discovered)?;
    let resolver: Bound<'py, PyAny> =
        resolve_external_sql_reference_resolver(project_dir, discovered.clone())?;
    let graph: Bound<'py, PyAny> = build_project_graph(
        py,
        CompiledProjectRequest {
            no_sql_validation,
            cli_vars: cli_vars.unbind(),
            external_sql_reference_resolver: resolver.unbind(),
            ..CompiledProjectRequest::of(&discovered, &adapter)?
        },
    )?;
    let python_graph: Bound<'py, PyAny> = python_node_graph(&discovered)?;
    let dag_json: String = build_dag_json(
        &graph,
        &native_field(&native_field(&discovered, "project_config")?, "name")?
            .extract::<String>()?,
        Some(&python_graph),
    )?;
    let stdout = py.import("sys")?.getattr("stdout")?;
    if json_output {
        const CHUNK: usize = 64 * 1024;
        let mut remaining = dag_json.as_str();
        while !remaining.is_empty() {
            let (chunk, rest) = remaining.split_at(remaining.floor_char_boundary(CHUNK));
            write(&stdout, chunk)?;
            remaining = rest;
        }
        write(&stdout, "\n")?;
        return Ok(0);
    }
    let document: serde_json::Value = serde_json::from_str(&dag_json)
        .map_err(|error| PyValueError::new_err(error.to_string()))?;
    let rendered = render_dag_summary((
        array_length(&document, "nodes")?,
        array_length(&document, "edges")?,
        array_length(&document, "checks")?,
    ));
    write(&stdout, &rendered)?;
    Ok(0)
}
