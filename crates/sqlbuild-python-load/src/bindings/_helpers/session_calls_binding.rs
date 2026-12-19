//! `sqlload_session_calls`: the calls the pinned SQLLoad makes on a warehouse session.

use pyo3::prelude::pyfunction;
use sqlbuild_load::session_options::main::session_calls::session_calls;

/// The calls SQLLoad makes on an `adapter` session, required ones first, as the pinned SQLLoad publishes them.
#[pyfunction]
#[pyo3(signature = (*, adapter))]
pub(crate) fn sqlload_session_calls(adapter: &str) -> Vec<String> {
    session_calls(adapter)
}
