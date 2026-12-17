//! Register the native `sqb janitor` command, its planning and its plan rendering.

use pyo3::prelude::{Bound, PyModule, PyResult};

use crate::bindings::_helpers::janitor::janitor_command;
use crate::bindings::_helpers::janitor::janitor_plan;
use crate::bindings::_helpers::janitor::janitor_planning::build_janitor_archive_name;
use crate::bindings::_helpers::janitor::janitor_planning::build_janitor_plan_binding;
use crate::bindings::_helpers::janitor::janitor_planning::build_query_diff_artifact_name;
use crate::bindings::_helpers::janitor::janitor_planning::parse_query_diff_artifact_name;
use sqlbuild_python_base::add_functions;

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    janitor_command::register(module)?;
    janitor_plan::register(module)?;
    add_functions!(
        module,
        [
            build_janitor_plan_binding,
            build_janitor_archive_name,
            build_query_diff_artifact_name,
            parse_query_diff_artifact_name
        ]
    );
    Ok(())
}
