//! Register the refs functions and classes.

use crate::planner_resolution::_helpers::references::refs::resolve_dbt_ref_references;
use crate::planner_resolution::_helpers::references::refs::resolve_ref_references;
use crate::planner_resolution::_helpers::references::refs::resolve_table_function_references;
use crate::planner_resolution::_helpers::references::refs::resolve_udf_references;
use crate::planner_resolution::main::references::apply_deferred_locations::apply_deferred_locations;
use pyo3::prelude::{Bound, PyAny, PyModule, PyModuleMethods, PyResult};
use pyo3::pyfunction;
use pyo3::types::PyDict;
use pyo3::wrap_pyfunction;

/// Register the refs functions and classes.
pub fn register_refs(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(resolve_ref_references, module)?)?;
    module.add_function(wrap_pyfunction!(resolve_dbt_ref_references, module)?)?;
    module.add_function(wrap_pyfunction!(resolve_udf_references, module)?)?;
    module.add_function(wrap_pyfunction!(resolve_table_function_references, module)?)?;
    module.add_function(wrap_pyfunction!(apply_deferred_locations_keywords, module)?)?;
    Ok(())
}

/// The model and seed locations with unselected deferred relations applied.
#[pyfunction]
#[pyo3(name = "apply_deferred_locations", signature = (*, model_locations, seed_locations, deferred_locations, selected_keys))]
pub(crate) fn apply_deferred_locations_keywords<'py>(
    model_locations: &Bound<'py, PyDict>,
    seed_locations: &Bound<'py, PyDict>,
    deferred_locations: &Bound<'py, PyDict>,
    selected_keys: &Bound<'py, PyAny>,
) -> PyResult<(Bound<'py, PyDict>, Bound<'py, PyDict>)> {
    apply_deferred_locations(
        model_locations,
        seed_locations,
        deferred_locations,
        selected_keys,
    )
}
