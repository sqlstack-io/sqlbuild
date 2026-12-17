//! Format build command execution results as JSON.

use crate::result_output::_helpers::results::documents::BUILD_OPTIONS;
use crate::result_output::_helpers::results::documents::{build_json, read_build_json};
use crate::result_output::models::BuildJsonOptions;
use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::PyDict;
use sqlbuild_host::models::BuildExecutionResult;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::native_host::types::ReadResult;

/// Format build command execution results as JSON, with the plan, the Python node and check results, and the run ID and cost (`None` when not given).
pub fn format_build_execution_json<'py>(
    result: &BuildExecutionResult<Bound<'py, PyAny>>,
    options: &BuildJsonOptions,
    inputs: (
        Bound<'py, PyAny>,
        (Option<Bound<'py, PyAny>>, Option<Bound<'py, PyAny>>),
        (Option<Bound<'py, PyAny>>, Option<Bound<'py, PyAny>>),
    ),
) -> PyResult<String> {
    build_json(options, &inputs, result, Vec::new())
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
    let (options, inputs) = read_build_json(&arguments)?;
    format_build_execution_json(&result, &options, inputs)
}
