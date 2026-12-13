//! `sqlload_session_option_keys`: the keys of a warehouse connection the pinned SQLLoad's session takes.

use pyo3::prelude::pyfunction;
use sqlbuild_load::session_options::main::session_option_keys::session_option_keys;

/// The keys of an `adapter` connection SQLLoad's session takes for `loads` (`sources` or `python_tables`), as the pinned SQLLoad publishes them.
#[pyfunction]
#[pyo3(signature = (*, adapter, loads))]
pub(crate) fn sqlload_session_option_keys(adapter: &str, loads: &str) -> Vec<String> {
    session_option_keys(adapter, loads)
}
