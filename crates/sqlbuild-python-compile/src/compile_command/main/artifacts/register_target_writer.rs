//! Register the target writer functions and classes.

use crate::compile_command::_helpers::artifacts::target_writer::write_static_compile_target;
use crate::compile_command::main::artifacts::write_compile_target::write_compile_target_entry;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the target writer functions and classes.
pub fn register_target_writer(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [write_compile_target_entry, write_static_compile_target]
    );
    Ok(())
}
