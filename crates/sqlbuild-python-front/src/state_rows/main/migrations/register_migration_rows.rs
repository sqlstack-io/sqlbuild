//! Register the migration rows functions and classes.

use crate::state_rows::_helpers::migrations::migration_rows::create_sql;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the migration rows functions and classes.
pub fn register_migration_rows(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(create_sql, module)?])?;
    Ok(())
}
