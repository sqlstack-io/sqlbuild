//! Register the observations state functions and classes.

use crate::native_host::_helpers::observations_state::build_observations_create_table_sql;
use crate::native_host::_helpers::observations_state::build_observations_prune_sql;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the observations state functions and classes.
pub fn register_observations_state(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(build_observations_create_table_sql, module)?,
            wrap_pyfunction!(build_observations_prune_sql, module)?,
        ],
    )?;
    Ok(())
}
