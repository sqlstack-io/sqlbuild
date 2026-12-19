//! Register the macro modules functions and classes.

use crate::render::_helpers::expansion::macro_modules::inventory_macro_modules;
use crate::render::_helpers::expansion::macro_modules::macro_module_load_plan;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the macro modules functions and classes.
pub fn register_macro_modules(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(inventory_macro_modules, module)?,
            wrap_pyfunction!(macro_module_load_plan, module)?,
        ],
    )?;
    Ok(())
}
