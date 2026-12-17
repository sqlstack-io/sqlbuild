//! Register the expanded offsets functions and classes.

use crate::input_loops::_helpers::resources::expanded_offsets::map_expanded_offset;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the expanded offsets functions and classes.
pub fn register_expanded_offsets(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [map_expanded_offset]);
    Ok(())
}
