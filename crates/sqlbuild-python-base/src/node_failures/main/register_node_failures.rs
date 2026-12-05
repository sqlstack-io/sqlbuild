//! Register `FailureRecord` and `FailureRecordError` on `sqlbuild._native`.

use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};

use crate::node_failures::_helpers::exception_types::FailureRecordError;
use crate::node_failures::models::PythonFailureRecord;

/// Register `FailureRecord` and `FailureRecordError` on `module`.
pub fn register_node_failures(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PythonFailureRecord>()?;
    module.add(
        "FailureRecordError",
        module.py().get_type::<FailureRecordError>(),
    )
}
