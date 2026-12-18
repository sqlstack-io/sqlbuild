//! Migration state rows from a synced copy, decoded as a read of their state table decodes them.

use crate::state_rows::_helpers::migrations::migration_rows::decoded_events;
use crate::state_rows::models::EventTableLayout;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use pyo3::types::{PyList, PyString, PyTuple};
use serde::Serialize;
use serde_json::Value;

/// One field of a serialized record as the warehouse returns its column: text, or `None` when null.
fn column<'py>(py: Python<'py>, value: Option<&Value>) -> Bound<'py, PyAny> {
    match value {
        None | Some(Value::Null) => py.None().into_bound(py),
        Some(Value::String(text)) => PyString::new(py, text).into_any(),
        Some(other) => PyString::new(py, &other.to_string()).into_any(),
    }
}

/// One record as a stored row of `columns`.
fn row<'py, T: Serialize>(
    py: Python<'py>,
    columns: &[&str],
    record: &T,
) -> PyResult<Bound<'py, PyTuple>> {
    let fields: Value =
        serde_json::to_value(record).map_err(|error| PyValueError::new_err(error.to_string()))?;
    let values: Vec<Bound<'py, PyAny>> = columns
        .iter()
        .map(|&name| column(py, fields.get(name)))
        .collect();
    PyTuple::new(py, values)
}

/// `records`, whose fields carry `layout`'s column names, as that table's events in their given order.
pub fn synced_events<'py, T: Serialize>(
    py: Python<'py>,
    layout: &EventTableLayout,
    records: &[&T],
) -> PyResult<Bound<'py, PyTuple>> {
    let rows: Vec<Bound<'py, PyTuple>> = records
        .iter()
        .map(|record| row(py, layout.columns, record))
        .collect::<PyResult<_>>()?;
    let columns: Vec<String> = layout.columns.iter().map(|&name| name.to_owned()).collect();
    decoded_events(layout.table, PyList::new(py, rows)?.as_any(), &columns)
}
