//! Register the migration rows functions and classes.

use crate::state_rows::_helpers::migrations::migration_rows::create_sql;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the migration rows functions and classes.
pub fn register_migration_rows(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [create_sql]);
    Ok(())
}
