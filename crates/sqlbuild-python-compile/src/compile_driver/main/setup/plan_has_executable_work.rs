//! Return whether a planned build has runtime work to execute.

use crate::compile_driver::_helpers::setup::pipeline_entries::PLAN_WORK_ENTRIES;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::python_entry;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// Return whether a planned build has runtime work to execute.
#[python_entry("plan_has_executable_work", keywords = (&["plan"], &["python_plan_entries"]))]
pub fn plan_has_executable_work<'py>(
    plan: &Bound<'py, PyAny>,
    python_plan_entries: &Bound<'py, PyAny>,
) -> PyResult<bool> {
    let plan: Bound<'py, PyAny> = plan.clone();
    for name in PLAN_WORK_ENTRIES {
        if native_field(&plan, name)?.is_truthy()? {
            return Ok(true);
        }
    }
    python_plan_entries.clone().is_truthy()
}
