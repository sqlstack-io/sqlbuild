//! Register the actions functions and classes.

use crate::planner_changes::main::replaces_incremental_relation::replaces_incremental_relation;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the actions functions and classes.
pub fn register_actions(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [replaces_incremental_relation]);
    Ok(())
}
