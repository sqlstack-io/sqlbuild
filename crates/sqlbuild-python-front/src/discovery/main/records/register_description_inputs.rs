//! Register the description inputs functions and classes.

use crate::discovery::_helpers::records::description_inputs::discover_model_description_inputs;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the description inputs functions and classes.
pub fn register_description_inputs(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [discover_model_description_inputs]);
    Ok(())
}
