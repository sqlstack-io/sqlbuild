//! Register the query columns functions and classes.

use crate::analysis_session::_helpers::query_columns::fixture_projection_facts;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the query columns functions and classes.
pub fn register_query_columns(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [wrap_pyfunction!(fixture_projection_facts, module)?],
    )?;
    Ok(())
}
