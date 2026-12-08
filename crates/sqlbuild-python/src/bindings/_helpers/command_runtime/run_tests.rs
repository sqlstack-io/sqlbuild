//! Whether the selected target turns SQL unit tests off for its builds.

use pyo3::IntoPyObjectExt;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_front::command_runtime::main::selected_target_value::selected_target_value;

const RUN_TESTS: &str = "run_tests";

/// `(target name, run_tests)` when the selected target sets `run_tests`, else `None`.
pub(crate) fn target_run_tests<'py>(
    discovered: &Bound<'py, PyAny>,
    selected_target: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py = discovered.py();
    match selected_target_value(discovered, selected_target, RUN_TESTS)? {
        Some((name, value)) if !value.is_none() => {
            (name, value.extract::<bool>()?).into_bound_py_any(py)
        }
        _ => Ok(py.None().into_bound(py)),
    }
}
