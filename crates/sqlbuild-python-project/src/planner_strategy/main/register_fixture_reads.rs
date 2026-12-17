//! Register the fixture reads functions and classes.

use crate::planner_strategy::_helpers::fixtures::fixture_reads::fixture_read_cache_info;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the fixture reads functions and classes.
pub fn register_fixture_reads(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(fixture_read_cache_info, module)?])?;
    Ok(())
}
