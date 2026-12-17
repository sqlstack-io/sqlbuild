//! Register the assembly functions and classes.

use crate::compile_driver::_helpers::stages::assembly::assembly_stage_inputs;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the assembly functions and classes.
pub fn register_assembly(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(assembly_stage_inputs, module)?])?;
    Ok(())
}
