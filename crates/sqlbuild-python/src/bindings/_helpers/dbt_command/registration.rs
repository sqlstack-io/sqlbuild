//! Register the native `sqb dbt` commands.

use pyo3::prelude::{Bound, PyModule, PyResult};

use crate::bindings::_helpers::dbt_command::command::run_dbt_command_entry;
use crate::bindings::_helpers::dbt_command::init;
use crate::bindings::_helpers::dbt_command::init_project;
use pyo3::prelude::PyModuleMethods;
use pyo3::wrap_pyfunction;

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(run_dbt_command_entry, module)?)?;
    init::register(module)?;
    init_project::register(module)
}
