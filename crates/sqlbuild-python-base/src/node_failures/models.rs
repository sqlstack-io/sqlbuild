//! `FailureRecord`: why a node failed, which only exists when something says why.

use pyo3::exceptions::PyBaseException;
use pyo3::prelude::{Bound, PyResult};
use pyo3::{pyclass, pymethods};
use sqlbuild_core::node_failures::main::record_failure::record_failure;
use sqlbuild_core::node_failures::models::{FailureParts, FailureRecord};

use crate::node_failures::_helpers::exception_types::FailureRecordError;
use crate::node_failures::_helpers::raised_errors::raised_error;

/// Why a node failed. Constructing one with neither a reason nor an exception raises `FailureRecordError`.
#[pyclass(name = "FailureRecord", module = "sqlbuild._native", frozen)]
#[derive(Debug)]
pub struct PythonFailureRecord {
    #[pyo3(get)]
    pub node: String,
    #[pyo3(get)]
    pub reason: String,
    #[pyo3(get)]
    pub phase: Option<String>,
    #[pyo3(get)]
    pub code: Option<String>,
    #[pyo3(get)]
    pub error_type: Option<String>,
    #[pyo3(get)]
    pub detail: Option<String>,
    #[pyo3(get)]
    pub code_path: String,
}

#[pymethods]
impl PythonFailureRecord {
    #[new]
    #[pyo3(signature = (*, node, code_path, reason=None, error=None, phase=None, code=None, detail=None))]
    pub fn new(
        node: String,
        code_path: String,
        reason: Option<String>,
        error: Option<&Bound<'_, PyBaseException>>,
        phase: Option<String>,
        code: Option<String>,
        detail: Option<String>,
    ) -> PyResult<Self> {
        let parts: FailureParts = FailureParts {
            node,
            code_path,
            reason,
            error: error.map(raised_error).transpose()?,
            phase,
            code,
            detail,
        };
        let record: FailureRecord =
            record_failure(parts).map_err(|refused| FailureRecordError::new_err(refused.to_string()))?;
        Ok(Self {
            node: record.node,
            reason: record.reason,
            phase: record.phase,
            code: record.code,
            error_type: record.error_type,
            detail: record.detail,
            code_path: record.code_path,
        })
    }

    fn __repr__(&self) -> String {
        format!(
            "FailureRecord(node={:?}, reason={:?}, phase={:?}, code_path={:?})",
            self.node, self.reason, self.phase, self.code_path
        )
    }
}
