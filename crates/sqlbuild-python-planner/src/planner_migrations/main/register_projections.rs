//! Register the projections functions and classes.

use crate::planner_migrations::_helpers::projections::query_shapes::parse_query_shape;
use crate::planner_migrations::_helpers::projections::query_shapes::renames_explain_change_entry;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the projections functions and classes.
pub fn register_projections(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(renames_explain_change_entry, module)?,
            wrap_pyfunction!(parse_query_shape, module)?,
        ],
    )?;
    Ok(())
}
