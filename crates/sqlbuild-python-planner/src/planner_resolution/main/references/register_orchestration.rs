//! Register the orchestration functions and classes.

use crate::planner_resolution::_helpers::references::orchestration::resolve_model_hook_entries;
use crate::planner_resolution::_helpers::references::orchestration::resolve_model_sql_of;
use crate::planner_resolution::main::references::resolve_function_sql::resolve_function_sql_entry;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the orchestration functions and classes.
pub fn register_orchestration(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(resolve_function_sql_entry, module)?,
            wrap_pyfunction!(resolve_model_sql_of, module)?,
            wrap_pyfunction!(resolve_model_hook_entries, module)?,
        ],
    )?;
    Ok(())
}
