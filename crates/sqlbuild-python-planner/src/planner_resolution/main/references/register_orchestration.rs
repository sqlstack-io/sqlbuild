//! Register the orchestration functions and classes.

use crate::planner_resolution::_helpers::references::orchestration::resolve_model_hook_entries;
use crate::planner_resolution::_helpers::references::orchestration::resolve_model_sql_of;
use crate::planner_resolution::main::references::resolve_function_sql::resolve_function_sql_entry;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the orchestration functions and classes.
pub fn register_orchestration(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            resolve_function_sql_entry,
            resolve_model_sql_of,
            resolve_model_hook_entries
        ]
    );
    Ok(())
}
