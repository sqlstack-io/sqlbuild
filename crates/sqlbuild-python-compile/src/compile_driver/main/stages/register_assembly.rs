//! Register the assembly functions and classes.

use crate::compile_driver::_helpers::stages::assembly::assembly_stage_inputs;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the assembly functions and classes.
pub fn register_assembly(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [assembly_stage_inputs]);
    Ok(())
}
