//! Register the consumption state functions and classes.

use crate::native_host::_helpers::consumption_state::build_consumption_create_table_sql;
use crate::native_host::_helpers::consumption_state::build_consumption_prune_sql;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the consumption state functions and classes.
pub fn register_consumption_state(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            build_consumption_create_table_sql,
            build_consumption_prune_sql
        ]
    );
    Ok(())
}
