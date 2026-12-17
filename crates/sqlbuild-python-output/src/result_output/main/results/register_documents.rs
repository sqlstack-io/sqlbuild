//! Register the documents functions and classes.

use crate::result_output::_helpers::results::documents::BUILD_OPTIONS;
use crate::result_output::_helpers::results::documents::format_audit_execution_json;
use crate::result_output::_helpers::results::documents::format_degradable_build_execution_json;
use crate::result_output::_helpers::results::documents::format_scenario_execution_json;
use crate::result_output::_helpers::results::documents::format_test_execution_json;
use crate::result_output::_helpers::results::documents::read_build_json;
use crate::result_output::main::results::format_build_execution_json::format_build_execution_json;
use crate::result_output::main::results::format_clone_execution_json::format_clone_execution_json;
use crate::result_output::main::results::format_seed_execution_json::format_seed_execution_json;
use crate::result_output::main::results::write_execution_json_output::write_execution_json_output;
use pyo3::prelude::{Bound, PyAny, PyModule, PyModuleMethods, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::PyDict;
use pyo3::wrap_pyfunction;
use sqlbuild_host::models::BuildExecutionResult;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::native_host::types::ReadResult;

/// Register the documents functions and classes.
pub fn register_documents(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(
        format_build_execution_json_keywords,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(format_seed_execution_json, module)?)?;
    module.add_function(wrap_pyfunction!(
        format_clone_execution_json_keywords,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(format_test_execution_json, module)?)?;
    module.add_function(wrap_pyfunction!(format_audit_execution_json, module)?)?;
    module.add_function(wrap_pyfunction!(format_scenario_execution_json, module)?)?;
    module.add_function(wrap_pyfunction!(
        format_degradable_build_execution_json,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(write_execution_json_output, module)?)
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

/// Format direct clone command execution results as JSON.
#[pyfunction]
#[pyo3(name = "format_clone_execution_json", signature = (*, result, resource_types_by_name, phase_timings = None))]
pub(crate) fn format_clone_execution_json_keywords<'py>(
    py: Python<'py>,
    result: Bound<'py, PyAny>,
    resource_types_by_name: Bound<'py, PyAny>,
    phase_timings: Option<Bound<'py, PyDict>>,
) -> PyResult<String> {
    format_clone_execution_json(py, result, resource_types_by_name, phase_timings)
}
