//! A build switch the configuration turns on or off, and where: the selected target, else `[settings]`.

use crate::command_runtime::_helpers::selected_target_value::selected_target_value;
use crate::command_runtime::constants::PROJECT_SOURCE;
use crate::compile_attachment::main::build_effective_settings::build_effective_settings;
use pyo3::IntoPyObjectExt;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// `(source, value)` of `setting` from the selected target, else from `[settings]`; `None` when neither sets it.
pub(crate) fn configured_switch<'py>(
    discovered: &Bound<'py, PyAny>,
    selected_target: &Bound<'py, PyAny>,
    setting: &str,
) -> PyResult<Bound<'py, PyAny>> {
    let py = discovered.py();
    if let Some((name, value)) = selected_target_value(discovered, selected_target, setting)?
        && !value.is_none()
    {
        return (format!("target {name}"), value.extract::<bool>()?).into_bound_py_any(py);
    }
    let settings: Bound<'py, PyAny> = native_field(
        &build_effective_settings(
            &native_field(discovered, "project_config")?,
            &native_field(discovered, "local_config")?,
        )?,
        setting,
    )?;
    if settings.is_none() {
        return Ok(py.None().into_bound(py));
    }
    (PROJECT_SOURCE, settings.extract::<bool>()?).into_bound_py_any(py)
}
