//! Register the microbatches functions and classes.

use crate::planner_strategy::_helpers::microbatches::microbatch_limit_warning;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the microbatches functions and classes.
pub fn register_microbatches(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(microbatch_limit_warning, module)?],
    )?;
    Ok(())
}
