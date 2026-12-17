//! Register the header columns functions and classes.

use crate::model_config::_helpers::headers::header_columns::parse_schema_columns;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the header columns functions and classes.
pub fn register_header_columns(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [parse_schema_columns]);
    Ok(())
}
