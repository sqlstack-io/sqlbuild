//! Register the shapes functions and classes.

use crate::semantic_shapes::_helpers::shapes::binding_relation_names;
use crate::semantic_shapes::_helpers::shapes::published_model_shape;
use crate::semantic_shapes::_helpers::shapes::semantic_shapes;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the shapes functions and classes.
pub fn register_shapes(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            semantic_shapes,
            published_model_shape,
            binding_relation_names
        ]
    );
    Ok(())
}
