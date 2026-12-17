//! Register the events functions and classes.

use crate::state_rows::_helpers::event_rows::events::column_id;
use crate::state_rows::_helpers::event_rows::events::migration_id;
use crate::state_rows::_helpers::event_rows::events::old_name_id;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the events functions and classes.
pub fn register_events(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [migration_id, column_id, old_name_id]);
    Ok(())
}
