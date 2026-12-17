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
use sqlbuild_python_base::add_functions;

/// Register the locations functions and classes.
pub fn register_locations(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            apply_deferred_locations_entry,
            resolve_dbt_ref_references,
            resolve_ref_references,
            resolve_table_function_references,
            resolve_udf_references,
            build_model_locations,
            build_seed_locations,
            build_function_locations
        ]
    );
    Ok(())
}
