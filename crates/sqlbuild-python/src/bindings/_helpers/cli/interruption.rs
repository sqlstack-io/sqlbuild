//! The `sqb` process's Ctrl+C handling around the whole command, and what its exit must not wait for.

use pyo3::prelude::{Bound, PyAny, PyModule, PyResult, Python};
use pyo3::pyfunction;
use pyo3::wrap_pyfunction;

use crate::bindings::_helpers::cli::termination::terminated;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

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
    let running: bool = sqlbuild_recall::writer::main::delivery_running::delivery_running();
    sqlbuild_python_base::native_host::main::exit_past_running_thread::exit_past_running_thread(
        py, running, code,
    )
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(run_interruptible, module)?,
            wrap_pyfunction!(interrupt_observed, module)?,
            wrap_pyfunction!(exit_past_recall_delivery, module)?,
        ],
    )?;
    Ok(())
}
