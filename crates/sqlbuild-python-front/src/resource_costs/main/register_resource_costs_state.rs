//! Register the resource costs state functions and classes.

use crate::resource_costs::_helpers::resource_costs_state::build_resource_costs_add_columns_sql;
use crate::resource_costs::_helpers::resource_costs_state::build_resource_costs_create_table_sql;
use crate::resource_costs::_helpers::resource_costs_state::build_resource_costs_prune_sql;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the resource costs state functions and classes.
pub fn register_resource_costs_state(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(build_resource_costs_create_table_sql, module)?,
            wrap_pyfunction!(build_resource_costs_add_columns_sql, module)?,
            wrap_pyfunction!(build_resource_costs_prune_sql, module)?,
        ],
    )?;
    Ok(())
}
