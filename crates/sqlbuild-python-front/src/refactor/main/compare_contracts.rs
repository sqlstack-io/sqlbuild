//! Selected declarations compared with one bulk read of physical columns.

use crate::refactor::_helpers::contract_compare;
use pyo3::prelude::{Bound, PyAny, PyResult};
use pyo3::types::PyTuple;

/// Selected declarations compared with one bulk read of physical columns.
#[inline]
pub fn compare_contracts<'py>(
    adapter: &Bound<'py, PyAny>,
    connection: Bound<'py, PyAny>,
    models: Bound<'py, PyAny>,
    sources: Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyTuple>> {
    contract_compare::compare_contracts(adapter, connection, models, sources)
}
