//! The handles Python holds over a load it runs.

use pyo3::prelude::{pyclass, pymethods};
use sqlload::load_cancel::models::LoadCancel;

/// Cancels the load it is passed to as `cancel`, from any thread: no table starts, and each one loading stops before its next batch write or commit, so a `replace` or reloaded table keeps its rows and batches already committed stay.
#[pyclass(frozen, module = "sqlbuild._native")]
#[derive(Debug, Default)]
pub struct SqlloadCancel {
    pub(crate) cancel: LoadCancel,
}

#[pymethods]
impl SqlloadCancel {
    #[new]
    fn new() -> Self {
        Self::default()
    }

    /// Cancel the load; calling it again changes nothing.
    fn cancel(&self) {
        self.cancel.cancel();
    }

    /// Whether the load was cancelled.
    #[getter]
    fn cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }
}
