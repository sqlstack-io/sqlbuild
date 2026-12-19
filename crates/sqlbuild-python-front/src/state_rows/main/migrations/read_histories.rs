//! The old-name view history of every recorded move in a schema that holds both state tables.

use crate::state_rows::_helpers::migrations::migration_io::stored_names;
use crate::state_rows::constants::{MODEL_KIND, OLD_NAME_KIND};
use crate::state_rows::main::migrations::layout::layout;
use crate::state_rows::main::migrations::old_name_views::old_name_views;
use crate::state_rows::main::migrations::read_events::read_events;
use crate::state_rows::models::StateAccess;
use pyo3::prelude::{Bound, PyAny, PyResult};
use pyo3::types::PyTuple;

/// The old-name view history of every recorded move in a schema that holds both state tables.
pub fn read_histories<'py>(
    access: &StateAccess<'py>,
    (database, schema): (Bound<'py, PyAny>, Bound<'py, PyAny>),
    stored_columns: Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyTuple>> {
    let stored: Option<Vec<String>> = stored_names(Some(stored_columns))?;
    let moves: Bound<'py, PyTuple> = read_events(
        access,
        &layout(MODEL_KIND)?,
        (database.clone(), schema.clone()),
        None,
    )?;
    let facts: Bound<'py, PyTuple> = read_events(
        access,
        &layout(OLD_NAME_KIND)?,
        (database, schema),
        stored.as_deref(),
    )?;
    old_name_views(moves.as_any(), facts.as_any())
}
