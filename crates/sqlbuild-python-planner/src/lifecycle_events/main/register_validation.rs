//! Register the validation functions and classes.

use crate::lifecycle_events::_helpers::validation::frozen_json;
use crate::lifecycle_events::_helpers::validation::optional_text_check;
use crate::lifecycle_events::_helpers::validation::required_text_check;
use crate::lifecycle_events::_helpers::validation::schema_version_check;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the validation functions and classes.
pub fn register_validation(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            schema_version_check,
            frozen_json,
            required_text_check,
            optional_text_check
        ]
    );
    Ok(())
}
