//! Register the validation functions and classes.

use crate::lifecycle_events::_helpers::validation::frozen_json;
use crate::lifecycle_events::_helpers::validation::optional_text_check;
use crate::lifecycle_events::_helpers::validation::required_text_check;
use crate::lifecycle_events::_helpers::validation::schema_version_check;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the validation functions and classes.
pub fn register_validation(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(schema_version_check, module)?,
            wrap_pyfunction!(frozen_json, module)?,
            wrap_pyfunction!(required_text_check, module)?,
            wrap_pyfunction!(optional_text_check, module)?,
        ],
    )?;
    Ok(())
}
