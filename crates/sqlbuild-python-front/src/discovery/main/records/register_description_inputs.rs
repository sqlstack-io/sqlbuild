//! Register the description inputs functions and classes.

use crate::discovery::_helpers::records::description_inputs::discover_model_description_inputs;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the description inputs functions and classes.
pub fn register_description_inputs(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(discover_model_description_inputs, module)?],
    )?;
    Ok(())
}
