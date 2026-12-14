//! The `sqb` process's Ctrl+C handling around the whole command, and what its exit must not wait for.

use pyo3::prelude::{Bound, PyAny, PyModule, PyModuleMethods, PyResult};
use pyo3::{pyfunction, wrap_pyfunction};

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

/// Whether a Recall delivery thread outlived its shutdown budget; interpreter shutdown would abort the process when it next calls into Python.
#[pyfunction]
fn recall_delivery_running() -> bool {
    sqlbuild_recall::writer::main::delivery_running::delivery_running()
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(run_interruptible, module)?)?;
    module.add_function(wrap_pyfunction!(interrupt_observed, module)?)?;
    module.add_function(wrap_pyfunction!(recall_delivery_running, module)?)
}
