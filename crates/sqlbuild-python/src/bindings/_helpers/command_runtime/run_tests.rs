//! Whether the configuration turns SQL unit tests on or off for a build, and where.

use pyo3::IntoPyObjectExt;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_front::command_runtime::main::selected_target_value::selected_target_value;
use sqlbuild_python_front::compile_attachment::main::build_effective_settings::build_effective_settings;

const RUN_TESTS: &str = "run_tests";
const PROJECT_SOURCE: &str = "project settings";

/// `(source, run_tests)` from the selected target, else from `[settings]`; `None` when neither sets it.
pub(crate) fn configured_run_tests<'py>(
    discovered: &Bound<'py, PyAny>,
    selected_target: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py = discovered.py();
    if let Some((name, value)) = selected_target_value(discovered, selected_target, RUN_TESTS)?
        && !value.is_none()
    {
        return (format!("target {name}"), value.extract::<bool>()?).into_bound_py_any(py);
    }
    let settings: Bound<'py, PyAny> = native_field(
        &build_effective_settings(
            &native_field(discovered, "project_config")?,
            &native_field(discovered, "local_config")?,
        )?,
        RUN_TESTS,
    )?;
    if settings.is_none() {
        return Ok(py.None().into_bound(py));
    }
    (PROJECT_SOURCE, settings.extract::<bool>()?).into_bound_py_any(py)
}
