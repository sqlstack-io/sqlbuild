//! Register the native `sqb query` and `sqb dag` commands.

use pyo3::prelude::{Bound, PyModule, PyResult};

use crate::bindings::_helpers::query_command::dag::run_dag_command_entry;
use crate::bindings::_helpers::query_command::query;
use pyo3::prelude::PyModuleMethods;
use pyo3::wrap_pyfunction;

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(run_dag_command_entry, module)?)?;
    query::register(module)
}
