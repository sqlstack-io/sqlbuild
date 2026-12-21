//! Register the functions that run loads.

use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult, wrap_pyfunction};

use crate::bindings::_helpers::load_settings_binding::sqlload_clickhouse_load_settings;
use crate::bindings::_helpers::loader_binding::run_sqlload_loader;
use crate::bindings::_helpers::memory_budget_binding::sqlload_memory_budget;
use crate::bindings::_helpers::option_keys_binding::sqlload_session_option_keys;
use crate::bindings::_helpers::plan_binding::plan_sqlload_project;
use crate::bindings::_helpers::run_binding::run_sqlload_project;
use crate::bindings::_helpers::session_calls_binding::sqlload_session_calls;

/// Register the functions that run loads.
pub fn register_loads(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(run_sqlload_project, module)?)?;
    module.add_function(wrap_pyfunction!(run_sqlload_loader, module)?)?;
    module.add_function(wrap_pyfunction!(sqlload_session_option_keys, module)?)?;
    module.add_function(wrap_pyfunction!(sqlload_session_calls, module)?)?;
    module.add_function(wrap_pyfunction!(sqlload_memory_budget, module)?)?;
    module.add_function(wrap_pyfunction!(sqlload_clickhouse_load_settings, module)?)?;
    module.add_function(wrap_pyfunction!(plan_sqlload_project, module)?)
}
