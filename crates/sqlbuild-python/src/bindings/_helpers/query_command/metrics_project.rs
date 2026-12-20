//! The project's semantics, compiled in memory as `sqb compile --manifest` writes them to `target/semantic.json`.

use crate::bindings::_helpers::dbt_interop::reference_resolver::resolve_external_sql_reference_resolver;
use crate::bindings::_helpers::query_command::metrics::{EMPTY_SEMANTICS, SEMANTIC_PATH};
use crate::bindings::_helpers::query_command::project::{
    ProjectAdapter, ProjectInputs, project_adapter,
};
use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_compile::compile_driver::main::setup::build_project_graph::build_project_graph;
use sqlbuild_python_compile::compile_driver::models::CompiledProjectRequest;
use sqlbuild_python_compile::manifest::main::semantic_text::semantic_text;
use sqlmetric::project::errors::LoadError;
use sqlmetric::project::models::LoadedProject;
use std::path::Path;

/// The project at `project_dir` with its adapter, and its semantics compiled for `selected_target` with `cli_vars` and read by SQLMetric; nothing is written to `target/`.
pub(crate) fn loaded_project<'py>(
    py: Python<'py>,
    project_dir: Bound<'py, PyAny>,
    (cli_vars, selected_target): (Bound<'py, PyAny>, Option<String>),
) -> PyResult<(ProjectAdapter<'py>, Result<LoadedProject, LoadError>)> {
    let project: ProjectAdapter<'py> =
        project_adapter(py, Some(project_dir), ProjectInputs::Discovered)?;
    let resolver: Bound<'py, PyAny> = resolve_external_sql_reference_resolver(
        project.project_dir.clone(),
        project.discovered.clone(),
    )?;
    let graph: Bound<'py, PyAny> = build_project_graph(
        py,
        CompiledProjectRequest {
            selected_target,
            cli_vars: cli_vars.unbind(),
            external_sql_reference_resolver: resolver.unbind(),
            ..CompiledProjectRequest::of(&project.discovered, &project.adapter)?
        },
    )?;
    let text: Option<String> =
        semantic_text(&native_field(&graph, "project")?, &project.discovered)?;
    let loaded = sqlmetric::read_sqlbuild(
        text.as_deref().unwrap_or(EMPTY_SEMANTICS),
        Path::new(SEMANTIC_PATH),
    );
    Ok((project, loaded))
}
