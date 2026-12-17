//! Register the projection functions and classes.

use crate::microbatches::_helpers::projection::coverage;
use crate::microbatches::_helpers::projection::latest;
use crate::microbatches::_helpers::projection::replay;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the projection functions and classes.
pub fn register_projection(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [coverage, replay, latest]);
    Ok(())
}
