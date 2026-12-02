//! Register the native `sqb scenario test` command.

use pyo3::prelude::{Bound, PyModule, PyResult};

use crate::bindings::_helpers::scenario_command::test_command;

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    test_command::register(module)
}
