//! Register the microbatches functions and classes.

use crate::planner_strategy::_helpers::microbatches::microbatch_limit_warning;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the microbatches functions and classes.
pub fn register_microbatches(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [microbatch_limit_warning]);
    Ok(())
}
