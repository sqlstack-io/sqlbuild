//! Register the actions functions and classes.

use crate::planner_changes::main::replaces_incremental_relation::replaces_incremental_relation;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the actions functions and classes.
pub fn register_actions(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(replaces_incremental_relation, module)?],
    )?;
    Ok(())
}
