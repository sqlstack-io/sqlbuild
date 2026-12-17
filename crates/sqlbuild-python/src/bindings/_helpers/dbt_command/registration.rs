//! Register the native `sqb dbt` commands.

use pyo3::prelude::{Bound, PyModule, PyResult};

use crate::bindings::_helpers::dbt_command::init;
use crate::bindings::_helpers::dbt_command::init_project;

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    init::register(module)?;
    init_project::register(module)
}
