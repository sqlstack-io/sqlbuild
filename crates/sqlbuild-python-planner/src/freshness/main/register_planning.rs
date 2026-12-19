//! Register the planning functions and classes.

use crate::freshness::_helpers::planning::build_direct_source_freshness_planning_result;
use crate::freshness::_helpers::planning::build_direct_source_freshness_propagation_result;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the planning functions and classes.
pub fn register_planning(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(build_direct_source_freshness_planning_result, module)?,
            wrap_pyfunction!(build_direct_source_freshness_propagation_result, module)?,
        ],
    )?;
    Ok(())
}
