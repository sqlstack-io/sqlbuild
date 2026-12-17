//! `start_phase`: report a phase as it starts, so a run's page can name the step under way.

use std::time::Instant;

use pyo3::prelude::{PyResult, Python};

use crate::invocation_phases::models::InvocationPhase;
use crate::native_host::main::publish_invocation_phase::publish_invocation_phase;

/// Publish that `phase`, named as it will finish, starts now, and return the moment it started for `phase_since`.
pub fn start_phase(py: Python<'_>, phase: &str) -> PyResult<Instant> {
    publish_invocation_phase(
        py,
        &InvocationPhase {
            phase,
            started: true,
            ..InvocationPhase::default()
        },
    )?;
    Ok(Instant::now())
}
