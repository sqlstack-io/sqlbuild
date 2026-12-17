//! Register the native `sqb query` and `sqb dag` commands.

use pyo3::prelude::{Bound, PyModule, PyResult};

use crate::bindings::_helpers::query_command::dag::run_dag_command_entry;
use crate::bindings::_helpers::query_command::query;
use sqlbuild_python_base::add_functions;

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [run_dag_command_entry]);
    query::register(module)
}
