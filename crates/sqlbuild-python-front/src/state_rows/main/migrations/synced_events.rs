//! Recorded model moves from a synced copy, decoded as a read of the migration table decodes them.

use crate::state_rows::_helpers::migrations::migration_rows::decoded_events;
use crate::state_rows::models::EventTable;
use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use pyo3::types::{PyList, PyString, PyTuple};
use sqlbuild_state::events::constants::MIGRATION_COLUMNS;
use sqlbuild_state::warehouse_state::models::StateMigration;

fn text<'py>(py: Python<'py>, value: &str) -> Bound<'py, PyAny> {
    PyString::new(py, value).into_any()
}

fn nullable<'py>(py: Python<'py>, value: Option<&String>) -> Bound<'py, PyAny> {
    value.map_or_else(|| py.None().into_bound(py), |value| text(py, value))
}

/// `migrations` as `MigrationEvent` records, in their given order.
pub fn synced_events<'py>(
    py: Python<'py>,
    migrations: &[&StateMigration],
) -> PyResult<Bound<'py, PyTuple>> {
    let rows: Vec<Bound<'py, PyTuple>> = migrations
        .iter()
        .map(|migration| {
            PyTuple::new(
                py,
                [
                    text(py, &migration.event_id),
                    nullable(py, migration.target_name.as_ref()),
                    nullable(py, migration.origin_model.as_ref()),
                    nullable(py, migration.origin_database.as_ref()),
                    nullable(py, migration.origin_schema.as_ref()),
                    text(py, &migration.origin_name),
                    text(py, &migration.destination_model),
                    nullable(py, migration.destination_database.as_ref()),
                    text(py, &migration.destination_schema),
                    text(py, &migration.destination_name),
                    text(py, &migration.origin_version_hash),
                    text(py, &migration.discovery),
                    text(py, &migration.decision),
                    text(py, &migration.run_id),
                    text(py, &migration.created_at.to_rfc3339()),
                ],
            )
        })
        .collect::<PyResult<_>>()?;
    let columns: Vec<String> = MIGRATION_COLUMNS
        .iter()
        .map(|&column| column.to_owned())
        .collect();
    decoded_events(EventTable::Model, PyList::new(py, rows)?.as_any(), &columns)
}
