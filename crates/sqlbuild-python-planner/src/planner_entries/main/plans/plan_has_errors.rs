//! Whether a plan has errors: `has_errors` in the JSON plan, and the exit code of `sqb plan`.

use crate::plan_output::main::items::items;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// Whether any plan warning has error severity, which `sqb build` refuses, or SQLLoad's plan of a load lists Errors, which SQLLoad refuses when the build runs it (a load refused for privileges isn't one).
pub fn plan_has_errors(plan: &Bound<'_, PyAny>) -> PyResult<bool> {
    for warning in native_field(plan, "warnings")?.try_iter()? {
        if native_field(&native_field(&warning?, "severity")?, "value")?.eq("error")? {
            return Ok(true);
        }
    }
    for entry in items(&native_field(plan, "load_entries")?)? {
        if !native_field(&entry, "plan_ready")?.is_truthy()? {
            return Ok(true);
        }
    }
    Ok(false)
}
