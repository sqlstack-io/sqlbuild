//! Register the column planning functions and classes.

use crate::planner_migrations::_helpers::column::column_planning::plan_column_migrations_of;
use crate::planner_migrations::_helpers::column::columns::identical_renames_entry;
use crate::planner_migrations::_helpers::column::columns::rename_hints_entry;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;

/// Register the column planning functions and classes.
pub fn register_column_planning(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(identical_renames_entry, module)?)?;
    module.add_function(wrap_pyfunction!(rename_hints_entry, module)?)?;
    module.add_function(wrap_pyfunction!(plan_column_migrations_of, module)?)
}
