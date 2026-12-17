//! Register the locations functions and classes.

use crate::planner_resolution::_helpers::references::refs::resolve_dbt_ref_references;
use crate::planner_resolution::_helpers::references::refs::resolve_ref_references;
use crate::planner_resolution::_helpers::references::refs::resolve_table_function_references;
use crate::planner_resolution::_helpers::references::refs::resolve_udf_references;
use crate::planner_resolution::main::references::apply_deferred_locations::apply_deferred_locations_entry;
use crate::planner_resolution::main::references::build_function_locations::build_function_locations;
use crate::planner_resolution::main::references::build_model_locations::build_model_locations;
use crate::planner_resolution::main::references::build_seed_locations::build_seed_locations;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the locations functions and classes.
pub fn register_locations(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(apply_deferred_locations_entry, module)?,
            wrap_pyfunction!(resolve_dbt_ref_references, module)?,
            wrap_pyfunction!(resolve_ref_references, module)?,
            wrap_pyfunction!(resolve_table_function_references, module)?,
            wrap_pyfunction!(resolve_udf_references, module)?,
            wrap_pyfunction!(build_model_locations, module)?,
            wrap_pyfunction!(build_seed_locations, module)?,
            wrap_pyfunction!(build_function_locations, module)?,
        ],
    )?;
    Ok(())
}
