//! Register the observations state functions and classes.

use crate::native_host::_helpers::observations_state::build_observations_create_table_sql;
use crate::native_host::_helpers::observations_state::build_observations_prune_sql;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the observations state functions and classes.
pub fn register_observations_state(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            build_observations_create_table_sql,
            build_observations_prune_sql
        ]
    );
    Ok(())
}
