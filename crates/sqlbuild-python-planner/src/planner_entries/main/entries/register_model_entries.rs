//! Register the model entries functions and classes.

use crate::planner_entries::_helpers::entries::model_entries::scope_overlaps;
use crate::planner_entries::main::entries::plan_model::plan_model_entry;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the model entries functions and classes.
pub fn register_model_entries(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(plan_model_entry, module)?,
            wrap_pyfunction!(scope_overlaps, module)?,
        ],
    )?;
    Ok(())
}
