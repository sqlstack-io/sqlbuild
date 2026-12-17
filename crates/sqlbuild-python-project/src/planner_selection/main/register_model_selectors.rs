//! Register the model selectors functions and classes.

use crate::planner_selection::main::split_selector_expansion::split_selector_expansion;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the model selectors functions and classes.
pub fn register_model_selectors(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [split_selector_expansion]);
    Ok(())
}
