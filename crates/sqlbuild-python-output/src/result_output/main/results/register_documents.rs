//! The Python entry for `format_build_execution_json`.

use crate::result_output::_helpers::results::documents::BUILD_OPTIONS;
use crate::result_output::_helpers::results::documents::read_build_json;
use crate::result_output::main::results::format_build_execution_json::format_build_execution_json;
use pyo3::prelude::PyResult;
use sqlbuild_host::models::BuildExecutionResult;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::native_host::types::ReadResult;
use sqlbuild_python_base::python_entry;

/// Python entry for `format_build_execution_json`.
#[python_entry("format_build_execution_json", keywords = BUILD_OPTIONS)]
fn format_build_execution_json_keywords<'py>(arguments: KeywordArguments<'py>) -> PyResult<String> {
    let result = BuildExecutionResult::read(&arguments.value("result")?)?;
    let (options, inputs) = read_build_json(&arguments)?;
    format_build_execution_json(&result, &options, inputs)
}
