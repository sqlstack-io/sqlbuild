//! Register the header declarations functions and classes.

use crate::discovery::_helpers::headers::header_declarations::model_header_declarations;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the header declarations functions and classes.
pub fn register_header_declarations(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(model_header_declarations, module)?],
    )?;
    Ok(())
}
