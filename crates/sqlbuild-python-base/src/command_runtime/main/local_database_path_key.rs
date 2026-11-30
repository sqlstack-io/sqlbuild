//! The connection key naming an adapter's local database file, read from its last resolution.

use crate::command_runtime::_helpers::adapters;
use pyo3::prelude::{Bound, PyAny, PyResult};

/// The connection key naming the local database file of the adapter `adapter_name` resolves to, when it has one.
#[inline]
pub fn local_database_path_key(
    adapter_name: &Bound<'_, PyAny>,
    project_dir: &Bound<'_, PyAny>,
) -> PyResult<Option<String>> {
    adapters::local_database_path_key(adapter_name, project_dir)
}
