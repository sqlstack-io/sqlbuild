//! Register the runs table functions.

use crate::native_host::_helpers::runs_state::build_runs_create_table_sql;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the runs table functions.
pub fn register_runs_state(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [build_runs_create_table_sql]);
    Ok(())
}
