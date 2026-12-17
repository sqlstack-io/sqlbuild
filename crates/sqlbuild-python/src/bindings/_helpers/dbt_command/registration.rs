//! Register the native `sqb dbt` commands.

use pyo3::prelude::{Bound, PyModule, PyResult};

use crate::bindings::_helpers::dbt_command::command::run_dbt_command_entry;
use crate::bindings::_helpers::dbt_command::init;
use crate::bindings::_helpers::dbt_command::init_project;
use sqlbuild_python_base::add_functions;

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [run_dbt_command_entry]);
    init::register(module)?;
    init_project::register(module)
}
