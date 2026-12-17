//! Register the policy functions and classes.

use crate::event_exporting::_helpers::policy::event_export_severity_at_least;
use crate::event_exporting::_helpers::policy::lifecycle_export_policy_catalog;
use crate::event_exporting::_helpers::policy::stricter_event_export_severity;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the policy functions and classes.
pub fn register_policy(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            lifecycle_export_policy_catalog,
            event_export_severity_at_least,
            stricter_event_export_severity
        ]
    );
    Ok(())
}
