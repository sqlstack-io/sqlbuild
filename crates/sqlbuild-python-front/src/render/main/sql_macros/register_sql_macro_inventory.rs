//! Register the sql macro inventory functions and classes.

use crate::render::_helpers::sql_macros::sql_macro_inventory::inventory_sql_macros;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the sql macro inventory functions and classes.
pub fn register_sql_macro_inventory(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [inventory_sql_macros]);
    Ok(())
}
