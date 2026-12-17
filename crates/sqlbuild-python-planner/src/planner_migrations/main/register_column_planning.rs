//! Register the column planning functions and classes.

use crate::planner_migrations::_helpers::column::column_planning::plan_column_migrations_of;
use crate::planner_migrations::_helpers::column::columns::identical_renames_entry;
use crate::planner_migrations::_helpers::column::columns::rename_hints_entry;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the column planning functions and classes.
pub fn register_column_planning(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(identical_renames_entry, module)?,
            wrap_pyfunction!(rename_hints_entry, module)?,
            wrap_pyfunction!(plan_column_migrations_of, module)?,
        ],
    )?;
    Ok(())
}
