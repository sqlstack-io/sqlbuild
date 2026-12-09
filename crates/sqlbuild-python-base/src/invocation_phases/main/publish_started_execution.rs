//! `publish_started_execution`: the phase a run reports just before its first node starts.

use pyo3::prelude::{PyResult, Python};

use crate::invocation_phases::constants::STARTED_EXECUTION_PHASE;
use crate::invocation_phases::models::InvocationPhase;
use crate::native_host::main::publish_invocation_phase::publish_invocation_phase;

/// Publish `started_execution` for work that runs up to `concurrency` nodes at once.
pub fn publish_started_execution(py: Python<'_>, concurrency: i64) -> PyResult<()> {
    publish_invocation_phase(
        py,
        &InvocationPhase {
            phase: STARTED_EXECUTION_PHASE,
            count: Some(concurrency),
            ..InvocationPhase::default()
        },
    )
}
