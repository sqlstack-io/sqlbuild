//! Register the model entries functions and classes.

use crate::planner_entries::_helpers::entries::model_entries::scope_overlaps;
use crate::planner_entries::main::entries::plan_model::plan_model_entry;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the model entries functions and classes.
pub fn register_model_entries(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [plan_model_entry, scope_overlaps]);
    Ok(())
}
