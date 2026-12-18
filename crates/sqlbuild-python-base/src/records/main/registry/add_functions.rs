//! Add each `#[pyfunction]` that `wrap_pyfunction!` wrapped at the call site to a module.

use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::types::PyCFunction;

/// Add each `#[pyfunction]` that `wrap_pyfunction!` wrapped at the call site to `module`.
pub fn add_functions<'py>(
    module: &Bound<'py, PyModule>,
    functions: impl IntoIterator<Item = Bound<'py, PyCFunction>>,
) -> PyResult<()> {
    for function in functions {
        module.add_function(function)?;
    }
    Ok(())
}
