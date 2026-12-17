//! Register the warehouse read exception types.

use crate::planner_warehouse::_helpers::sources::semantic_sources::semantic_source_columns_keywords_entry;
use crate::planner_warehouse::_helpers::synced::exception_types::WarehouseAccessRefusedError;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;

/// Register the warehouse read exception types.
pub fn register_exception_types(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(
        semantic_source_columns_keywords_entry,
        module
    )?)?;
    module.add(
        "WarehouseAccessRefusedError",
        module.py().get_type::<WarehouseAccessRefusedError>(),
    )
}
