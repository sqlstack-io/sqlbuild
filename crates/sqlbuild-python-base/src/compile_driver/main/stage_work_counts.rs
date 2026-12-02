//! The runs of each compile stage counted so far in this process.

use crate::compile_driver::_helpers::stage_work;
use pyo3::prelude::PyResult;
use pyo3::prelude::Python;
use std::collections::BTreeMap;

/// The runs of each compile stage counted so far in this process, by stage.
pub fn stage_work_counts(py: Python<'_>) -> PyResult<BTreeMap<&'static str, u64>> {
    stage_work::counts(py)
}
