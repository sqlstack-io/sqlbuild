//! The scope in which a worker build hears of each statement it sends without its tag.

use std::sync::Arc;

use pyo3::prelude::{Bound, PyAny, PyResult, Python};
use sqlbuild_host::entries::models::ExecutorHost;
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;

use crate::project_snapshot::models::{UntaggedStatements, WorkerBuild};

/// A context manager reporting to `build` each statement sent without its tag inside it.
pub fn untagged_statements_scope<'py>(
    py: Python<'py>,
    build: &Arc<WorkerBuild>,
) -> PyResult<Bound<'py, PyAny>> {
    call_with(
        &host_entry(py, ExecutorHost::UntaggedStatementsReported)?,
        &[(
            "listener",
            Bound::new(py, UntaggedStatements::new(Arc::clone(build)))?.into_any(),
        )],
    )
}
