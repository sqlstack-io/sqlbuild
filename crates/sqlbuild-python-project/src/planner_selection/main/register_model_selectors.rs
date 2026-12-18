//! Register the model selectors functions and classes.

use crate::planner_selection::main::split_selector_expansion::split_selector_expansion;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the model selectors functions and classes.
pub fn register_model_selectors(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(split_selector_expansion, module)?],
    )?;
    Ok(())
}
