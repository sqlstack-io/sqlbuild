//! Register the resource ids functions and classes.

use crate::result_output::_helpers::events::resource_ids::audit_resource_id;
use crate::result_output::_helpers::events::resource_ids::sql_test_resource_id;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the resource ids functions and classes.
pub fn register_resource_ids(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(module, [sql_test_resource_id, audit_resource_id]);
    Ok(())
}
