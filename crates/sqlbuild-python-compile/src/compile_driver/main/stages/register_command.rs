//! Register the command functions and classes.

use crate::compile_driver::_helpers::stages::command::defer_compile_teardown_to_exit;
use crate::compile_driver::main::stages::run_compile_command::run_compile_command;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the command functions and classes.
pub fn register_command(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [defer_compile_teardown_to_exit, run_compile_command]
    );
    Ok(())
}
