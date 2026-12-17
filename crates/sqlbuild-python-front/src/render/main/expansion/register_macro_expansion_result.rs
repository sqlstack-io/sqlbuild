//! Register the macro expansion result functions and classes.

use crate::render::_helpers::expansion::macro_expansion_result::expand_sql_macros;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the macro expansion result functions and classes.
pub fn register_macro_expansion_result(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [expand_sql_macros]);
    Ok(())
}
