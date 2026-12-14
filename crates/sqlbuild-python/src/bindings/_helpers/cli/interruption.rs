//! The `sqb` process's Ctrl+C handling around the whole command, and what its exit must not wait for.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyModule, PyModuleMethods, PyResult, Python};
use pyo3::{pyfunction, wrap_pyfunction};
use sqlbuild_python_base::boundary::main::imported::imported;

use crate::bindings::_helpers::cli::termination::terminated;

/// Call `run` as the `sqb` process's command and return its exit code, 130 once Ctrl+C stopped it.
#[pyfunction]
fn run_interruptible(run: &Bound<'_, PyAny>) -> PyResult<i64> {
    sqlbuild_python_base::native_host::main::run_interruptible::run_interruptible(run, terminated)
}

/// Whether Ctrl+C reached the command, even when the `KeyboardInterrupt` it raised was caught.
#[pyfunction]
fn interrupt_observed() -> bool {
    sqlbuild_python_base::native_host::main::interrupt_observed::interrupt_observed()
}

/// `code`, unless a Recall delivery thread outlived its shutdown budget: interpreter shutdown would abort the process when that thread next calls into Python, so run the exit hooks, flush and end the process with `code` instead.
#[pyfunction]
fn exit_past_recall_delivery(py: Python<'_>, code: i64) -> PyResult<i64> {
    if sqlbuild_recall::writer::main::delivery_running::delivery_running() {
        imported(py, "atexit", "_run_exitfuncs")?.call0()?;
        imported(py, "sys", "stdout")?.call_method0("flush")?;
        imported(py, "sys", "stderr")?.call_method0("flush")?;
        imported(py, "os", "_exit")?.call1((code,))?;
    }
    Ok(code)
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(run_interruptible, module)?)?;
    module.add_function(wrap_pyfunction!(interrupt_observed, module)?)?;
    module.add_function(wrap_pyfunction!(exit_past_recall_delivery, module)?)
}
