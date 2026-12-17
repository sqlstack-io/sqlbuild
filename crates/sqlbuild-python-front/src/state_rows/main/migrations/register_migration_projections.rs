//! Register the migration projections functions and classes.

use crate::state_rows::_helpers::migrations::migration_io::read_renames;
use crate::state_rows::_helpers::migrations::migration_io::read_state_events;
use crate::state_rows::_helpers::migrations::migration_io::write_state_event;
use crate::state_rows::_helpers::migrations::migration_projections::newest_column_binding;
use crate::state_rows::_helpers::migrations::migration_projections::newest_move_binding;
use crate::state_rows::_helpers::migrations::migration_projections::old_name_views_binding;
use crate::state_rows::main::migrations::stored_columns_binding::stored_columns_binding;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the migration projections functions and classes.
pub fn register_migration_projections(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            read_renames,
            read_state_events,
            stored_columns_binding,
            write_state_event,
            newest_move_binding,
            newest_column_binding,
            old_name_views_binding
        ]
    );
    Ok(())
}
