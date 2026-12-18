//! Register the model headers functions and classes.

use crate::sqltext::_helpers::model_headers::model_header_column_locations;
use crate::sqltext::main::model_output_columns::model_output_columns;
use crate::sqltext::main::parse_model_headers::parse_model_headers;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the model headers functions and classes.
pub fn register_model_headers(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(parse_model_headers, module)?,
            wrap_pyfunction!(model_output_columns, module)?,
            wrap_pyfunction!(model_header_column_locations, module)?,
        ],
    )?;
    Ok(())
}
