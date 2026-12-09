//! A target's database or schema as a location, unless each model resolves its own.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_analysis::assembly::target_checks::constants::PRESERVE_TARGET_VALUE;
use sqlbuild_model_config::templates::main::holds_context_placeholder::holds_context_placeholder;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// The active target's database or schema as a location: `preserve` or a `${CTX:...}` template names none, since each model resolves its own.
pub fn target_location(project: &Bound<'_, PyAny>, field: &str) -> PyResult<Option<String>> {
    Ok(native_field(project, field)?
        .extract::<Option<String>>()?
        .filter(|value| value != PRESERVE_TARGET_VALUE && !holds_context_placeholder(value)))
}
