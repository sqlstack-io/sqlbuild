//! Format build command execution results as JSON.

use crate::result_output::_helpers::results::documents::BUILD_OPTIONS;
pub use crate::result_output::_helpers::results::documents::BuildJsonOptions;
use crate::result_output::_helpers::results::documents::build_json;
use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::PyDict;
use sqlbuild_host::models::BuildExecutionResult;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::native_host::types::ReadResult;

/// Format build command execution results as JSON.
pub fn format_build_execution_json<'py>(
    py: Python<'py>,
    result: &BuildExecutionResult<Bound<'py, PyAny>>,
    options: &BuildJsonOptions<'py>,
) -> PyResult<String> {
    build_json(py, options, result, Vec::new())
}

/// Python entry for `format_build_execution_json`.
#[pyfunction]
#[pyo3(name = "format_build_execution_json", signature = (**options))]
pub fn format_build_execution_json_keywords<'py>(
    py: Python<'py>,
    options: Option<Bound<'py, PyDict>>,
) -> PyResult<String> {
    let arguments: KeywordArguments<'py> =
        KeywordArguments::read(py, "format_build_execution_json", options, BUILD_OPTIONS)?;
    let result = BuildExecutionResult::read(&arguments.value("result")?)?;
    format_build_execution_json(py, &result, &BuildJsonOptions::read(&arguments)?)
}
