//! Register the policy functions and classes.

use crate::event_exporting::_helpers::policy::event_export_severity_at_least;
use crate::event_exporting::_helpers::policy::lifecycle_export_policy_catalog;
use crate::event_exporting::_helpers::policy::stricter_event_export_severity;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the policy functions and classes.
pub fn register_policy(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(lifecycle_export_policy_catalog, module)?,
            wrap_pyfunction!(event_export_severity_at_least, module)?,
            wrap_pyfunction!(stricter_event_export_severity, module)?,
        ],
    )?;
    Ok(())
}
