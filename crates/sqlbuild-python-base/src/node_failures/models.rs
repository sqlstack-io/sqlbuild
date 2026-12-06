//! `FailureRecord`: why a node failed, which only exists when something says why.

use pyo3::exceptions::PyBaseException;
use pyo3::prelude::{Bound, PyResult};
use pyo3::{pyclass, pymethods};
use sqlbuild_core::node_failures::main::record_failure::record_failure;
use sqlbuild_core::node_failures::models::{FailureParts, FailureRecord};

use crate::native_host::main::raised_exception::raised_exception;
use crate::node_failures::_helpers::exception_types::FailureRecordError;

/// Why a node failed. Constructing one without a reason or exception, or without a code, raises `FailureRecordError`.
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
    /// Records why a node failed: `site` is `(node, code_path)`, `facts` is `(phase, code, detail)`.
    #[new]
    #[pyo3(signature = (*, site, reason=None, error=None, facts=(None, None, None)))]
    pub fn new(
        site: (String, String),
        reason: Option<String>,
        error: Option<&Bound<'_, PyBaseException>>,
        facts: (Option<String>, Option<String>, Option<String>),
    ) -> PyResult<Self> {
        let (node, code_path) = site;
        let (phase, code, detail) = facts;
        let parts: FailureParts = FailureParts {
            node,
            code_path,
            reason,
            error: error.map(raised_exception).transpose()?,
            phase,
            code,
            detail,
        };
        let record: FailureRecord = record_failure(parts)
            .map_err(|refused| FailureRecordError::new_err(refused.to_string()))?;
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
