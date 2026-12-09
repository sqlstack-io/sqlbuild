//! One setting as the selected target sets it.

use crate::contracts::main::resolve_target_config::resolve_target_config;
use crate::contracts::main::resolve_target_name::resolve_target_name;
use pyo3::prelude::{Bound, PyAny, PyResult};
use pyo3::types::PyString;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// The selected target's name and its `key` after any `sqlbuild_local.toml` override; `None` without a target.
pub(crate) fn selected_target_value<'py>(
    discovered: &Bound<'py, PyAny>,
    selected_target: &Bound<'py, PyAny>,
    key: &str,
) -> PyResult<Option<(Bound<'py, PyString>, Bound<'py, PyAny>)>> {
    let py = discovered.py();
    let project_config: Bound<'py, PyAny> = native_field(discovered, "project_config")?;
    let local_config: Bound<'py, PyAny> = native_field(discovered, "local_config")?;
    match resolve_target_name(py, &project_config, &local_config, selected_target)? {
        Some(name) => {
            let value: Bound<'py, PyAny> = native_field(
                &resolve_target_config(py, &project_config, &local_config, name.as_any())?,
                key,
            )?;
            Ok(Some((name, value)))
        }
        None => Ok(None),
    }
}
