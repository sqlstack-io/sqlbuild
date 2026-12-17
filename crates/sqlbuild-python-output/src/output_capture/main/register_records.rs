//! Register the records functions and classes.

use crate::output_capture::_helpers::records::command_output_from_json;
use crate::output_capture::_helpers::records::command_output_to_json;
use crate::output_capture::_helpers::records::freeze_command_output_record;
use crate::output_capture::_helpers::records::invocation_context_from_environment;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the records functions and classes.
pub fn register_records(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            freeze_command_output_record,
            command_output_to_json,
            command_output_from_json,
            invocation_context_from_environment
        ]
    );
    Ok(())
}
