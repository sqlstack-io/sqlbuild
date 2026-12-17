//! Format build command execution results as JSON.

use crate::result_output::_helpers::results::documents::build_json;
use crate::result_output::models::BuildJsonOptions;
use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_host::models::BuildExecutionResult;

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
