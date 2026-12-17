//! Register the orchestration functions and classes.

use crate::planner_resolution::_helpers::references::orchestration::resolve_model_hook_entries;
use crate::planner_resolution::_helpers::references::orchestration::resolve_model_sql_of;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;

/// Register the orchestration functions and classes.
pub fn register_orchestration(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(resolve_model_sql_of, module)?)?;
    module.add_function(wrap_pyfunction!(resolve_model_hook_entries, module)?)
}
