//! Build the static dependency graph for a compiled project.

use crate::compile_driver::_helpers::setup::project::compiled_project_graph;
use crate::compile_driver::_helpers::setup::project::py_bool;
use crate::compile_driver::models::CompiledProjectRequest;
use pyo3::prelude::{Bound, PyAny, PyResult, Python};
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
        analysis_selection: new_record_with(
            py,
            RecordId::CompileAnalysisSelection,
            &[("no_cache", py_bool(py, false))],
        )?
        .unbind(),
        ..request
    };
    compiled_project_graph(py, request, &py.None().into_bound(py))
}
