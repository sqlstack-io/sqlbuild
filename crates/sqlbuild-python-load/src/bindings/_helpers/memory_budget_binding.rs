//! `sqlload_memory_budget`: the accounts of the memory budget the process's SQLLoad runs share.

use std::collections::BTreeMap;

use pyo3::exceptions::PyRuntimeError;
use pyo3::prelude::{PyResult, pyfunction};
use sqlload::memory_budget::models::SharedBudgetSnapshot;

use crate::bindings::_helpers::shared_memory::shared_memory;

/// The shared budget's `bytes`, the bytes its runs have `reserved` now and the most they ever reserved at once (`peak_reserved`); `None` when the process has none.
#[pyfunction]
pub(crate) fn sqlload_memory_budget() -> PyResult<Option<BTreeMap<&'static str, u64>>> {
    let Some(budget) = shared_memory().map_err(PyRuntimeError::new_err)? else {
        return Ok(None);
    };
    let snapshot: SharedBudgetSnapshot = budget.snapshot();
    Ok(Some(BTreeMap::from([
        ("bytes", snapshot.bytes),
        ("reserved", snapshot.reserved),
        ("peak_reserved", snapshot.peak_reserved),
    ])))
}
