//! Register the native `sqb build` command and its plan safety gates.

use pyo3::prelude::{Bound, PyModule, PyResult};

use crate::bindings::_helpers::build_command::command;
use crate::bindings::_helpers::build_command::defer_clone;
use crate::bindings::_helpers::build_command::policies;
use crate::bindings::_helpers::build_command::verdicts;

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    defer_clone::register(module)?;
    policies::register(module)?;
    verdicts::register(module)?;
    command::register(module)
}
