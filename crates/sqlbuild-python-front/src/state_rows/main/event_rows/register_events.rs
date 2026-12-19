//! Register the events functions and classes.

use crate::state_rows::_helpers::event_rows::events::column_id;
use crate::state_rows::_helpers::event_rows::events::migration_id;
use crate::state_rows::_helpers::event_rows::events::old_name_id;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the events functions and classes.
pub fn register_events(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(migration_id, module)?,
            wrap_pyfunction!(column_id, module)?,
            wrap_pyfunction!(old_name_id, module)?,
        ],
    )?;
    Ok(())
}
