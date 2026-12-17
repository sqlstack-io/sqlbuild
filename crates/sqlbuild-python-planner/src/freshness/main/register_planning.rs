//! Register the planning functions and classes.

use crate::freshness::_helpers::planning::build_direct_source_freshness_planning_result;
use crate::freshness::_helpers::planning::build_direct_source_freshness_propagation_result;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the planning functions and classes.
pub fn register_planning(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            build_direct_source_freshness_planning_result,
            build_direct_source_freshness_propagation_result
        ]
    );
    Ok(())
}
