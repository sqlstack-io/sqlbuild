//! Register the query columns functions and classes.

use crate::analysis_session::_helpers::query_columns::fixture_projection_facts;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the query columns functions and classes.
pub fn register_query_columns(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [fixture_projection_facts]);
    Ok(())
}
