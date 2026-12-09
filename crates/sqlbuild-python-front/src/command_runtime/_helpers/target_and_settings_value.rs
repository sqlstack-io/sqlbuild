//! One setting as the selected target sets it and as `[settings]` sets it.

use crate::command_runtime::_helpers::selected_target_value::selected_target_value;
use crate::compile_attachment::main::build_effective_settings::build_effective_settings;
use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// `key` on the selected target (`None` without one), and `key` in the effective `[settings]`.
pub(crate) fn target_and_settings_value<'py>(
    discovered: &Bound<'py, PyAny>,
    selected_target: &Bound<'py, PyAny>,
    key: &str,
) -> PyResult<(Option<Bound<'py, PyAny>>, Bound<'py, PyAny>)> {
    let target: Option<Bound<'py, PyAny>> =
        selected_target_value(discovered, selected_target, key)?.map(|(_, value)| value);
    let settings: Bound<'py, PyAny> = native_field(
        &build_effective_settings(
            &native_field(discovered, "project_config")?,
            &native_field(discovered, "local_config")?,
        )?,
        key,
    )?;
    Ok((target, settings))
}
