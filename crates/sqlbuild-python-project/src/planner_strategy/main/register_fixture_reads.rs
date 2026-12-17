//! Register the fixture reads functions and classes.

use crate::planner_strategy::_helpers::fixtures::fixture_reads::fixture_read_cache_info;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the fixture reads functions and classes.
pub fn register_fixture_reads(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [fixture_read_cache_info]);
    Ok(())
}
