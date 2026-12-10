//! The target a compiled pipeline was planned for.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// The effective target of `pipeline`'s project; `None` when the project names none.
pub fn pipeline_target(pipeline: &Bound<'_, PyAny>) -> PyResult<Option<String>> {
    native_field(&native_field(pipeline, "project")?, "effective_target_name")?.extract()
}
