//! Whether the configuration lets a build create functions, and where.

use crate::command_runtime::_helpers::configured_switch::configured_switch;
use crate::command_runtime::constants::BUILD_FUNCTIONS;
use pyo3::prelude::{Bound, PyAny, PyResult};

/// `(source, build_functions)` from the selected target, else from `[settings]`; `None` when neither sets it.
pub fn configured_build_functions<'py>(
    discovered: &Bound<'py, PyAny>,
    selected_target: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    configured_switch(discovered, selected_target, BUILD_FUNCTIONS)
}
