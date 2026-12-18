//! Register the text functions and classes.

use crate::output_capture::_helpers::text::chunk_command_output_text;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the text functions and classes.
pub fn register_text(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(chunk_command_output_text, module)?],
    )?;
    Ok(())
}
