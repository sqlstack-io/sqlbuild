//! Register the targets functions and classes.

use crate::compile_driver::_helpers::setup::targets::validate_managed_loader_target_isolation;
use crate::compile_driver::_helpers::setup::targets::validate_managed_write_schemas;
use crate::compile_driver::_helpers::setup::targets::validate_named_target_schema_strategy;
use crate::compile_driver::_helpers::setup::targets::validate_project_targets;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the targets functions and classes.
pub fn register_targets(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            validate_named_target_schema_strategy,
            validate_managed_loader_target_isolation,
            validate_project_targets,
            validate_managed_write_schemas
        ]
    );
    Ok(())
}
