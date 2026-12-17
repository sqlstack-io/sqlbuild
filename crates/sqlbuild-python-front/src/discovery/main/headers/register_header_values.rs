//! Register the header values functions and classes.

use crate::discovery::_helpers::headers::header_values::model_output_column_locations;
use crate::discovery::_helpers::headers::header_values::parse_header_values;
use crate::discovery::_helpers::headers::header_values::prepare_model_header_tokens;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the header values functions and classes.
pub fn register_header_values(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            prepare_model_header_tokens,
            parse_header_values,
            model_output_column_locations
        ]
    );
    Ok(())
}
