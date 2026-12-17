//! Register the header columns functions and classes.

use crate::model_config::_helpers::headers::header_columns::parse_schema_columns;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the header columns functions and classes.
pub fn register_header_columns(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(module, [wrap_pyfunction!(parse_schema_columns, module)?])?;
    Ok(())
}
