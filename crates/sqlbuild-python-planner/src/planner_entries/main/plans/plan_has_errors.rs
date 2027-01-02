//! Whether a plan has errors: `has_errors` in the JSON plan, and the exit code of `sqb plan`.

use crate::plan_output::main::items::items;
use crate::planner_entries::constants::SINK_KEY_REFUSED_CODE;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// Whether any plan warning has error severity, which `sqb build` refuses, SQLLoad's plan of a load lists Errors, which SQLLoad refuses when the build runs it (a load refused for privileges isn't one), or a sink is refused because a key of its table uses a column its model dropped.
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
    for entry in items(&native_field(plan, "sink_entries")?)? {
        let refusal: Bound<'_, PyAny> = native_field(&entry, "privilege_refusal")?;
        if !refusal.is_none() && native_field(&refusal, "code")?.eq(SINK_KEY_REFUSED_CODE)? {
            return Ok(true);
        }
    }
    Ok(false)
}
