//! Register the state tables functions and classes.

use crate::state_rows::_helpers::tables::state_tables::render_create_sql;
use crate::state_rows::_helpers::tables::state_tables::render_insert_source_freshness_records_sql;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the state tables functions and classes.
pub fn register_state_tables(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            render_create_sql,
            render_insert_source_freshness_records_sql
        ]
    );
    Ok(())
}
