//! Register the statements functions and classes.

use crate::microbatches::_helpers::statements::create_indexes;
use crate::microbatches::_helpers::statements::create_table;
use crate::microbatches::_helpers::statements::deterministic_event_id;
use crate::microbatches::_helpers::statements::existing_ids;
use crate::microbatches::_helpers::statements::insert_many;
use crate::microbatches::_helpers::statements::read_scope;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the statements functions and classes.
pub fn register_statements(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            insert_many,
            existing_ids,
            read_scope,
            create_table,
            create_indexes,
            deterministic_event_id
        ]
    );
    Ok(())
}
