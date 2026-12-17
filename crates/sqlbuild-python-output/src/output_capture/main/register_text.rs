//! Register the text functions and classes.

use crate::output_capture::_helpers::text::chunk_command_output_text;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the text functions and classes.
pub fn register_text(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [chunk_command_output_text]);
    Ok(())
}
