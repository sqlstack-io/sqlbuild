//! Register the detect functions and classes.

use crate::planner_changes::_helpers::detect::detect_changes_of;
use crate::planner_changes::_helpers::detect::schema_changes;
use crate::planner_changes::main::detect_model_changes::detect_model_changes_entry;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the detect functions and classes.
pub fn register_detect(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(detect_model_changes_entry, module)?,
            wrap_pyfunction!(detect_changes_of, module)?,
            wrap_pyfunction!(schema_changes, module)?,
        ],
    )?;
    Ok(())
}
