//! Build one compiled project with adapter defaults and target validation applied.

use crate::compile_driver::_helpers::setup::project::compiled_project;
use crate::compile_driver::models::CompiledProjectRequest;
use pyo3::prelude::{Bound, PyAny, PyResult, Python};

/// Build one compiled project with adapter defaults and target validation applied.
pub fn build_compiled_project(
    py: Python<'_>,
    request: CompiledProjectRequest,
) -> PyResult<Bound<'_, PyAny>> {
    compiled_project(py, request)
}
