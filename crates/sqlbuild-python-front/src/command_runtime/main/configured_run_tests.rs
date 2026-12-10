//! Whether the configuration turns SQL unit tests on or off for a build, and where.

use crate::command_runtime::_helpers::configured_switch::configured_switch;
use crate::command_runtime::constants::RUN_TESTS;
use pyo3::prelude::{Bound, PyAny, PyResult};

/// `(source, run_tests)` from the selected target, else from `[settings]`; `None` when neither sets it.
pub fn configured_run_tests<'py>(
    discovered: &Bound<'py, PyAny>,
    selected_target: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    configured_switch(discovered, selected_target, RUN_TESTS)
}
