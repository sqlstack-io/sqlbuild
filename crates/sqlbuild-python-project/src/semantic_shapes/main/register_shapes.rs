//! Register the shapes functions and classes.

use crate::semantic_shapes::_helpers::shapes::binding_relation_names;
use crate::semantic_shapes::_helpers::shapes::published_model_shape;
use crate::semantic_shapes::_helpers::shapes::semantic_shapes;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the shapes functions and classes.
pub fn register_shapes(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(semantic_shapes, module)?,
            wrap_pyfunction!(published_model_shape, module)?,
            wrap_pyfunction!(binding_relation_names, module)?,
        ],
    )?;
    Ok(())
}
