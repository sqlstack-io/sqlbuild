//! Build the static dependency graph for a compiled project.

use crate::compile_driver::_helpers::setup::project::GRAPH_OPTIONAL;
use crate::compile_driver::_helpers::setup::project::compiled_project_graph;
use crate::compile_driver::_helpers::setup::project::py_bool;
use crate::compile_driver::_helpers::setup::project::selected_graph;
use crate::compile_driver::models::CompiledProjectRequest;
use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::PyDict;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::compile_driver::constants::PROJECT_GRAPHS;
use sqlbuild_python_base::compile_driver::main::count_stage::count_stage;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::types::RecordId;

/// Build the static dependency graph for `request`'s compiled project, reading its analysis cache.
pub fn build_project_graph(
    py: Python<'_>,
    request: CompiledProjectRequest,
) -> PyResult<Bound<'_, PyAny>> {
    count_stage(py, PROJECT_GRAPHS, 1)?;
    let request: CompiledProjectRequest = CompiledProjectRequest {
        analysis_selection: analysis_selection(py, false)?.unbind(),
        ..request
    };
    compiled_project_graph(py, request, &py.None().into_bound(py))
}

/// Build the static dependency graph for a compiled project.
#[pyfunction]
#[pyo3(name = "build_project_graph", signature = (**options))]
pub(crate) fn build_project_graph_keywords<'py>(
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
    let selection: Bound<'py, PyAny> = analysis_selection(py, arguments.flag("no_cache")?)?;
    selected_graph(&arguments, selection)
}

/// The analysis selection of a whole-project graph.
fn analysis_selection(py: Python<'_>, no_cache: bool) -> PyResult<Bound<'_, PyAny>> {
    new_record_with(
        py,
        RecordId::CompileAnalysisSelection,
        &[("no_cache", py_bool(py, no_cache))],
    )
}
