//! Register the warehouse read exception types.

use crate::planner_warehouse::_helpers::sources::semantic_sources::semantic_source_columns_keywords_entry;
use crate::planner_warehouse::_helpers::synced::exception_types::WarehouseAccessRefusedError;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the warehouse read exception types.
pub fn register_exception_types(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(
            semantic_source_columns_keywords_entry,
            module
        )?],
    )?;
    module.add(
        "WarehouseAccessRefusedError",
        module.py().get_type::<WarehouseAccessRefusedError>(),
    )
}
