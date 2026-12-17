//! Register the migration projections functions and classes.

use crate::state_rows::_helpers::migrations::migration_io::read_renames;
use crate::state_rows::_helpers::migrations::migration_io::read_state_events;
use crate::state_rows::_helpers::migrations::migration_io::write_state_event;
use crate::state_rows::_helpers::migrations::migration_projections::newest_column_binding;
use crate::state_rows::_helpers::migrations::migration_projections::newest_move_binding;
use crate::state_rows::_helpers::migrations::migration_projections::old_name_views_binding;
use crate::state_rows::main::migrations::stored_columns_binding::stored_columns_binding;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the migration projections functions and classes.
pub fn register_migration_projections(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(read_renames, module)?,
            wrap_pyfunction!(read_state_events, module)?,
            wrap_pyfunction!(stored_columns_binding, module)?,
            wrap_pyfunction!(write_state_event, module)?,
            wrap_pyfunction!(newest_move_binding, module)?,
            wrap_pyfunction!(newest_column_binding, module)?,
            wrap_pyfunction!(old_name_views_binding, module)?,
        ],
    )?;
    Ok(())
}
