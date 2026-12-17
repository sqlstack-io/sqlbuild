//! Register the macro modules functions and classes.

use crate::render::_helpers::expansion::macro_modules::inventory_macro_modules;
use crate::render::_helpers::expansion::macro_modules::macro_module_load_plan;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the macro modules functions and classes.
pub fn register_macro_modules(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [inventory_macro_modules, macro_module_load_plan]);
    Ok(())
}
