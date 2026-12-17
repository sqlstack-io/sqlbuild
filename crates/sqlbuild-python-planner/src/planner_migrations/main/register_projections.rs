//! Register the projections functions and classes.

use crate::planner_migrations::_helpers::projections::query_shapes::parse_query_shape;
use crate::planner_migrations::_helpers::projections::query_shapes::renames_explain_change_entry;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the projections functions and classes.
pub fn register_projections(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [renames_explain_change_entry, parse_query_shape]);
    Ok(())
}
