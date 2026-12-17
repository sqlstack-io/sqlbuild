//! Register the documents functions and classes.

use crate::result_output::_helpers::results::documents::BUILD_OPTIONS;
use crate::result_output::_helpers::results::documents::format_audit_execution_json;
use crate::result_output::_helpers::results::documents::format_degradable_build_execution_json;
use crate::result_output::_helpers::results::documents::format_scenario_execution_json;
use crate::result_output::_helpers::results::documents::format_test_execution_json;
use crate::result_output::_helpers::results::documents::read_build_json;
use crate::result_output::main::results::format_build_execution_json::format_build_execution_json;
use crate::result_output::main::results::format_seed_execution_json::format_seed_execution_json;
use crate::result_output::main::results::write_execution_json_output::write_execution_json_output;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_host::models::BuildExecutionResult;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::native_host::types::ReadResult;
use sqlbuild_python_base::python_entry;

/// Register the documents functions and classes.
pub fn register_documents(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(format_seed_execution_json, module)?)?;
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
#[python_entry("format_build_execution_json", keywords = BUILD_OPTIONS)]
fn format_build_execution_json_keywords<'py>(arguments: KeywordArguments<'py>) -> PyResult<String> {
    let result = BuildExecutionResult::read(&arguments.value("result")?)?;
    let (options, inputs) = read_build_json(&arguments)?;
    format_build_execution_json(&result, &options, inputs)
}
