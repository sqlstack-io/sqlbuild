//! Register the target writer functions and classes.

use crate::compile_command::_helpers::artifacts::target_writer::write_static_compile_target;
use crate::compile_command::main::artifacts::write_compile_target::write_compile_target_entry;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the target writer functions and classes.
pub fn register_target_writer(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(write_compile_target_entry, module)?,
            wrap_pyfunction!(write_static_compile_target, module)?,
        ],
    )?;
    Ok(())
}
