//! The Python entries for `build_compiled_project` and `build_project_graph`.

use crate::compile_driver::_helpers::setup::project::GRAPH_OPTIONAL;
use crate::compile_driver::_helpers::setup::project::py_bool;
use crate::compile_driver::_helpers::setup::project::selected_graph;
use crate::compile_driver::main::setup::build_compiled_project::build_compiled_project;
use crate::compile_driver::models::CompiledProjectRequest;
use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::PyDict;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::compile_driver::constants::PROJECT_GRAPHS;
use sqlbuild_python_base::compile_driver::main::count_stage::count_stage;
use sqlbuild_python_base::python_entry;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::types::RecordId;

const BUILD_COMPILED_PROJECT_OPTIONS: (&[&str], &[&str]) = (
    &["discovered_inputs", "adapter"],
    &[
        "selected_target",
        "no_sql_validation",
        "skip_column_inference",
        "column_lineage_mode",
        "cli_vars",
        "external_sql_reference_resolver",
        "resolved_connection",
        "analysis_selection",
        "source_lexical_syntax",
    ],
);

/// Build one compiled project with adapter defaults and target validation applied.
#[python_entry("build_compiled_project", keywords = BUILD_COMPILED_PROJECT_OPTIONS)]
fn build_compiled_project_keywords<'py>(
    py: pyo3::Python<'py>,
    arguments: KeywordArguments<'py>,
) -> PyResult<Bound<'py, PyAny>> {
    build_compiled_project(py, CompiledProjectRequest::read(&arguments)?)
}

/// Build the static dependency graph for a compiled project.
#[python_entry]
#[pyfunction]
#[pyo3(name = "build_project_graph", signature = (**options))]
fn build_project_graph_keywords<'py>(
    py: Python<'py>,
    options: Option<Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    count_stage(py, PROJECT_GRAPHS, 1)?;
    let mut optional: Vec<&str> = GRAPH_OPTIONAL.to_vec();
    optional.push("no_cache");
    let arguments: KeywordArguments<'py> = KeywordArguments::read(
        py,
        "build_project_graph",
        options,
        (&["discovered_inputs", "adapter"], &optional),
    )?;
    let selection: Bound<'py, PyAny> = new_record_with(
        py,
        RecordId::CompileAnalysisSelection,
        &[("no_cache", py_bool(py, arguments.flag("no_cache")?))],
    )?;
    selected_graph(&arguments, selection)
}
