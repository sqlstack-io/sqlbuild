//! Register the statements functions and classes.

use crate::microbatches::_helpers::statements::create_indexes;
use crate::microbatches::_helpers::statements::create_table;
use crate::microbatches::_helpers::statements::deterministic_event_id;
use crate::microbatches::_helpers::statements::existing_ids;
use crate::microbatches::_helpers::statements::insert_many;
use crate::microbatches::_helpers::statements::read_scope;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the statements functions and classes.
pub fn register_statements(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(insert_many, module)?,
            wrap_pyfunction!(existing_ids, module)?,
            wrap_pyfunction!(read_scope, module)?,
            wrap_pyfunction!(create_table, module)?,
            wrap_pyfunction!(create_indexes, module)?,
            wrap_pyfunction!(deterministic_event_id, module)?,
        ],
    )?;
    Ok(())
}
