//! Register the native `sqb query`, `sqb preview` and `sqb dag` commands.

use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;

use crate::bindings::_helpers::query_command::dag::run_dag_command_entry;
use crate::bindings::_helpers::query_command::preview;
use crate::bindings::_helpers::query_command::query;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(run_dag_command_entry, module)?])?;
    query::register(module)?;
    preview::register(module)
}
