//! Register the report functions and classes.

use crate::compile_command::_helpers::invocation::report::format_compile_json;
use crate::compile_command::_helpers::invocation::report::format_compile_text_keywords_entry;
use crate::compile_command::main::invocation::format_compile_error_json::format_compile_error_json;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the report functions and classes.
pub fn register_report(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(format_compile_text_keywords_entry, module)?,
            wrap_pyfunction!(format_compile_json, module)?,
            wrap_pyfunction!(format_compile_error_json, module)?,
        ],
    )?;
    Ok(())
}
